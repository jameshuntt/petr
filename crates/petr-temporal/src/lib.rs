//! Temporal execution primitives for PETR.
//!
//! This crate owns time/phase semantics only: logical windows, monotonic phase
//! clocks, cyclic execution policy, missed-window handling, and temporal pointer
//! authority built on PETR's provenance-preserving `SplitTaggedNonNull`.

#![deny(unsafe_code)]

#[cfg(feature = "liaise")]
mod diagnostics;

use petr_core::{LowTagLayout, SplitTaggedNonNull, TagError};
use std::num::{NonZeroU8, NonZeroU64, NonZeroUsize};
use std::ptr::NonNull;
use std::time::{Duration, Instant};
use thiserror::Error;

/// A moment in logical time. What advances it is up to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tick(pub u64);

/// One of the phases that a [`PhaseClock`] goes through, counted from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PhaseId(pub usize);

/// The ticks at which something may run: a pattern of bits that repeats after `period` ticks.
///
/// At tick `t`, bit `(t + phase_offset) % period` of the mask decides. An offset moves the
/// pattern to earlier ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    period: NonZeroU8,
    mask: u64,
    phase_offset: u8,
}

/// Why something was refused.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TemporalError {
    /// The period of a [`Window`] is 0 or more than 64, or the slot of a [`PhaseClock`] has no
    /// duration.
    #[error("period must be in 1..=64, and a slot duration longer than zero")]
    InvalidPeriod,
    /// The mask of a [`Window`] is zero, so nothing could ever run.
    #[error("temporal window cannot be empty")]
    EmptyWindow,
    /// The mask of a [`Window`] has a bit at `period` or above.
    #[error("window contains bits outside its period")]
    BitsOutsidePeriod,
    /// A [`PhaseClock`] was to have more than 256 phases, or a [`PhaseTask`] is for a phase that
    /// the clock does not have.
    #[error("a clock has at most 256 phases, and the phase of a task has to be one of them")]
    PhaseCountTooLarge,
    /// The handle or capability was issued by an authority with another domain.
    #[error("temporal authority belongs to another domain")]
    WrongDomain,
    /// The authority has gone to another generation, or has no further one to go to.
    #[error("temporal authority generation has expired")]
    ExpiredAuthority,
    /// The handle was issued in another phase.
    #[error("handle phase {found} does not match current phase {expected}")]
    PhaseMismatch { expected: usize, found: usize },
    /// The capability is good, and its window is closed at this tick.
    #[error("capability is not eligible at logical tick {tick}")]
    NotEligible { tick: u64 },
    /// Slots went by unseen and the [`MissedWindowPolicy`] does not allow it.
    #[error("missed cyclic slots: expected next slot {expected}, observed {observed}")]
    MissedSlots { expected: u128, observed: u128 },
    /// The domain does not fit the low bits, or the pointer is not aligned for them.
    #[error("pointer tag error: {0}")]
    Tag(#[from] TagError),
}

impl Window {
    /// A window over `period` ticks, 1 to 64, open where `mask` has a bit. `phase_offset` is
    /// taken modulo `period`.
    pub fn new(period: u8, mask: u64, phase_offset: u8) -> Result<Self, TemporalError> {
        if period == 0 || period > 64 {
            return Err(TemporalError::InvalidPeriod);
        }
        if mask == 0 {
            return Err(TemporalError::EmptyWindow);
        }
        if period < 64 && (mask >> period) != 0 {
            return Err(TemporalError::BitsOutsidePeriod);
        }
        Ok(Self {
            period: NonZeroU8::new(period).expect("checked"),
            mask,
            phase_offset: phase_offset % period,
        })
    }
    pub const fn period(self) -> u8 {
        self.period.get()
    }
    pub const fn mask(self) -> u64 {
        self.mask
    }
    pub const fn phase_offset(self) -> u8 {
        self.phase_offset
    }
    /// Whether the window is open at `tick`. Defined for every tick.
    #[inline]
    pub fn eligible(self, tick: Tick) -> bool {
        let period = u64::from(self.period.get());
        let phase = ((tick.0 % period + u64::from(self.phase_offset)) % period) as u32;
        ((self.mask >> phase) & 1) != 0
    }
}

/// What an [`Authority`] issues: good in its domain and generation, while the window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemporalCapability {
    domain: u64,
    generation: u64,
    window: Window,
}
impl TemporalCapability {
    pub const fn domain(self) -> u64 {
        self.domain
    }
    pub const fn generation(self) -> u64 {
        self.generation
    }
    pub const fn window(self) -> Window {
        self.window
    }
}

/// Issues capabilities and ends all of them at once with [`transition`](Self::transition).
///
/// It knows its own by domain and generation, two plain numbers. Another authority of the same
/// domain, or a clone, accepts them for as long as it is at the same generation, and a
/// transition of the one does not reach the other. Give each authority a domain of its own.
#[derive(Debug, Clone)]
pub struct Authority {
    domain: u64,
    generation: u64,
}
impl Authority {
    pub const fn new(domain: u64) -> Self {
        Self {
            domain,
            generation: 1,
        }
    }
    pub const fn domain(&self) -> u64 {
        self.domain
    }
    pub const fn generation(&self) -> u64 {
        self.generation
    }
    /// A capability of the current generation.
    pub fn issue(&self, window: Window) -> TemporalCapability {
        TemporalCapability {
            domain: self.domain,
            generation: self.generation,
            window,
        }
    }
    /// Whether `capability` may be used at `tick`: domain first, then generation, then window.
    pub fn validate(
        &self,
        capability: TemporalCapability,
        tick: Tick,
    ) -> Result<(), TemporalError> {
        if capability.domain != self.domain {
            return Err(TemporalError::WrongDomain);
        }
        if capability.generation != self.generation {
            return Err(TemporalError::ExpiredAuthority);
        }
        if !capability.window.eligible(tick) {
            return Err(TemporalError::NotEligible { tick: tick.0 });
        }
        Ok(())
    }
    /// Go to the next generation. Nothing issued before is accepted any more.
    pub fn transition(&mut self) -> Result<(), TemporalError> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(TemporalError::ExpiredAuthority)?;
        Ok(())
    }
}

/// What a [`PhaseClock`] shows after some time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleTick {
    pub elapsed: Duration,
    pub slot_index: u128,
    pub cycle_index: u128,
    pub phase: PhaseId,
    pub phase_count: usize,
    pub slot_duration: Duration,
}

impl ScheduleTick {
    /// Convert the slot index into the logical tick used by PETR plans when it fits.
    pub fn logical_tick(self) -> Option<Tick> {
        u64::try_from(self.slot_index).ok().map(Tick)
    }
}

/// Divides the time since its start into slots of equal length, and the slots into cycles of 1 to
/// 256 phases.
#[derive(Debug, Clone)]
pub struct PhaseClock {
    start: Instant,
    slot_duration: Duration,
    phase_count: NonZeroUsize,
}

impl PhaseClock {
    pub fn new(slot_duration: Duration, phase_count: NonZeroUsize) -> Result<Self, TemporalError> {
        Self::started_at(Instant::now(), slot_duration, phase_count)
    }
    pub fn started_at(
        start: Instant,
        slot_duration: Duration,
        phase_count: NonZeroUsize,
    ) -> Result<Self, TemporalError> {
        if slot_duration.is_zero() {
            return Err(TemporalError::InvalidPeriod);
        }
        if phase_count.get() > u8::MAX as usize + 1 {
            return Err(TemporalError::PhaseCountTooLarge);
        }
        Ok(Self {
            start,
            slot_duration,
            phase_count,
        })
    }
    pub fn phase_count(&self) -> usize {
        self.phase_count.get()
    }
    pub fn slot_duration(&self) -> Duration {
        self.slot_duration
    }
    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
    pub fn tick(&self) -> ScheduleTick {
        self.tick_at_elapsed(self.elapsed())
    }
    pub fn tick_at_elapsed(&self, elapsed: Duration) -> ScheduleTick {
        let slot_index = elapsed.as_nanos() / self.slot_duration.as_nanos();
        let phase_count = self.phase_count.get();
        let phase = PhaseId((slot_index % phase_count as u128) as usize);
        ScheduleTick {
            elapsed,
            slot_index,
            cycle_index: slot_index / phase_count as u128,
            phase,
            phase_count,
            slot_duration: self.slot_duration,
        }
    }
    pub fn phase_at_elapsed(&self, elapsed: Duration) -> PhaseId {
        self.tick_at_elapsed(elapsed).phase
    }
}

/// What a [`PhaseTask`] runs.
pub type TaskBody = Box<dyn FnMut(ScheduleTick) + Send + 'static>;

/// Something that a [`CyclicExecutive`] runs in one phase, every so many cycles.
///
/// It is due in the cycles `c` with `c % every_cycles == cycle_offset % every_cycles`.
pub struct PhaseTask {
    pub name: &'static str,
    pub phase: PhaseId,
    pub every_cycles: NonZeroU64,
    pub cycle_offset: u64,
    last_fired_slot: Option<u128>,
    body: TaskBody,
}
/// Everything but the body, which is a closure.
impl std::fmt::Debug for PhaseTask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhaseTask")
            .field("name", &self.name)
            .field("phase", &self.phase)
            .field("every_cycles", &self.every_cycles)
            .field("cycle_offset", &self.cycle_offset)
            .field("last_fired_slot", &self.last_fired_slot)
            .finish_non_exhaustive()
    }
}

impl PhaseTask {
    pub fn every_cycle(
        name: &'static str,
        phase: PhaseId,
        body: impl FnMut(ScheduleTick) + Send + 'static,
    ) -> Self {
        Self::new(name, phase, NonZeroU64::new(1).expect("one"), 0, body)
    }
    pub fn new(
        name: &'static str,
        phase: PhaseId,
        every_cycles: NonZeroU64,
        cycle_offset: u64,
        body: impl FnMut(ScheduleTick) + Send + 'static,
    ) -> Self {
        Self {
            name,
            phase,
            every_cycles,
            cycle_offset,
            last_fired_slot: None,
            body: Box::new(body),
        }
    }
    pub fn is_due(&self, tick: ScheduleTick) -> bool {
        if tick.phase != self.phase || self.last_fired_slot == Some(tick.slot_index) {
            return false;
        }
        let period = self.every_cycles.get() as u128;
        tick.cycle_index % period == (self.cycle_offset as u128) % period
    }
    fn fire(&mut self, tick: ScheduleTick) {
        self.last_fired_slot = Some(tick.slot_index);
        (self.body)(tick);
    }
}

/// What [`CyclicExecutive::run_for`] does between two looks at the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleStrategy {
    TightSpin,
    YieldNow,
    Sleep(Duration),
}

/// What a [`CyclicExecutive`] does when slots went by between two steps.
///
/// A step that is refused with [`TemporalError::MissedSlots`] runs nothing and forgets nothing,
/// so the next one is refused too. To go on from where the clock is now, set
/// [`Skip`](Self::Skip), step once, and set the policy back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissedWindowPolicy {
    /// Only evaluate the newest observed slot.
    Skip,
    /// Replay every missed slot, up to `max_slots`; larger gaps fail closed.
    Replay { max_slots: usize },
    /// Any skipped slot is an error.
    Error,
}

/// What one step did. A count that does not fit is `usize::MAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StepReport {
    pub evaluated_slots: usize,
    pub fired_tasks: usize,
    pub missed_slots: usize,
}

/// What a trace hook is told about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceEventKind {
    PhaseRollover,
    TaskFire,
    MissedWindow,
}

type TraceHook = Box<dyn FnMut(TraceEventKind, ScheduleTick, &'static str) + Send + 'static>;

/// Runs [`PhaseTask`]s by a [`PhaseClock`], on the thread that steps it.
///
/// Time is expected to go forward. A step for the slot of the last one runs nothing again. A
/// step for an earlier slot is taken as a clock that was set back: the tasks of that slot run,
/// and those of the later slots will run once more.
pub struct CyclicExecutive {
    clock: PhaseClock,
    tasks: Vec<PhaseTask>,
    idle_strategy: IdleStrategy,
    missed_policy: MissedWindowPolicy,
    last_processed_slot: Option<u128>,
    last_phase: Option<PhaseId>,
    on_trace: Option<TraceHook>,
}

/// Everything but the trace hook, which is a closure.
impl std::fmt::Debug for CyclicExecutive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CyclicExecutive")
            .field("clock", &self.clock)
            .field("tasks", &self.tasks)
            .field("idle_strategy", &self.idle_strategy)
            .field("missed_policy", &self.missed_policy)
            .field("last_processed_slot", &self.last_processed_slot)
            .field("last_phase", &self.last_phase)
            .finish_non_exhaustive()
    }
}

impl CyclicExecutive {
    pub fn new(slot_duration: Duration, phase_count: NonZeroUsize) -> Result<Self, TemporalError> {
        Self::with_clock(PhaseClock::new(slot_duration, phase_count)?)
    }
    pub fn with_clock(clock: PhaseClock) -> Result<Self, TemporalError> {
        Ok(Self {
            clock,
            tasks: Vec::new(),
            idle_strategy: IdleStrategy::YieldNow,
            missed_policy: MissedWindowPolicy::Skip,
            last_processed_slot: None,
            last_phase: None,
            on_trace: None,
        })
    }
    pub fn clock(&self) -> &PhaseClock {
        &self.clock
    }
    pub fn set_idle_strategy(&mut self, strategy: IdleStrategy) {
        self.idle_strategy = strategy;
    }
    pub fn set_missed_window_policy(&mut self, policy: MissedWindowPolicy) {
        self.missed_policy = policy;
    }
    pub fn set_trace_hook(
        &mut self,
        hook: impl FnMut(TraceEventKind, ScheduleTick, &'static str) + Send + 'static,
    ) {
        self.on_trace = Some(Box::new(hook));
    }
    /// Add a task. [`TemporalError::PhaseCountTooLarge`] if the clock does not have its phase.
    pub fn add_task(&mut self, task: PhaseTask) -> Result<(), TemporalError> {
        if task.phase.0 >= self.clock.phase_count() {
            return Err(TemporalError::PhaseCountTooLarge);
        }
        self.tasks.push(task);
        Ok(())
    }
    /// Look at the clock once and run what is due.
    pub fn step(&mut self) -> Result<StepReport, TemporalError> {
        let tick = self.clock.tick();
        self.step_tick(tick)
    }
    pub fn step_at_elapsed(&mut self, elapsed: Duration) -> Result<StepReport, TemporalError> {
        let tick = self.clock.tick_at_elapsed(elapsed);
        self.step_tick(tick)
    }
    pub fn step_tick(&mut self, tick: ScheduleTick) -> Result<StepReport, TemporalError> {
        let missed = self
            .last_processed_slot
            .map(|last| tick.slot_index.saturating_sub(last.saturating_add(1)))
            .unwrap_or(0);
        if missed == 0 {
            return Ok(self.eval_one(tick, 0));
        }
        if let Some(hook) = &mut self.on_trace {
            hook(TraceEventKind::MissedWindow, tick, "missed_window");
        }
        match self.missed_policy {
            MissedWindowPolicy::Skip => Ok(self.eval_one(tick, count(missed))),
            MissedWindowPolicy::Error => Err(TemporalError::MissedSlots {
                expected: self.last_processed_slot.unwrap_or(0).saturating_add(1),
                observed: tick.slot_index,
            }),
            MissedWindowPolicy::Replay { max_slots } => {
                // With all bits: a gap that no `usize` holds is larger than every `max_slots`.
                if missed > max_slots as u128 {
                    return Err(TemporalError::MissedSlots {
                        expected: self.last_processed_slot.unwrap_or(0).saturating_add(1),
                        observed: tick.slot_index,
                    });
                }
                let first = self
                    .last_processed_slot
                    .unwrap_or(tick.slot_index)
                    .saturating_add(1);
                let mut report = StepReport {
                    evaluated_slots: 0,
                    fired_tasks: 0,
                    missed_slots: count(missed),
                };
                for slot in first..=tick.slot_index {
                    let elapsed = duration_mul(self.clock.slot_duration(), slot);
                    let r = self.eval_one(self.clock.tick_at_elapsed(elapsed), 0);
                    report.evaluated_slots += r.evaluated_slots;
                    report.fired_tasks += r.fired_tasks;
                }
                Ok(report)
            }
        }
    }
    fn eval_one(&mut self, tick: ScheduleTick, missed_slots: usize) -> StepReport {
        if self.last_phase != Some(tick.phase) {
            self.last_phase = Some(tick.phase);
            if let Some(hook) = &mut self.on_trace {
                hook(TraceEventKind::PhaseRollover, tick, "phase_rollover");
            }
        }
        let mut fired = 0;
        for task in &mut self.tasks {
            if task.is_due(tick) {
                if let Some(hook) = &mut self.on_trace {
                    hook(TraceEventKind::TaskFire, tick, task.name);
                }
                task.fire(tick);
                fired += 1;
            }
        }
        self.last_processed_slot = Some(tick.slot_index);
        StepReport {
            evaluated_slots: 1,
            fired_tasks: fired,
            missed_slots,
        }
    }
    /// Step until `duration` has gone by, or until a step is refused.
    pub fn run_for(&mut self, duration: Duration) -> Result<(), TemporalError> {
        let start = Instant::now();
        while start.elapsed() < duration {
            self.step()?;
            match self.idle_strategy {
                IdleStrategy::TightSpin => std::hint::spin_loop(),
                IdleStrategy::YieldNow => std::thread::yield_now(),
                IdleStrategy::Sleep(d) => std::thread::sleep(d),
            }
        }
        Ok(())
    }
}

/// A number of slots as a count: where it does not fit, the largest one.
fn count(slots: u128) -> usize {
    usize::try_from(slots).unwrap_or(usize::MAX)
}

/// When slot `n` begins. At most `Duration::MAX`.
fn duration_mul(slot: Duration, n: u128) -> Duration {
    const NANOS: u128 = 1_000_000_000;
    let nanos = slot.as_nanos().saturating_mul(n);
    match u64::try_from(nanos / NANOS) {
        Ok(seconds) => Duration::new(seconds, (nanos % NANOS) as u32),
        Err(_) => Duration::MAX,
    }
}

/// A pointer with the domain, phase and generation of the authority that issued it.
pub struct TemporalPointerHandle<T, const LOW_BITS: usize> {
    tagged: SplitTaggedNonNull<T, LOW_BITS>,
    generation: u64,
}
impl<T, const LOW_BITS: usize> Copy for TemporalPointerHandle<T, LOW_BITS> {}
impl<T, const LOW_BITS: usize> Clone for TemporalPointerHandle<T, LOW_BITS> {
    fn clone(&self) -> Self {
        *self
    }
}
// Without `T: Debug`: the value is not printed.
impl<T, const LOW_BITS: usize> std::fmt::Debug for TemporalPointerHandle<T, LOW_BITS> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TemporalPointerHandle")
            .field("address", &format_args!("{:#x}", self.tagged.clean_addr()))
            .field("domain", &self.domain())
            .field("phase", &self.phase())
            .field("generation", &self.generation)
            .finish()
    }
}
impl<T, const LOW_BITS: usize> TemporalPointerHandle<T, LOW_BITS> {
    /// Address, domain and phase in one word, as
    /// [`SplitTaggedNonNull::word`](petr_core::SplitTaggedNonNull::word) makes it.
    pub fn word(self) -> usize {
        self.tagged.word()
    }
    pub fn domain(self) -> usize {
        self.tagged.low()
    }
    pub fn phase(self) -> u8 {
        self.tagged.top()
    }
    pub fn generation(self) -> u64 {
        self.generation
    }
}

/// Issues pointers that are accepted only in the phase they were issued in, in any cycle, until
/// the next [`transition`](Self::transition).
///
/// The domain has to fit in the low bits. As with [`Authority`], another one of the same domain
/// and generation, or a clone, accepts its handles; the clock and the address are not compared.
/// Being accepted says nothing about whether the value behind the pointer is still there.
#[derive(Debug, Clone)]
pub struct TemporalPointerAuthority<const LOW_BITS: usize> {
    clock: PhaseClock,
    domain: usize,
    generation: u64,
}
impl<const LOW_BITS: usize> TemporalPointerAuthority<LOW_BITS> {
    pub fn new(clock: PhaseClock, domain: usize) -> Result<Self, TemporalError> {
        LowTagLayout::<LOW_BITS>::validate_tag(domain)?;
        if clock.phase_count() > 256 {
            return Err(TemporalError::PhaseCountTooLarge);
        }
        Ok(Self {
            clock,
            domain,
            generation: 1,
        })
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn transition(&mut self) -> Result<(), TemporalError> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(TemporalError::ExpiredAuthority)?;
        Ok(())
    }
    pub fn issue<T>(
        &self,
        ptr: NonNull<T>,
    ) -> Result<TemporalPointerHandle<T, LOW_BITS>, TemporalError> {
        self.issue_at_elapsed(ptr, self.clock.elapsed())
    }
    pub fn issue_at_elapsed<T>(
        &self,
        ptr: NonNull<T>,
        elapsed: Duration,
    ) -> Result<TemporalPointerHandle<T, LOW_BITS>, TemporalError> {
        let phase = self.clock.phase_at_elapsed(elapsed).0 as u8;
        Ok(TemporalPointerHandle {
            tagged: SplitTaggedNonNull::new(ptr, phase, self.domain)?,
            generation: self.generation,
        })
    }
    pub fn validate<T>(
        &self,
        handle: TemporalPointerHandle<T, LOW_BITS>,
    ) -> Result<NonNull<T>, TemporalError> {
        self.validate_at_elapsed(handle, self.clock.elapsed())
    }
    pub fn validate_at_elapsed<T>(
        &self,
        handle: TemporalPointerHandle<T, LOW_BITS>,
        elapsed: Duration,
    ) -> Result<NonNull<T>, TemporalError> {
        if handle.domain() != self.domain {
            return Err(TemporalError::WrongDomain);
        }
        if handle.generation != self.generation {
            return Err(TemporalError::ExpiredAuthority);
        }
        let expected = self.clock.phase_at_elapsed(elapsed).0;
        let found = handle.phase() as usize;
        if expected != found {
            return Err(TemporalError::PhaseMismatch { expected, found });
        }
        Ok(handle.tagged.clean())
    }
}

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
