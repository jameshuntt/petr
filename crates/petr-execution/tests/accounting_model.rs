//! What is taken is given back exactly once: petr-resource and petr-execution against models
//! written from their documentation, and petr-temporal's executive when a task panics.
//!
//! A test whose name begins with `condition_` shows something that is accepted or lost and that
//! a caller has to know about.

use std::num::{NonZeroU64, NonZeroUsize};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use petr_affinity::{CpuId, CpuSet, Placement};
use petr_core::{Key, PortHint};
use petr_execution::{
    AdmittedPlan, ExecutionAuthority, ExecutionAuthorityStatus, ExecutionError, ExecutionPlan,
    HandlerSpec, Obligation, ResourceNeed,
};
use petr_resource::{
    ChunkClass, ResourceHandle, ResourceKind, ResourceManager, ResourceOp, ResourcePool,
    ResourceSelector,
};
use petr_temporal::{
    CyclicExecutive, MissedWindowPolicy, PhaseClock, PhaseId, PhaseTask, TemporalError,
    TemporalPointerAuthority, Tick, Window,
};

/// The panics that these tests make on purpose begin with `on purpose:`. They are not printed.
fn quiet() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = info.payload();
            let text = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
            if !text.is_some_and(|text| text.starts_with("on purpose:")) {
                default(info);
            }
        }));
    });
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }
}

fn selector(kind: ResourceKind) -> ResourceSelector {
    ResourceSelector {
        kind,
        class: ChunkClass::K4,
        op: match kind {
            ResourceKind::Ram | ResourceKind::Storage => ResourceOp::Allocate,
            ResourceKind::FilePatch | ResourceKind::Network => ResourceOp::Commit,
        },
        hint: PortHint::Integer,
    }
}

// ------------------------------------------------------------------ petr-resource

const RAM: u32 = 3;

#[derive(Clone, Copy, Debug)]
enum Step {
    Ram(u32),
    Patch(u32),
    Release(usize),
    ReleaseOtherGeneration(usize),
    NotAnAllocation,
}

/// Every sequence of five steps. After each step the two counters are what a ledger written by
/// hand says, an acquisition succeeds exactly when there is enough, and a release succeeds
/// exactly when that allocation is alive.
#[test]
fn resource_every_sequence_of_five_steps() {
    let mut alphabet = vec![
        Step::Ram(1),
        Step::Ram(2),
        Step::Patch(1),
        Step::NotAnAllocation,
    ];
    for nth in 0..4 {
        alphabet.push(Step::Release(nth));
    }
    for nth in 0..2 {
        alphabet.push(Step::ReleaseOtherGeneration(nth));
    }
    let depth = 5u32;
    let mut sequence = vec![alphabet[0]; depth as usize];
    for code in 0..(alphabet.len() as u64).pow(depth) {
        let mut rest = code;
        for place in sequence.iter_mut() {
            *place = alphabet[(rest % alphabet.len() as u64) as usize];
            rest /= alphabet.len() as u64;
        }
        let mut manager: ResourceManager =
            ResourceManager::with_key(1, ResourcePool::new(RAM, 0), Key::from_seed(1));
        // The ledger: every handle ever issued, what it stands for, and whether it is alive.
        let mut issued: Vec<(ResourceHandle, ResourceKind, u32, bool)> = Vec::new();
        for step in &sequence {
            let ram_out: u32 = issued
                .iter()
                .filter(|(_, kind, _, alive)| *alive && *kind == ResourceKind::Ram)
                .map(|(_, _, chunks, _)| chunks)
                .sum();
            match *step {
                Step::Ram(chunks) => {
                    let result = manager.acquire(ResourceKind::Ram, ChunkClass::K4, chunks);
                    assert_eq!(result.is_ok(), RAM - ram_out >= chunks, "{sequence:?}");
                    if let Ok(handle) = result {
                        issued.push((handle, ResourceKind::Ram, chunks, true));
                    }
                }
                Step::Patch(chunks) => {
                    let handle = manager
                        .acquire(ResourceKind::FilePatch, ChunkClass::K4, chunks)
                        .unwrap();
                    issued.push((handle, ResourceKind::FilePatch, chunks, true));
                }
                Step::NotAnAllocation => {
                    let release = ResourceSelector {
                        op: ResourceOp::Release,
                        ..selector(ResourceKind::Ram)
                    };
                    assert!(manager.allocate(release, 1).is_err());
                }
                Step::Release(nth) => {
                    if let Some(entry) = issued.get_mut(nth) {
                        assert_eq!(manager.release(entry.0).is_ok(), entry.3, "{sequence:?}");
                        entry.3 = false;
                    }
                }
                Step::ReleaseOtherGeneration(nth) => {
                    if let Some(entry) = issued.get(nth) {
                        let forged = entry
                            .0
                            .with_generation(entry.0.generation().wrapping_add(1));
                        assert!(manager.release(forged).is_err(), "{sequence:?}");
                    }
                }
            }
            let out = |wanted: ResourceKind| -> u32 {
                issued
                    .iter()
                    .filter(|(_, kind, _, alive)| *alive && *kind == wanted)
                    .map(|(_, _, chunks, _)| chunks)
                    .sum()
            };
            assert_eq!(manager.pool().ram_chunks, RAM - out(ResourceKind::Ram));
            assert_eq!(
                manager.pool().file_patch_chunks,
                out(ResourceKind::FilePatch)
            );
            assert_eq!(manager.pool().storage_chunks, 0);
            // Exactly the live handles validate.
            for (handle, _, _, alive) in &issued {
                assert_eq!(manager.validate(*handle).is_ok(), *alive, "{sequence:?}");
            }
        }
    }
}

/// Documented: two managers with one pool id and one key accept each other's handles.
#[test]
fn condition_two_managers_with_one_id_and_key_share_handles() {
    let make = || -> ResourceManager {
        ResourceManager::with_key(1, ResourcePool::new(4, 0), Key::from_seed(1))
    };
    let (mut a, mut b) = (make(), make());
    let from_a = a.acquire(ResourceKind::Ram, ChunkClass::K4, 2).unwrap();
    b.acquire(ResourceKind::Ram, ChunkClass::K4, 2).unwrap();
    assert!(b.release(from_a).is_ok());
    // With another id it is refused.
    let mut c: ResourceManager =
        ResourceManager::with_key(2, ResourcePool::new(4, 0), Key::from_seed(1));
    c.acquire(ResourceKind::Ram, ChunkClass::K4, 2).unwrap();
    assert!(c.release(from_a).is_err());
}

// ------------------------------------------------------------------ petr-execution

const CPUS: usize = 3;
const POOL: (u32, u32) = (6, 3);

fn window() -> Window {
    Window::new(1, 1, 0).unwrap()
}

fn random_spec(id: u32, random: &mut Random) -> HandlerSpec {
    let cpu = CpuId(random.below(CPUS as u64 + 1) as usize);
    let placement = match random.below(4) {
        0 => Placement::Require(cpu),
        1 => Placement::Prefer(cpu),
        _ => Placement::Any,
    };
    let obligation = if random.below(2) == 0 {
        Obligation::Required
    } else {
        Obligation::Opportunistic
    };
    let chunks = random.below(5) as u32;
    let resource = match random.below(5) {
        0 => None,
        1 | 2 => Some(ResourceKind::Ram),
        3 => Some(ResourceKind::Storage),
        _ => Some(ResourceKind::FilePatch),
    }
    .map(|kind| ResourceNeed {
        selector: selector(kind),
        chunks,
    });
    HandlerSpec {
        id,
        name: "task",
        window: window(),
        placement,
        obligation,
        resource,
    }
}

/// The admission as its documentation tells it: CPUs first, then resources, required work
/// before opportunistic work, by handler id. `None` if the admission is an error.
fn admitted_by_the_documentation(specs: &[HandlerSpec]) -> Option<Vec<(u32, CpuId)>> {
    let free = |occupied: &[CpuId]| (0..CPUS).map(CpuId).find(|cpu| !occupied.contains(cpu));
    let mut occupied: Vec<CpuId> = Vec::new();
    let mut placed: Vec<(u32, CpuId)> = Vec::new();
    let required = |spec: &&HandlerSpec| spec.obligation == Obligation::Required;
    for spec in specs.iter().filter(required) {
        if let Placement::Require(cpu) = spec.placement {
            if cpu.0 >= CPUS || occupied.contains(&cpu) {
                return None;
            }
            occupied.push(cpu);
            placed.push((spec.id, cpu));
        }
    }
    for spec in specs.iter().filter(required) {
        let cpu = match spec.placement {
            Placement::Require(_) => continue,
            Placement::Prefer(cpu) if cpu.0 < CPUS && !occupied.contains(&cpu) => cpu,
            _ => free(&occupied)?,
        };
        occupied.push(cpu);
        placed.push((spec.id, cpu));
    }
    for spec in specs.iter().filter(|spec| !required(spec)) {
        let cpu = match spec.placement {
            Placement::Require(cpu) if cpu.0 < CPUS && !occupied.contains(&cpu) => Some(cpu),
            Placement::Require(_) => None,
            Placement::Prefer(cpu) if cpu.0 < CPUS && !occupied.contains(&cpu) => Some(cpu),
            _ => free(&occupied),
        };
        if let Some(cpu) = cpu {
            occupied.push(cpu);
            placed.push((spec.id, cpu));
        }
    }
    let (mut ram, mut storage) = POOL;
    let mut admitted = Vec::new();
    for want_required in [true, false] {
        for spec in specs.iter().filter(|spec| required(spec) == want_required) {
            let Some((_, cpu)) = placed.iter().find(|(id, _)| *id == spec.id) else {
                continue;
            };
            let counter = match spec.resource.map(|need| need.selector.kind) {
                Some(ResourceKind::Ram) => Some(&mut ram),
                Some(ResourceKind::Storage) => Some(&mut storage),
                _ => None,
            };
            if let (Some(counter), Some(need)) = (counter, spec.resource) {
                if *counter < need.chunks {
                    if want_required {
                        return None;
                    }
                    continue;
                }
                *counter -= need.chunks;
            }
            admitted.push((spec.id, *cpu));
        }
    }
    admitted.sort();
    Some(admitted)
}

fn fresh_pool() -> ResourcePool {
    ResourcePool::new(POOL.0, POOL.1)
}

/// Random plans of five handlers. The admission is the one the documentation tells. However the
/// admitted plan ends (dropped, some handlers completed, cancelled or revoked first, or dropped
/// by a panic in a handler's scope) the pool is afterwards exactly what it was, every authority
/// is terminal with the reason it was given, and nothing can be finished twice.
#[test]
fn execution_gives_back_what_it_took_on_every_path() {
    quiet();
    let mut random = Random(0x51_2D_0C_0FFE_E123);
    let mut manager: ResourceManager =
        ResourceManager::with_key(7, fresh_pool(), Key::from_seed(2));
    let (mut admissions, mut refusals, mut panics) = (0, 0, 0);
    for round in 0..if cfg!(miri) { 40 } else { 2000 } {
        let specs: Vec<HandlerSpec> = (1..=5).map(|id| random_spec(id, &mut random)).collect();
        let mut plan = ExecutionPlan::new(CpuSet::from_count(CPUS).unwrap());
        for spec in &specs {
            plan.insert(*spec).unwrap();
        }
        let expected = admitted_by_the_documentation(&specs);
        let result = plan.admit(&mut manager, Tick(round));
        let accepted = result.is_ok();
        assert_eq!(accepted, expected.is_some(), "round {round}: {specs:?}");
        if !accepted {
            drop(result);
            refusals += 1;
            assert_eq!(
                manager.pool(),
                &fresh_pool(),
                "round {round}: a refusal took chunks"
            );
            continue;
        }
        let mut admitted = result.unwrap();
        admissions += 1;
        let got: Vec<(u32, CpuId)> = admitted.handlers().iter().map(|h| (h.id, h.cpu)).collect();
        assert_eq!(Some(&got), expected.as_ref(), "round {round}: {specs:?}");
        for handler in admitted.handlers() {
            let spec = specs.iter().find(|spec| spec.id == handler.id).unwrap();
            assert_eq!(
                handler.resource.map(|handle| handle.chunks()),
                spec.resource.map(|need| need.chunks)
            );
        }

        let mut tokens: Vec<(ExecutionAuthority, ExecutionAuthorityStatus)> = got
            .iter()
            .map(|(id, _)| {
                let token = admitted.lease(*id).unwrap().authority();
                assert!(token.is_active());
                (token, ExecutionAuthorityStatus::Revoked)
            })
            .collect();
        for _ in 0..random.below(7) {
            let id = 1 + random.below(6) as u32;
            let (reason, result) = match random.below(3) {
                0 => (
                    ExecutionAuthorityStatus::Completed,
                    admitted.complete_handler(id),
                ),
                1 => (
                    ExecutionAuthorityStatus::Cancelled,
                    admitted.cancel_handler(id),
                ),
                _ => (
                    ExecutionAuthorityStatus::Revoked,
                    admitted.revoke_handler(id),
                ),
            };
            let place = got.iter().position(|(admitted_id, _)| *admitted_id == id);
            match (place, result) {
                (None, Err(ExecutionError::UnknownHandler(unknown))) => assert_eq!(unknown, id),
                (Some(place), Ok(())) => {
                    assert!(tokens[place].0.is_active() == false);
                    assert_eq!(tokens[place].0.status(), reason);
                    tokens[place].1 = reason;
                    assert!(admitted.handler(id).unwrap().resource.is_none());
                }
                (Some(place), Err(ExecutionError::AuthorityTerminal { handler_id, status })) => {
                    assert_eq!((handler_id, status), (id, tokens[place].1));
                    assert_eq!(
                        tokens[place].0.status(),
                        status,
                        "a second finish changed it"
                    );
                }
                (place, result) => panic!("round {round}: {place:?} {result:?}"),
            }
        }
        // A handler that has finished is not run by the plan.
        for ((id, _), (token, _)) in got.iter().zip(&tokens) {
            let mut env = 0u32;
            let mut built = false;
            let ran = admitted.run_scoped(*id, &mut env, |_| built = true);
            assert_eq!(ran.is_ok(), token.is_active());
            assert_eq!(built, token.is_active());
        }
        let panic_in = got
            .iter()
            .zip(&tokens)
            .find(|(_, (token, _))| token.is_active())
            .map(|((id, _), _)| *id);
        match (random.below(3), panic_in) {
            (0, Some(id)) => {
                panics += 1;
                let unwound = catch_unwind(AssertUnwindSafe(move || {
                    let admitted = admitted;
                    let mut env = 0u32;
                    let _ = admitted.run_scoped(id, &mut env, |_| panic!("on purpose: build"));
                }));
                assert!(unwound.is_err());
            }
            _ => drop(admitted),
        }
        assert_eq!(manager.pool(), &fresh_pool(), "round {round}: {specs:?}");
        for (token, reason) in &tokens {
            assert_eq!(token.status(), *reason, "round {round}");
        }
    }
    println!("{admissions} admissions, {refusals} refusals, {panics} ended by a panic");
    assert!(admissions > 100 && refusals > 100 && panics > 30 || cfg!(miri));
}

fn one_handler_plan() -> ExecutionPlan {
    let mut plan = ExecutionPlan::new(CpuSet::from_count(1).unwrap());
    plan.insert(HandlerSpec {
        id: 1,
        name: "task",
        window: window(),
        placement: Placement::Any,
        obligation: Obligation::Required,
        resource: Some(ResourceNeed {
            selector: selector(ResourceKind::Ram),
            chunks: 4,
        }),
    })
    .unwrap();
    plan
}

/// An admitted plan gives back in its destructor. A plan that is forgotten has none: its chunks
/// stay taken for the life of the manager and its authorities stay active for ever.
#[test]
fn condition_a_forgotten_plan_gives_nothing_back() {
    let plan = one_handler_plan();
    let mut manager: ResourceManager =
        ResourceManager::with_key(7, fresh_pool(), Key::from_seed(2));
    let admitted = plan.admit(&mut manager, Tick(0)).unwrap();
    let token = admitted.lease(1).unwrap().authority();
    let handle = admitted.handler(1).unwrap().resource.unwrap();
    std::mem::forget(admitted);
    assert_eq!(manager.pool().ram_chunks, POOL.0 - 4);
    assert!(token.is_active());
    // The next admission of the same work finds too little.
    assert!(matches!(
        plan.admit(&mut manager, Tick(1)),
        Err(ExecutionError::Resource(_))
    ));
    // The copy of the handle is the only way back.
    manager.release(handle).unwrap();
    assert_eq!(manager.pool(), &fresh_pool());
    assert!(token.is_active(), "and nothing ends the authority");
}

/// While a handler is active the plan runs it as often as it is asked. When it has finished, a
/// lease is there to look at, and refuses wherever it can answer with an error.
#[test]
fn a_finished_handler_is_not_pinned_and_a_lease_to_run_it_is_refused() {
    type Finish = fn(&mut AdmittedPlan<'_, 4>, u32) -> Result<(), ExecutionError>;
    let ends: [(Finish, ExecutionAuthorityStatus); 3] = [
        (
            |plan, id| plan.complete_handler(id),
            ExecutionAuthorityStatus::Completed,
        ),
        (
            |plan, id| plan.cancel_handler(id),
            ExecutionAuthorityStatus::Cancelled,
        ),
        (
            |plan, id| plan.revoke_handler(id),
            ExecutionAuthorityStatus::Revoked,
        ),
    ];
    for (finish, expected) in ends {
        let plan = one_handler_plan();
        let mut manager: ResourceManager<4> =
            ResourceManager::with_key(7, fresh_pool(), Key::from_seed(2));
        let mut admitted = plan.admit(&mut manager, Tick(0)).unwrap();
        let mut env = 0u32;
        let mut runs = 0;
        for _ in 0..2 {
            admitted.run_scoped(1, &mut env, |_| runs += 1).unwrap();
        }
        let lease = admitted.active_lease(1).unwrap();
        assert!(lease.is_active());
        let _ = lease.run_scoped(&mut env, |_| runs += 1);
        assert_eq!(runs, 3);

        finish(&mut admitted, 1).unwrap();
        let terminal = |result: Result<(), ExecutionError>| {
            assert!(
                matches!(
                    &result,
                    Err(ExecutionError::AuthorityTerminal { handler_id: 1, status }) if *status == expected
                ),
                "{result:?}"
            );
        };
        terminal(admitted.active_lease(1).map(drop));
        terminal(admitted.run_scoped(1, &mut env, |_| runs += 1).map(drop));
        terminal(admitted.pin_current(1));

        let lease = admitted.lease(1).unwrap();
        assert!(!lease.is_active());
        assert_eq!(lease.authority().status(), expected);
        assert!(lease.handler().resource.is_none());
        terminal(lease.pin_current());
        terminal(lease.run_bound_scoped(&mut env, |_| runs += 1).map(drop));
        assert_eq!(runs, 3);
        // The two that return a report cannot refuse: their documentation says so.
        let _ = lease.run_scoped(&mut env, |_| runs += 1);
        assert_eq!(runs, 4);
        assert!(matches!(
            admitted.active_lease(9).map(drop),
            Err(ExecutionError::UnknownHandler(9))
        ));
    }
}

/// A token on another thread sees the end of its handler, and the end of the plan.
#[test]
fn authority_on_another_thread_sees_the_end() {
    let plan = one_handler_plan();
    let mut manager: ResourceManager =
        ResourceManager::with_key(7, fresh_pool(), Key::from_seed(2));
    for complete in [true, false] {
        let mut admitted = plan.admit(&mut manager, Tick(0)).unwrap();
        let token = admitted.lease(1).unwrap().authority();
        let watcher = std::thread::spawn(move || {
            let mut seen = Vec::new();
            loop {
                let status = token.status();
                if seen.last() != Some(&status) {
                    seen.push(status);
                }
                if status.is_terminal() {
                    return seen;
                }
                std::thread::yield_now();
            }
        });
        if complete {
            admitted.complete_handler(1).unwrap();
        }
        drop(admitted);
        let seen = watcher.join().unwrap();
        let end = if complete {
            ExecutionAuthorityStatus::Completed
        } else {
            ExecutionAuthorityStatus::Revoked
        };
        // Active at most once and first, then the one terminal state: never back, never two.
        assert_eq!(seen.last(), Some(&end));
        assert!(
            seen.len() <= 2 && (seen.len() == 1 || seen[0] == ExecutionAuthorityStatus::Active)
        );
    }
}

/// A chain of dependencies that is long, and a cycle at its end, without a deep stack.
#[test]
fn a_long_chain_of_dependencies_needs_no_deep_stack() {
    let run = || {
        let length = if cfg!(miri) { 300 } else { 20_000 };
        let mut plan = ExecutionPlan::new(CpuSet::from_count(1).unwrap());
        for id in 0..length {
            plan.insert(HandlerSpec {
                id,
                name: "task",
                window: window(),
                placement: Placement::Any,
                obligation: Obligation::Opportunistic,
                resource: None,
            })
            .unwrap();
        }
        // Handler `id - 1` waits for handler `id`. The last check walks the whole chain.
        for id in 1..length {
            plan.add_dependency(id - 1, id).unwrap();
        }
        assert!(matches!(
            plan.add_dependency(length - 1, 0),
            Err(ExecutionError::DependencyCycle { .. })
        ));
        assert_eq!(plan.assignments(Tick(0)).unwrap().len(), 1);
    };
    // A stack that a recursion over 20,000 handlers would not fit in.
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}

// ------------------------------------------------------------------ petr-temporal

/// Tasks in every phase, one of which panics the first time it runs, under the policy that
/// replays missed slots. The step is made again after the panic. No task runs twice for one
/// slot, and none is left out.
#[test]
fn executive_runs_each_task_once_for_each_slot_across_a_panic() {
    quiet();
    for panic_at_slot in 0..12u128 {
        let slot = Duration::from_millis(1);
        let clock =
            PhaseClock::started_at(Instant::now(), slot, NonZeroUsize::new(4).unwrap()).unwrap();
        let mut executive = CyclicExecutive::with_clock(clock).unwrap();
        executive.set_missed_window_policy(MissedWindowPolicy::Replay { max_slots: 64 });
        let log: Arc<Mutex<Vec<(usize, u128)>>> = Arc::default();
        let panicked = Arc::new(Mutex::new(false));
        // Three tasks in each phase; the middle one of each phase can panic.
        for task in 0..12usize {
            let (log, panicked) = (Arc::clone(&log), Arc::clone(&panicked));
            executive
                .add_task(PhaseTask::new(
                    "task",
                    PhaseId(task % 4),
                    NonZeroU64::new(1).unwrap(),
                    0,
                    move |tick| {
                        log.lock().unwrap().push((task, tick.slot_index));
                        let mut panicked = panicked.lock().unwrap();
                        if (4..8).contains(&task) && tick.slot_index == panic_at_slot && !*panicked
                        {
                            *panicked = true;
                            drop(panicked);
                            panic!("on purpose: task");
                        }
                    },
                ))
                .unwrap();
        }
        let last = 11u32;
        // Slot 0 alone, then all the others in one step that replays them. A step that a task
        // panicked in is made again.
        for elapsed in [Duration::ZERO, slot * last] {
            let mut attempts = 0;
            loop {
                attempts += 1;
                let step = catch_unwind(AssertUnwindSafe(|| executive.step_at_elapsed(elapsed)));
                if let Ok(report) = step {
                    report.unwrap();
                    break;
                }
                assert!(attempts < 3);
            }
        }
        let mut log = log.lock().unwrap().clone();
        log.sort_unstable();
        let mut expected: Vec<(usize, u128)> = (0..12usize)
            .flat_map(|task| {
                (0..=u128::from(last))
                    .filter(move |slot| *slot as usize % 4 == task % 4)
                    .map(move |slot| (task, slot))
            })
            .collect();
        expected.sort_unstable();
        assert_eq!(log, expected, "panic at slot {panic_at_slot}");
    }
}

/// A step that is refused for missed slots runs nothing and forgets nothing.
#[test]
fn a_refused_step_runs_nothing() {
    let slot = Duration::from_millis(1);
    let clock =
        PhaseClock::started_at(Instant::now(), slot, NonZeroUsize::new(2).unwrap()).unwrap();
    let mut executive = CyclicExecutive::with_clock(clock).unwrap();
    executive.set_missed_window_policy(MissedWindowPolicy::Error);
    let runs = Arc::new(Mutex::new(0));
    let counter = Arc::clone(&runs);
    executive
        .add_task(PhaseTask::every_cycle("task", PhaseId(0), move |_| {
            *counter.lock().unwrap() += 1
        }))
        .unwrap();
    executive.step_at_elapsed(Duration::ZERO).unwrap();
    for _ in 0..3 {
        assert_eq!(
            executive.step_at_elapsed(slot * 4),
            Err(TemporalError::MissedSlots {
                expected: 1,
                observed: 4
            })
        );
    }
    assert_eq!(*runs.lock().unwrap(), 1);
    executive.set_missed_window_policy(MissedWindowPolicy::Replay { max_slots: 3 });
    let report = executive.step_at_elapsed(slot * 4).unwrap();
    assert_eq!((report.evaluated_slots, report.fired_tasks), (4, 2));
    assert_eq!(*runs.lock().unwrap(), 3);
}

/// `Replay { max_slots }` says that larger gaps fail closed. A gap of more slots than a `usize`
/// counts is larger than every `max_slots`, the largest one too.
///
/// Bounded: the task ends a replay that goes on, after 1,000 slots.
#[test]
fn replay_refuses_a_gap_that_no_usize_holds() {
    quiet();
    let clock = PhaseClock::started_at(
        Instant::now(),
        Duration::from_nanos(1),
        NonZeroUsize::new(1).unwrap(),
    )
    .unwrap();
    let mut executive = CyclicExecutive::with_clock(clock.clone()).unwrap();
    executive.set_missed_window_policy(MissedWindowPolicy::Replay {
        max_slots: usize::MAX,
    });
    let runs = Arc::new(Mutex::new(0u32));
    let counter = Arc::clone(&runs);
    executive
        .add_task(PhaseTask::every_cycle("task", PhaseId(0), move |_| {
            let mut runs = counter.lock().unwrap();
            *runs += 1;
            if *runs > 1000 {
                drop(runs);
                panic!("on purpose: the replay goes on");
            }
        }))
        .unwrap();
    executive.step_at_elapsed(Duration::ZERO).unwrap();
    // 2^70 slots later: more than a `usize` counts, where it has 64 bits too.
    let mut tick = clock.tick_at_elapsed(Duration::ZERO);
    tick.slot_index = 1 << 70;
    tick.cycle_index = 1 << 70;
    let step = catch_unwind(AssertUnwindSafe(|| executive.step_tick(tick)));
    let Ok(result) = step else {
        panic!("a gap of 2^70 slots was replayed slot by slot under max_slots = usize::MAX");
    };
    assert!(
        matches!(result, Err(TemporalError::MissedSlots { .. })),
        "{result:?}"
    );
    assert_eq!(*runs.lock().unwrap(), 1);
}

/// A pointer handle is refused after a transition, in another phase and by another domain. A
/// clone of the authority accepts it, as the documentation says.
#[test]
fn temporal_pointer_handles_end_with_the_generation() {
    let slot = Duration::from_millis(1);
    let clock =
        PhaseClock::started_at(Instant::now(), slot, NonZeroUsize::new(256).unwrap()).unwrap();
    let mut authority = TemporalPointerAuthority::<3>::new(clock.clone(), 5).unwrap();
    let mut value = 1u64;
    let pointer = NonNull::from(&mut value);
    for phase in [0u32, 1, 255] {
        let handle = authority.issue_at_elapsed(pointer, slot * phase).unwrap();
        assert_eq!(handle.phase() as u32, phase);
        assert_eq!(
            authority.validate_at_elapsed(handle, slot * phase),
            Ok(pointer)
        );
        // The same phase of a later cycle.
        assert_eq!(
            authority.validate_at_elapsed(handle, slot * (phase + 256 * 3)),
            Ok(pointer)
        );
        for other in (0..256u32).filter(|other| *other != phase) {
            assert!(authority.validate_at_elapsed(handle, slot * other).is_err());
        }
        let clone = authority.clone();
        assert_eq!(clone.validate_at_elapsed(handle, slot * phase), Ok(pointer));
        let other_domain = TemporalPointerAuthority::<3>::new(clock.clone(), 6).unwrap();
        assert_eq!(
            other_domain.validate_at_elapsed(handle, slot * phase),
            Err(TemporalError::WrongDomain)
        );
        authority.transition().unwrap();
        assert_eq!(
            authority.validate_at_elapsed(handle, slot * phase),
            Err(TemporalError::ExpiredAuthority)
        );
        // The clone did not go on, and still accepts.
        assert_eq!(clone.validate_at_elapsed(handle, slot * phase), Ok(pointer));
    }
}
