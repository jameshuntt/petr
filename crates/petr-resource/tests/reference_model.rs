//! `ResourceManager` and `ResourceScheduler` against a model that shares no code with them.
//!
//! The model keeps no counter. It keeps the list of live grants, and works out what the pool
//! has to be from what it was at the start. What an operation does is written down once more,
//! as a table, rather than asked of the crate.

use petr_core::{Key, PortHint};
use petr_resource::{
    ChunkClass, ResourceEffect, ResourceError, ResourceHandle, ResourceKind, ResourceManager,
    ResourceOp, ResourcePool, ResourceRefusal, ResourceScheduler, ResourceSelector,
};
use proptest::prelude::*;

const KINDS: [ResourceKind; 4] = [
    ResourceKind::Ram,
    ResourceKind::Storage,
    ResourceKind::FilePatch,
    ResourceKind::Network,
];

const OPS: [ResourceOp; 5] = [
    ResourceOp::Allocate,
    ResourceOp::Release,
    ResourceOp::Grow,
    ResourceOp::Shrink,
    ResourceOp::Commit,
];

/// Rows are `KINDS`, columns are `OPS`: `A` takes from the counter, `r` and `Q` add to it, `0`
/// does nothing. Only the capital letters may be allocated.
const TABLE: [[char; 5]; 4] = [
    ['A', 'r', 'A', 'r', '0'],
    ['A', 'r', 'A', 'r', '0'],
    ['0', '0', '0', '0', 'Q'],
    ['0', '0', '0', '0', 'Q'],
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Kind, operation, chunks.
    Allocate(usize, usize, u32),
    /// Release the n-th handle ever issued, live or not.
    Release(usize),
    /// Release the n-th handle with the generation of the m-th.
    Forge(usize, usize),
    /// Mark the n-th handle.
    Commit(usize),
}

struct Grant {
    kind: usize,
    chunks: u32,
    live: bool,
}

struct Model {
    start: [u32; 4],
    grants: Vec<Grant>,
}

impl Model {
    /// The counters, worked out from the grants. Wide enough not to wrap.
    fn counters(&self) -> [i64; 4] {
        let mut out = self.start.map(i64::from);
        for grant in self.grants.iter().filter(|grant| grant.live) {
            let chunks = i64::from(grant.chunks);
            out[grant.kind] += if grant.kind < 2 { -chunks } else { chunks };
        }
        out
    }

    fn may_allocate(&self, kind: usize, op: usize, chunks: u32) -> bool {
        let now = self.counters()[kind];
        match TABLE[kind][op] {
            'A' => i64::from(chunks) <= now,
            'Q' => now + i64::from(chunks) <= i64::from(u32::MAX),
            _ => false,
        }
    }
}

fn pool_of(counters: [u32; 4]) -> ResourcePool {
    ResourcePool {
        ram_chunks: counters[0],
        storage_chunks: counters[1],
        file_patch_chunks: counters[2],
        network_chunks: counters[3],
    }
}

fn counters_of(pool: &ResourcePool) -> [i64; 4] {
    [
        pool.ram_chunks,
        pool.storage_chunks,
        pool.file_patch_chunks,
        pool.network_chunks,
    ]
    .map(i64::from)
}

fn selector(kind: usize, op: usize) -> ResourceSelector {
    ResourceSelector {
        kind: KINDS[kind],
        class: ChunkClass::K64,
        op: OPS[op],
        hint: PortHint::Store,
    }
}

/// Run `steps` on both and compare after each one. Steps about handles that were never issued
/// are left out.
fn compare(start: [u32; 4], steps: &[Step]) {
    let mut real = ResourceManager::<4>::with_key(3, pool_of(start), Key::from_seed(77));
    let mut model = Model {
        start,
        grants: Vec::new(),
    };
    let mut handles: Vec<ResourceHandle<4>> = Vec::new();

    for (at, step) in steps.iter().enumerate() {
        let seen = || format!("step {at} of {steps:?} from {start:?}");
        match *step {
            Step::Allocate(kind, op, chunks) => {
                let expected = model.may_allocate(kind, op, chunks);
                match real.allocate(selector(kind, op), chunks) {
                    Ok(handle) => {
                        assert!(expected, "granted: {}", seen());
                        assert_eq!(handle.chunks(), chunks);
                        handles.push(handle);
                        model.grants.push(Grant {
                            kind,
                            chunks,
                            live: true,
                        });
                    }
                    Err(error) => {
                        assert!(!expected, "refused with {error}: {}", seen());
                        // The second refusal is the first one with its exact reason.
                        let exact = real.try_allocate(selector(kind, op), chunks).unwrap_err();
                        let now = u32::try_from(model.counters()[kind]).unwrap();
                        let not_enough = |available| ResourceError::NotEnough {
                            kind: KINDS[kind],
                            requested: chunks,
                            available,
                        };
                        let (nearest, fits) = match TABLE[kind][op] {
                            'A' => (
                                not_enough(now),
                                matches!(exact, ResourceRefusal::NotEnough { .. }),
                            ),
                            'Q' => (
                                not_enough(u32::MAX - now),
                                matches!(exact, ResourceRefusal::CounterOverflow { .. }),
                            ),
                            _ => (
                                ResourceError::InvalidHandle,
                                matches!(exact, ResourceRefusal::NotAnAllocation { .. }),
                            ),
                        };
                        assert!(fits, "{exact:?}: {}", seen());
                        assert_eq!(error, nearest, "{}", seen());
                        assert_eq!(error, exact.into(), "{}", seen());
                    }
                }
            }
            Step::Release(n) if n < handles.len() => {
                let was_live = std::mem::replace(&mut model.grants[n].live, false);
                assert_eq!(real.release(handles[n]).is_ok(), was_live, "{}", seen());
            }
            Step::Forge(n, m) if n < handles.len() && m < handles.len() && n != m => {
                let forged = handles[n].with_generation(handles[m].generation());
                assert!(real.release(forged).is_err(), "{}", seen());
            }
            Step::Commit(n) if n < handles.len() => {
                let live = model.grants[n].live;
                assert_eq!(real.commit(handles[n]).is_ok(), live, "{}", seen());
            }
            _ => {}
        }
        assert_eq!(counters_of(real.pool()), model.counters(), "{}", seen());
        for (handle, grant) in handles.iter().zip(&model.grants) {
            assert_eq!(real.validate(*handle).is_ok(), grant.live, "{}", seen());
        }
    }

    // Whatever happened, giving back what is left gives back the pool.
    for (handle, grant) in handles.iter().zip(&model.grants) {
        if grant.live {
            real.release(*handle).unwrap();
        }
    }
    assert_eq!(*real.pool(), pool_of(start), "after {steps:?}");
}

/// Every sequence of `depth` steps out of `alphabet`; returns how many there were.
fn exhaust(start: [u32; 4], alphabet: &[Step], depth: usize) -> usize {
    let mut digits = vec![0; depth];
    let mut steps = vec![alphabet[0]; depth];
    let mut count = 0;
    loop {
        for (step, digit) in steps.iter_mut().zip(&digits) {
            *step = alphabet[*digit];
        }
        compare(start, &steps);
        count += 1;
        let Some(place) = digits.iter().rposition(|d| d + 1 < alphabet.len()) else {
            return count;
        };
        digits[place] += 1;
        digits[place + 1..].fill(0);
    }
}

/// All 20 combinations of kind and operation, with nothing, some, all and too much asked for,
/// and releases between them: 83 steps, every sequence of three.
#[test]
fn every_short_sequence_of_every_operation() {
    let mut alphabet = Vec::new();
    for kind in 0..KINDS.len() {
        for op in 0..OPS.len() {
            for chunks in 0..=3 {
                alphabet.push(Step::Allocate(kind, op, chunks));
            }
        }
    }
    alphabet.extend([Step::Release(0), Step::Release(1), Step::Forge(0, 1)]);
    let depth = if cfg!(miri) { 1 } else { 3 };
    let count = exhaust([2, 2, 2, 2], &alphabet, depth);
    assert_eq!(count, alphabet.len().pow(depth as u32));
}

/// Longer sequences of the steps that make and end allocations, so that slots are used again
/// while older handles are about: 9 steps, every sequence of six.
#[test]
fn every_longer_sequence_of_reuse_and_stale_release() {
    let alphabet = [
        Step::Allocate(0, 0, 1),
        Step::Allocate(0, 0, 2),
        Step::Allocate(0, 1, 2),
        Step::Allocate(2, 4, 1),
        Step::Release(0),
        Step::Release(1),
        Step::Release(2),
        Step::Forge(0, 1),
        Step::Commit(0),
    ];
    let depth = if cfg!(miri) { 2 } else { 6 };
    let count = exhaust([2, 0, 1, 0], &alphabet, depth);
    assert_eq!(count, alphabet.len().pow(depth as u32));
}

/// The crate's table is the table above, and the scheduler does what it says.
#[test]
fn the_scheduler_follows_the_table() {
    let edges = [0, 1, 2, 3, u32::MAX - 1, u32::MAX];
    for (k, kind) in KINDS.into_iter().enumerate() {
        for (o, op) in OPS.into_iter().enumerate() {
            let effect = match TABLE[k][o] {
                'A' => ResourceEffect::Acquire,
                'r' => ResourceEffect::Relinquish,
                'Q' => ResourceEffect::Enqueue,
                _ => ResourceEffect::Unsupported,
            };
            assert_eq!(op.effect_on(kind), effect);
            assert_eq!(selector(k, o).effect(), effect);
            for current in edges {
                for chunks in edges {
                    let mut counters = [7; 4];
                    counters[k] = current;
                    let mut pool = pool_of(counters);
                    let result = ResourceScheduler::dispatch(&mut pool, selector(k, o), chunks);
                    let wanted = match TABLE[k][o] {
                        'A' => i64::from(current) - i64::from(chunks),
                        'r' | 'Q' => i64::from(current) + i64::from(chunks),
                        _ => i64::from(current),
                    };
                    match u32::try_from(wanted) {
                        Ok(wanted) => {
                            assert!(result.is_ok());
                            counters[k] = wanted;
                        }
                        Err(_) => {
                            let error = result.unwrap_err();
                            let exact =
                                ResourceScheduler::try_dispatch(&mut pool, selector(k, o), chunks)
                                    .unwrap_err();
                            assert_eq!(
                                matches!(exact, ResourceRefusal::CounterOverflow { .. }),
                                TABLE[k][o] != 'A'
                            );
                            assert_eq!(error, exact.into());
                        }
                    }
                    assert_eq!(pool, pool_of(counters), "{kind:?} {op:?} {chunks}");
                }
            }
        }
    }
}

#[test]
fn a_refusal_names_the_operation_and_its_effect() {
    let mut m = ResourceManager::<4>::with_key(1, pool_of([2; 4]), Key::from_seed(1));
    assert_eq!(
        m.try_allocate(selector(0, 1), 2),
        Err(ResourceRefusal::NotAnAllocation {
            kind: ResourceKind::Ram,
            op: ResourceOp::Release,
            effect: ResourceEffect::Relinquish,
        })
    );
    assert_eq!(
        m.try_allocate(selector(3, 0), 2).unwrap_err().to_string(),
        "Allocate on Network is not an allocation: its effect is Unsupported"
    );
}

/// Thirteen low bits are more than a check word has. The reason is not lost on the way.
#[test]
fn a_refusal_names_what_is_wrong_with_the_check_word() {
    use std::error::Error;
    let mut m = ResourceManager::<13>::with_key(1, pool_of([2; 4]), Key::from_seed(1));
    let exact = m.try_allocate(selector(0, 0), 2).unwrap_err();
    assert!(matches!(exact, ResourceRefusal::CheckWord(_)));
    assert!(exact.source().unwrap().to_string().contains("LOW_BITS=13"));
    assert_eq!(
        m.allocate(selector(0, 0), 2),
        Err(ResourceError::InvalidHandle)
    );
    assert_eq!(*m.pool(), pool_of([2; 4]));
}

/// `acquire` leaves the operation out, so there is no combination it can refuse as invalid.
#[test]
fn acquiring_by_kind_works_for_every_kind() {
    let start = pool_of([2; 4]);
    let mut m = ResourceManager::<4>::with_key(1, start.clone(), Key::from_seed(1));
    for (kind, during) in [
        (ResourceKind::Ram, [0, 2, 2, 2]),
        (ResourceKind::Storage, [2, 0, 2, 2]),
        (ResourceKind::FilePatch, [2, 2, 4, 2]),
        (ResourceKind::Network, [2, 2, 2, 4]),
    ] {
        let handle = m.acquire(kind, ChunkClass::M2, 2).unwrap();
        assert_eq!(*m.pool(), pool_of(during));
        m.release(handle).unwrap();
        assert_eq!(*m.pool(), start);
    }
}

/// The limits named in the crate documentation, so that nobody takes them for guarantees.
mod what_stays_with_the_caller {
    use super::*;

    #[test]
    fn the_scheduler_believes_a_release_that_nothing_preceded() {
        let mut pool = pool_of([2, 0, 0, 0]);
        ResourceScheduler::dispatch(&mut pool, selector(0, 1), 2).unwrap();
        assert_eq!(pool.ram_chunks, 4);
    }

    #[test]
    fn managers_with_one_id_and_one_key_accept_each_others_handles() {
        let new = || ResourceManager::<4>::with_key(1, pool_of([2, 0, 0, 0]), Key::from_seed(1));
        let (mut a, mut b) = (new(), new());
        let from_a = a.allocate(selector(0, 0), 1).unwrap();
        b.allocate(selector(0, 0), 1).unwrap();
        assert!(b.release(from_a).is_ok());
        // Even so, b has got back only what b gave out.
        assert_eq!(b.pool().ram_chunks, 2);
    }

    #[test]
    fn a_chunk_costs_one_whatever_its_class() {
        let mut m = ResourceManager::<4>::with_key(1, pool_of([2, 0, 0, 0]), Key::from_seed(1));
        m.acquire(ResourceKind::Ram, ChunkClass::K4, 1).unwrap();
        assert_eq!(m.pool().ram_chunks, 1);
        m.acquire(ResourceKind::Ram, ChunkClass::M2, 1).unwrap();
        assert_eq!(m.pool().ram_chunks, 0);
    }
}

fn any_step() -> impl Strategy<Value = Step> {
    let chunks = prop_oneof![8 => 0u32..6, 1 => Just(u32::MAX), 1 => any::<u32>()];
    prop_oneof![
        5 => (0usize..4, 0usize..5, chunks).prop_map(|(k, o, c)| Step::Allocate(k, o, c)),
        4 => (0usize..24).prop_map(Step::Release),
        1 => (0usize..24, 0usize..24).prop_map(|(n, m)| Step::Forge(n, m)),
        1 => (0usize..24).prop_map(Step::Commit),
    ]
}

fn any_count() -> impl Strategy<Value = u32> {
    prop_oneof![6 => 0u32..12, 1 => Just(u32::MAX), 1 => any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: if cfg!(miri) { 2 } else { 2000 },
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn long_mixed_sequences_agree_with_the_model(
        start in [any_count(), any_count(), any_count(), any_count()],
        steps in proptest::collection::vec(any_step(), 0..80),
    ) {
        compare(start, &steps);
    }
}
