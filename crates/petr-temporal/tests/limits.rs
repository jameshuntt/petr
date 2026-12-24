//! Windows, clocks and the executive at their limits, against the definitions written out.

use std::num::{NonZeroU64, NonZeroUsize};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use petr_temporal::{
    Authority, CyclicExecutive, IdleStrategy, MissedWindowPolicy, PhaseClock, PhaseId, PhaseTask,
    StepReport, TemporalError, TemporalPointerAuthority, Tick, TraceEventKind, Window,
};

fn clock(slot: Duration, phases: usize) -> PhaseClock {
    PhaseClock::new(slot, NonZeroUsize::new(phases).unwrap()).unwrap()
}

/// Every mask, offset and phase of the periods up to eight, near zero and near the last tick.
#[test]
fn a_window_is_open_where_the_mask_says() {
    let last_period = if cfg!(miri) { 4 } else { 8 };
    for period in 1u8..=last_period {
        for mask in 1u64..1 << period {
            for offset in 0..=period + 1 {
                let window = Window::new(period, mask, offset).unwrap();
                for tick in (0..20).chain(u64::MAX - 20..=u64::MAX) {
                    let bit = (u128::from(tick) + u128::from(offset)) % u128::from(period);
                    let open = mask.to_string().parse::<u64>().unwrap() / 2u64.pow(bit as u32) % 2;
                    assert_eq!(window.eligible(Tick(tick)), open == 1);
                }
            }
        }
    }
    let widest = Window::new(64, 1 << 63, u8::MAX).unwrap();
    // 255 is 63 modulo 64, so the last bit is there at tick 0.
    assert!(widest.eligible(Tick(0)));
    assert!(!widest.eligible(Tick(1)));
    assert!(widest.eligible(Tick(64)));
}

#[test]
fn what_is_no_window_and_what_is_no_clock() {
    for period in [0, 65, 128, u8::MAX] {
        assert_eq!(
            Window::new(period, 1, 0),
            Err(TemporalError::InvalidPeriod),
            "{period}"
        );
    }
    assert_eq!(
        Window::new(63, 1 << 63, 0),
        Err(TemporalError::BitsOutsidePeriod)
    );
    assert!(Window::new(64, u64::MAX, 0).is_ok());

    let phases = |n| NonZeroUsize::new(n).unwrap();
    let error = PhaseClock::new(Duration::ZERO, phases(1)).unwrap_err();
    assert_eq!(error, TemporalError::InvalidPeriod);
    assert!(error.to_string().contains("slot duration"), "{error}");
    let slot = Duration::from_nanos(1);
    assert!(PhaseClock::new(slot, phases(256)).is_ok());
    assert_eq!(
        PhaseClock::new(slot, phases(257)).unwrap_err(),
        TemporalError::PhaseCountTooLarge
    );

    let mut executive = CyclicExecutive::with_clock(clock(slot, 4)).unwrap();
    let error = executive
        .add_task(PhaseTask::every_cycle("late", PhaseId(4), |_| {}))
        .unwrap_err();
    assert_eq!(error, TemporalError::PhaseCountTooLarge);
    assert!(error.to_string().contains("phase of a task"), "{error}");
}

#[test]
fn a_clock_counts_to_the_longest_duration() {
    for (slot, phases) in [
        (Duration::from_nanos(1), 256),
        (Duration::from_nanos(3), 7),
        (Duration::from_secs(1), 1),
        (Duration::MAX, 2),
    ] {
        for elapsed in [Duration::ZERO, slot, Duration::MAX] {
            let tick = clock(slot, phases).tick_at_elapsed(elapsed);
            let nanos = |d: Duration| {
                u128::from(d.as_secs()) * 1_000_000_000 + u128::from(d.subsec_nanos())
            };
            assert_eq!(tick.slot_index, nanos(elapsed) / nanos(slot));
            assert_eq!(
                tick.cycle_index * phases as u128 + tick.phase.0 as u128,
                tick.slot_index
            );
            assert_eq!(
                tick.logical_tick().is_some(),
                tick.slot_index <= u128::from(u64::MAX)
            );
        }
    }
}

type Slots = Arc<Mutex<Vec<u128>>>;

/// An executive with one task for every slot, which stops the test if it runs away.
fn every_slot(slot: Duration) -> (CyclicExecutive, Slots) {
    let slots = Slots::default();
    let seen = slots.clone();
    let mut executive = CyclicExecutive::with_clock(clock(slot, 1)).unwrap();
    let task = PhaseTask::every_cycle("all", PhaseId(0), move |tick| {
        let mut seen = seen.lock().unwrap();
        seen.push(tick.slot_index);
        assert!(seen.len() < 100, "the replay does not end");
    });
    executive.add_task(task).unwrap();
    (executive, slots)
}

/// The number of missed slots was cut to a `usize` before it was compared, so a gap of 2^64
/// slots counted as none, and the replay went through all of them.
#[test]
fn a_gap_larger_than_a_count_is_not_a_small_one() {
    let nanos = Duration::from_nanos(1);
    for extra in [0u128, 1, 5] {
        // From slot 0, that many are missed.
        let missed = (usize::MAX as u128) + 1 + extra;
        let observed = missed + 1;
        let at = Duration::new(
            (observed / 1_000_000_000) as u64,
            (observed % 1_000_000_000) as u32,
        );
        let (mut executive, slots) = every_slot(nanos);
        executive.set_missed_window_policy(MissedWindowPolicy::Replay { max_slots: 8 });
        executive.step_at_elapsed(Duration::ZERO).unwrap();
        assert_eq!(
            executive.step_at_elapsed(at),
            Err(TemporalError::MissedSlots {
                expected: 1,
                observed
            })
        );
        assert_eq!(*slots.lock().unwrap(), [0]);

        executive.set_missed_window_policy(MissedWindowPolicy::Skip);
        let report = executive.step_at_elapsed(at).unwrap();
        assert_eq!(report.missed_slots, usize::MAX);
        assert_eq!(*slots.lock().unwrap(), [0, observed]);
    }
}

/// The beginning of a replayed slot was cut off at 2^64 nanoseconds, 584 years, and the slots
/// after that ran as the one there.
#[test]
fn a_replay_far_from_the_start_runs_each_slot_once() {
    let long = Duration::from_secs(1_000_000_000);
    let (mut executive, slots) = every_slot(long);
    executive.set_missed_window_policy(MissedWindowPolicy::Replay { max_slots: 8 });
    executive.step_at_elapsed(long * 17).unwrap();
    let report = executive.step_at_elapsed(long * 21).unwrap();
    assert_eq!(*slots.lock().unwrap(), [17, 18, 19, 20, 21]);
    assert_eq!(
        report,
        StepReport {
            evaluated_slots: 4,
            fired_tasks: 4,
            missed_slots: 3
        }
    );

    // The last slot that a duration reaches.
    let (mut executive, slots) = every_slot(Duration::from_secs(1));
    executive.set_missed_window_policy(MissedWindowPolicy::Replay { max_slots: 8 });
    executive
        .step_at_elapsed(Duration::from_secs(u64::MAX - 2))
        .unwrap();
    executive.step_at_elapsed(Duration::MAX).unwrap();
    let last = u128::from(u64::MAX);
    assert_eq!(*slots.lock().unwrap(), [last - 2, last - 1, last]);
}

#[test]
fn the_largest_gap_that_is_replayed_is_max_slots() {
    let slot = Duration::from_millis(1);
    for (max_slots, gap, fine) in [(0, 0, true), (0, 1, false), (3, 3, true), (3, 4, false)] {
        let (mut executive, slots) = every_slot(slot);
        executive.set_missed_window_policy(MissedWindowPolicy::Replay { max_slots });
        executive.step_at_elapsed(Duration::ZERO).unwrap();
        let result = executive.step_at_elapsed(slot * (gap + 1));
        assert_eq!(result.is_ok(), fine, "{max_slots} for {gap}");
        let ran = slots.lock().unwrap().len() as u32;
        assert_eq!(ran, if fine { gap + 2 } else { 1 });
    }
}

/// A gap of more slots than a `usize` counts is larger than every `max_slots`, the largest one
/// too. Bounded: the task ends a replay that goes on, after 1,000 slots.
#[test]
fn a_gap_that_no_usize_holds_is_larger_than_every_max_slots() {
    let clock = clock(Duration::from_nanos(1), 1);
    let mut executive = CyclicExecutive::with_clock(clock.clone()).unwrap();
    executive.set_missed_window_policy(MissedWindowPolicy::Replay {
        max_slots: usize::MAX,
    });
    let runs = Arc::new(Mutex::new(0u32));
    let counter = Arc::clone(&runs);
    executive
        .add_task(PhaseTask::every_cycle("counts", PhaseId(0), move |_| {
            let mut runs = counter.lock().unwrap();
            *runs += 1;
            assert!(*runs <= 1000, "the replay goes on");
        }))
        .unwrap();
    executive.step_at_elapsed(Duration::ZERO).unwrap();
    // 2^70 slots later: more than a `usize` counts, where it has 64 bits too.
    let mut tick = clock.tick_at_elapsed(Duration::ZERO);
    tick.slot_index = 1 << 70;
    tick.cycle_index = 1 << 70;
    let step = catch_unwind(AssertUnwindSafe(|| executive.step_tick(tick)));
    let result = step.expect("a gap of 2^70 slots was replayed slot by slot");
    assert!(
        matches!(result, Err(TemporalError::MissedSlots { .. })),
        "{result:?}"
    );
    assert_eq!(*runs.lock().unwrap(), 1);
}

/// What the documentation of the policy says about going on.
#[test]
fn a_refused_step_is_refused_again_until_the_policy_lets_it_pass() {
    let slot = Duration::from_millis(1);
    let (mut executive, slots) = every_slot(slot);
    executive.set_missed_window_policy(MissedWindowPolicy::Error);
    executive.step_at_elapsed(Duration::ZERO).unwrap();
    for later in 2..5 {
        assert_eq!(
            executive.step_at_elapsed(slot * later),
            Err(TemporalError::MissedSlots {
                expected: 1,
                observed: u128::from(later)
            })
        );
    }
    executive.set_missed_window_policy(MissedWindowPolicy::Skip);
    executive.step_at_elapsed(slot * 5).unwrap();
    executive.set_missed_window_policy(MissedWindowPolicy::Error);
    executive.step_at_elapsed(slot * 6).unwrap();
    assert_eq!(*slots.lock().unwrap(), [0, 5, 6]);
}

#[test]
fn a_clock_that_is_set_back_runs_its_slots_again() {
    let slot = Duration::from_millis(1);
    let (mut executive, slots) = every_slot(slot);
    for at in [0, 1, 1, 2, 0, 1] {
        executive.step_at_elapsed(slot * at).unwrap();
    }
    assert_eq!(*slots.lock().unwrap(), [0, 1, 2, 0, 1]);
}

/// Three phases and tasks of every period up to four and offset up to five, against division.
#[test]
fn a_task_runs_in_its_phase_and_its_cycles() {
    let slot = Duration::from_millis(1);
    for every in 1u64..=if cfg!(miri) { 2 } else { 4 } {
        for offset in 0u64..=5 {
            for phase in 0..3 {
                let seen = Slots::default();
                let log = seen.clone();
                let mut executive = CyclicExecutive::with_clock(clock(slot, 3)).unwrap();
                let every_cycles = NonZeroU64::new(every).unwrap();
                let task = PhaseTask::new("t", PhaseId(phase), every_cycles, offset, move |t| {
                    log.lock().unwrap().push(t.slot_index);
                });
                executive.add_task(task).unwrap();
                for at in 0..40 {
                    // Twice, as a loop that looks at the clock often does.
                    executive.step_at_elapsed(slot * at).unwrap();
                    executive.step_at_elapsed(slot * at + slot / 2).unwrap();
                }
                let expected: Vec<u128> = (0..40)
                    .filter(|at| at % 3 == phase as u128)
                    .filter(|at| (at / 3) % u128::from(every) == u128::from(offset % every))
                    .collect();
                assert_eq!(*seen.lock().unwrap(), expected);
            }
        }
    }
}

/// The slot is not done yet, so the step can be repeated: what ran does not run again and what
/// came after it does.
#[test]
fn a_task_that_panics_does_not_run_twice_in_its_slot() {
    let seen: Arc<Mutex<Vec<&str>>> = Arc::default();
    let mut executive = CyclicExecutive::with_clock(clock(Duration::from_millis(1), 1)).unwrap();
    for name in ["first", "breaks", "last"] {
        let seen = seen.clone();
        let task = PhaseTask::every_cycle(name, PhaseId(0), move |_| {
            seen.lock().unwrap().push(name);
            // The lock is free again here.
            assert_ne!(name, "breaks");
        });
        executive.add_task(task).unwrap();
    }
    let step = catch_unwind(AssertUnwindSafe(|| {
        executive.step_at_elapsed(Duration::ZERO)
    }));
    assert!(step.is_err());
    assert_eq!(
        executive
            .step_at_elapsed(Duration::ZERO)
            .unwrap()
            .fired_tasks,
        1
    );
    assert_eq!(*seen.lock().unwrap(), ["first", "breaks", "last"]);
}

#[test]
fn the_trace_tells_of_the_gap_the_phase_and_the_task() {
    let events: Arc<Mutex<Vec<(TraceEventKind, u128)>>> = Arc::default();
    let log = events.clone();
    let slot = Duration::from_millis(1);
    let mut executive = CyclicExecutive::with_clock(clock(slot, 2)).unwrap();
    executive
        .set_trace_hook(move |kind, tick, _| log.lock().unwrap().push((kind, tick.slot_index)));
    executive
        .add_task(PhaseTask::every_cycle("t", PhaseId(1), |_| {}))
        .unwrap();
    for at in [0, 1, 4] {
        executive.step_at_elapsed(slot * at).unwrap();
    }
    use TraceEventKind::{MissedWindow, PhaseRollover, TaskFire};
    assert_eq!(
        *events.lock().unwrap(),
        [
            (PhaseRollover, 0),
            (PhaseRollover, 1),
            (TaskFire, 1),
            (MissedWindow, 4),
            (PhaseRollover, 4)
        ]
    );
}

#[test]
fn an_authority_refuses_in_the_order_it_says_and_does_not_know_its_clone() {
    let window = Window::new(2, 0b01, 0).unwrap();
    let mut authority = Authority::new(7);
    let mut clone = authority.clone();
    let capability = authority.issue(window);
    let foreign = Authority::new(8).issue(window);
    assert_eq!(
        authority.validate(foreign, Tick(1)),
        Err(TemporalError::WrongDomain)
    );
    authority.transition().unwrap();
    assert_eq!(
        authority.validate(capability, Tick(1)),
        Err(TemporalError::ExpiredAuthority)
    );
    // The clone stayed behind, and has the same domain.
    assert_eq!(clone.validate(capability, Tick(0)), Ok(()));
    assert_eq!(
        clone.validate(capability, Tick(1)),
        Err(TemporalError::NotEligible { tick: 1 })
    );
    clone.transition().unwrap();
    assert!(clone.validate(capability, Tick(0)).is_err());
}

#[repr(align(16))]
struct Aligned(#[allow(dead_code)] u64);

/// Every pair of phases with the most there can be, 256: they fill the top byte.
#[test]
fn a_pointer_is_good_in_the_phase_it_was_issued_in() {
    let mut value = Aligned(1);
    let pointer = NonNull::from(&mut value);
    let slot = Duration::from_millis(1);
    let authority = TemporalPointerAuthority::<4>::new(clock(slot, 256), 15).unwrap();
    for issued in (0..256u32).step_by(if cfg!(miri) { 51 } else { 1 }) {
        let handle = authority.issue_at_elapsed(pointer, slot * issued).unwrap();
        assert_eq!((handle.phase() as u32, handle.domain()), (issued, 15));
        for now in [issued, issued + 256, issued + 1, issued + 255] {
            let result = authority.validate_at_elapsed(handle, slot * now);
            if now % 256 == issued {
                assert_eq!(result, Ok(pointer));
            } else {
                let expected = now as usize % 256;
                let found = issued as usize;
                assert_eq!(
                    result,
                    Err(TemporalError::PhaseMismatch { expected, found })
                );
            }
        }
    }
    let handle = authority.issue_at_elapsed(pointer, slot).unwrap();
    // The value has no `Debug`, the handle does.
    assert!(format!("{handle:?}").contains("phase: 1"));
    assert!(matches!(
        TemporalPointerAuthority::<4>::new(clock(slot, 1), 16),
        Err(TemporalError::Tag(_))
    ));
}

/// What the accessors say is what was given and what is compared.
#[test]
fn the_accessors_give_what_was_put_in() {
    let window = Window::new(9, 0b101, 13).unwrap();
    let parts = (window.period(), window.mask(), window.phase_offset());
    assert_eq!(parts, (9, 0b101, 13 % 9));

    let mut authority = Authority::new(77);
    let first = authority.issue(window);
    authority.transition().unwrap();
    authority.transition().unwrap();
    let third = authority.issue(window);
    assert_eq!((first.domain(), first.generation()), (77, 1));
    assert_eq!((third.domain(), third.generation()), (77, 3));
    assert_eq!((authority.domain(), authority.generation()), (77, 3));
    assert_eq!(third.window(), window);

    let mut value = Aligned(1);
    let pointer = NonNull::from(&mut value);
    let slot = Duration::from_millis(1);
    let mut authority = TemporalPointerAuthority::<4>::new(clock(slot, 4), 5).unwrap();
    authority.transition().unwrap();
    authority.transition().unwrap();
    let handle = authority.issue_at_elapsed(pointer, slot * 3).unwrap();
    assert_eq!((authority.generation(), handle.generation()), (3, 3));
    let top = 3 << (usize::BITS - 8);
    if pointer.as_ptr() as usize >> (usize::BITS - 8) == 0 {
        assert_eq!(handle.word(), top | pointer.as_ptr() as usize | 5);
    }
}

/// By the real clock, with bounds that a slow machine keeps to as well.
#[test]
fn running_for_a_while_steps_until_the_time_is_up() {
    let started = Instant::now();
    let slot = Duration::from_millis(1);
    let (mut executive, slots) = every_slot(slot);
    // A sleep over many slots, so that the task runs a few times and not a hundred.
    executive.set_idle_strategy(IdleStrategy::Sleep(slot * 20));
    executive.run_for(slot * 50).unwrap();
    assert!(started.elapsed() >= slot * 50);
    let slots = slots.lock().unwrap();
    // At 0, 20 and 40 at best, and at least once more after the first.
    assert!((2..=3).contains(&slots.len()), "{slots:?}");
    assert!(*slots.last().unwrap() >= 20, "{slots:?}");
    assert!(executive.clock().elapsed() >= slot * 50);

    // No time at all: not one step.
    let (mut executive, slots) = every_slot(slot);
    executive.run_for(Duration::ZERO).unwrap();
    assert!(slots.lock().unwrap().is_empty());
}
