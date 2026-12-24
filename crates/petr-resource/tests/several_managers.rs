//! Several managers at once. Each has its own pool and its own list of grants in the model; a
//! handle of one that is given to another must change nothing in either.

use std::collections::HashSet;
use std::sync::Mutex;

use petr_core::Key;
use petr_resource::{
    ChunkClass, ResourceError, ResourceHandle, ResourceKind, ResourceManager, ResourcePool,
};
use proptest::prelude::*;

const KINDS: [ResourceKind; 4] = [
    ResourceKind::Ram,
    ResourceKind::Storage,
    ResourceKind::FilePatch,
    ResourceKind::Network,
];

#[derive(Debug, Clone, Copy)]
enum Step {
    /// Manager, kind, chunks.
    Acquire(usize, usize, u32),
    /// Manager to give it to, and which of all handles.
    Release(usize, usize),
    Commit(usize, usize),
}

struct Grant<const BITS: usize> {
    handle: ResourceHandle<BITS>,
    owner: usize,
    kind: usize,
    live: bool,
}

/// Two managers differ in the id, two in the key only. All begin with the same counters, so
/// that indexes, generations and selectors agree as often as possible.
fn compare<const BITS: usize>(start: [u32; 4], steps: &[Step]) {
    let ids = [1u16, 2, 2];
    let pool = ResourcePool {
        ram_chunks: start[0],
        storage_chunks: start[1],
        file_patch_chunks: start[2],
        network_chunks: start[3],
    };
    let mut managers: Vec<_> = ids
        .iter()
        .zip([10u64, 10, 11])
        .map(|(id, seed)| {
            ResourceManager::<BITS>::with_key(*id, pool.clone(), Key::from_seed(seed))
        })
        .collect();
    let mut grants: Vec<Grant<BITS>> = Vec::new();

    for step in steps {
        match *step {
            Step::Acquire(to, kind, chunks) => {
                let held: u64 = grants
                    .iter()
                    .filter(|grant| grant.live && grant.owner == to && grant.kind == kind)
                    .map(|grant| u64::from(grant.handle.chunks()))
                    .sum();
                let start = u64::from(start[kind]);
                let room = if kind < 2 {
                    start - held
                } else {
                    u64::from(u32::MAX) - start - held
                };
                match managers[to].acquire(KINDS[kind], ChunkClass::K4, chunks) {
                    Ok(handle) => {
                        assert!(u64::from(chunks) <= room);
                        grants.push(Grant {
                            handle,
                            owner: to,
                            kind,
                            live: true,
                        });
                    }
                    Err(error) => {
                        assert!(u64::from(chunks) > room);
                        assert_eq!(
                            error,
                            ResourceError::NotEnough {
                                kind: KINDS[kind],
                                requested: chunks,
                                available: room as u32
                            }
                        );
                    }
                }
            }
            Step::Release(to, pick) | Step::Commit(to, pick) if !grants.is_empty() => {
                let pick = pick % grants.len();
                let handle = grants[pick].handle;
                let owner = grants[pick].owner;
                let good = grants[pick].live && owner == to;
                let release = matches!(step, Step::Release(..));
                let result = if release {
                    managers[to].release(handle)
                } else {
                    managers[to].commit(handle)
                };
                assert_eq!(result.is_ok(), good, "{result:?} for {step:?}");
                if ids[owner] != ids[to] {
                    assert_eq!(
                        result,
                        Err(ResourceError::WrongPool {
                            expected: ids[to],
                            found: ids[owner]
                        })
                    );
                }
                if good && release {
                    grants[pick].live = false;
                }
            }
            _ => {}
        }
        for (at, manager) in managers.iter().enumerate() {
            let mut expected = start.map(u64::from);
            for grant in grants
                .iter()
                .filter(|grant| grant.live && grant.owner == at)
            {
                let chunks = u64::from(grant.handle.chunks());
                if grant.kind < 2 {
                    expected[grant.kind] -= chunks;
                } else {
                    expected[grant.kind] += chunks;
                }
            }
            let pool = manager.pool();
            let counters = [
                pool.ram_chunks,
                pool.storage_chunks,
                pool.file_patch_chunks,
                pool.network_chunks,
            ];
            assert_eq!(counters.map(u64::from), expected, "manager {at}");
        }
    }
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let chunks = prop_oneof![0..4u32, u32::MAX - 3..=u32::MAX];
    let step = prop_oneof![
        3 => (0..3usize, 0..4usize, chunks).prop_map(|(m, k, n)| Step::Acquire(m, k, n)),
        4 => (0..3usize, any::<usize>()).prop_map(|(m, pick)| Step::Release(m, pick)),
        1 => (0..3usize, any::<usize>()).prop_map(|(m, pick)| Step::Commit(m, pick)),
    ];
    prop::collection::vec(step, 0..60)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: if cfg!(miri) { 4 } else { 1000 },
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0xC0),
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_handle_counts_only_where_it_was_issued(
        start in prop_oneof![
            Just([3, 3, 0, 0]),
            Just([u32::MAX; 4]),
            Just([0, u32::MAX, u32::MAX - 2, 1]),
        ],
        steps in steps(),
    ) {
        compare::<0>(start, &steps);
        compare::<4>(start, &steps);
        compare::<12>(start, &steps);
    }
}

/// Three managers, one kind, one chunk each time: every sequence of five steps.
#[test]
fn every_short_sequence_over_three_managers() {
    let mut alphabet: Vec<Step> = (0..3).map(|to| Step::Acquire(to, 0, 1)).collect();
    for to in 0..3 {
        // The first two handles; a number past the last one counts from the first again.
        alphabet.extend([Step::Release(to, 0), Step::Release(to, 1)]);
    }
    let length = if cfg!(miri) { 2 } else { 5 };
    let mut sequences = 0u32;
    for number in 0..alphabet.len().pow(length) {
        let mut rest = number;
        let steps: Vec<Step> = (0..length)
            .map(|_| {
                let step = alphabet[rest % alphabet.len()];
                rest /= alphabet.len();
                step
            })
            .collect();
        compare::<4>([2, 0, 0, 0], &steps);
        sequences += 1;
    }
    assert_eq!(sequences, 9u32.pow(length));
}

const fn is_send_and_sync<T: Send + Sync>() {}
const _: () = {
    is_send_and_sync::<ResourceManager>();
    is_send_and_sync::<ResourceHandle>();
    is_send_and_sync::<ResourceError>();
};

/// The lock is the caller's. With it, no two threads ever hold more than there is, and every
/// chunk is back at the end.
#[test]
fn threads_that_share_a_manager_behind_a_lock_share_its_chunks() {
    let manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(5, 0));
    let manager = Mutex::new(manager);
    let rounds = if cfg!(miri) { 5 } else { 2000 };
    std::thread::scope(|scope| {
        for thread in 0..4u32 {
            let manager = &manager;
            scope.spawn(move || {
                for round in 0..rounds {
                    let chunks = (thread + round) % 4;
                    let taken =
                        manager
                            .lock()
                            .unwrap()
                            .acquire(ResourceKind::Ram, ChunkClass::K4, chunks);
                    match taken {
                        Ok(handle) => {
                            std::thread::yield_now();
                            manager.lock().unwrap().release(handle).unwrap();
                            assert!(manager.lock().unwrap().release(handle).is_err());
                        }
                        Err(error) => assert!(matches!(
                            error,
                            ResourceError::NotEnough { available, .. } if available < chunks
                        )),
                    }
                }
            });
        }
    });
    assert_eq!(manager.into_inner().unwrap().pool().ram_chunks, 5);
}

#[test]
fn live_handles_can_be_kept_in_a_set() {
    let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(9, 9));
    let mut live = HashSet::new();
    for kind in KINDS {
        for _ in 0..3 {
            let handle = manager.acquire(kind, ChunkClass::M2, 1).unwrap();
            assert!(live.insert(handle));
        }
    }
    assert_eq!(live.len(), 12);
    for handle in live.drain() {
        manager.release(handle).unwrap();
    }
    assert_eq!(*manager.pool(), ResourcePool::new(9, 9));
}

#[test]
fn a_second_release_says_what_may_be_wrong() {
    let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(1, 0));
    let first = manager
        .acquire(ResourceKind::Ram, ChunkClass::K4, 1)
        .unwrap();
    manager.release(first).unwrap();
    let error = manager.release(first).unwrap_err();
    assert_eq!(error, ResourceError::InvalidHandle);
    assert!(error.to_string().contains("it was released"), "{error}");

    // Once the slot is used again, the error knows more.
    let second = manager
        .acquire(ResourceKind::Ram, ChunkClass::K4, 1)
        .unwrap();
    assert_eq!(
        manager.release(first),
        Err(ResourceError::StaleHandle {
            index: 0,
            handle_generation: 1,
            live_generation: 2
        })
    );
    manager.release(second).unwrap();
}

#[test]
fn slots_are_numbered_from_zero_and_the_last_free_one_is_used_first() {
    let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(9, 0));
    let take = |manager: &mut ResourceManager| {
        let handle = manager.acquire(ResourceKind::Ram, ChunkClass::K4, 1);
        handle.unwrap()
    };
    let handles: Vec<_> = (0..4).map(|_| take(&mut manager)).collect();
    assert_eq!(
        handles
            .iter()
            .map(|handle| handle.index())
            .collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    manager.release(handles[1]).unwrap();
    manager.release(handles[2]).unwrap();
    let again = [take(&mut manager), take(&mut manager), take(&mut manager)];
    assert_eq!(again.map(|handle| handle.index()), [2, 1, 4]);
}
