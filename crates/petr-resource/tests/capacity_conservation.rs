//! Capacity is conserved: whatever `ResourceManager` hands out comes back once, and nothing
//! else changes a counter.
//!
//! This file uses only names that petr-resource 0.2.0 has, so the same source shows the
//! defects there and their absence here.

use petr_core::{Key, PortHint};
use petr_resource::{
    ChunkClass, ResourceError, ResourceKind, ResourceManager, ResourceOp, ResourcePool,
    ResourceScheduler, ResourceSelector,
};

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

fn selector(kind: ResourceKind, op: ResourceOp) -> ResourceSelector {
    ResourceSelector {
        kind,
        class: ChunkClass::K4,
        op,
        hint: PortHint::Load,
    }
}

fn pool(ram: u32, storage: u32, file_patch: u32, network: u32) -> ResourcePool {
    ResourcePool {
        ram_chunks: ram,
        storage_chunks: storage,
        file_patch_chunks: file_patch,
        network_chunks: network,
    }
}

fn manager(pool: ResourcePool) -> ResourceManager {
    ResourceManager::with_key(1, pool, Key::from_seed(0x5EED))
}

fn counter(pool: &ResourcePool, kind: ResourceKind) -> u32 {
    match kind {
        ResourceKind::Ram => pool.ram_chunks,
        ResourceKind::Storage => pool.storage_chunks,
        ResourceKind::FilePatch => pool.file_patch_chunks,
        ResourceKind::Network => pool.network_chunks,
    }
}

/// Start with two of everything and ask for two: the counter before, after `allocate`, and
/// after releasing the handle, if there was one.
fn sequence(kind: ResourceKind, op: ResourceOp) -> [u32; 3] {
    let mut m = manager(pool(2, 2, 2, 2));
    let before = counter(m.pool(), kind);
    let handle = m.allocate(selector(kind, op), 2);
    let during = counter(m.pool(), kind);
    if let Ok(handle) = handle {
        m.release(handle).unwrap();
    }
    [before, during, counter(m.pool(), kind)]
}

#[test]
fn ram_allocate_is_two_none_two() {
    assert_eq!(sequence(ResourceKind::Ram, ResourceOp::Allocate), [2, 0, 2]);
}

#[test]
fn ram_grow_is_two_none_two() {
    assert_eq!(sequence(ResourceKind::Ram, ResourceOp::Grow), [2, 0, 2]);
}

#[test]
fn ram_release_does_not_allocate() {
    assert_eq!(sequence(ResourceKind::Ram, ResourceOp::Release), [2, 2, 2]);
}

#[test]
fn ram_shrink_does_not_allocate() {
    assert_eq!(sequence(ResourceKind::Ram, ResourceOp::Shrink), [2, 2, 2]);
}

#[test]
fn ram_commit_does_not_allocate() {
    assert_eq!(sequence(ResourceKind::Ram, ResourceOp::Commit), [2, 2, 2]);
}

#[test]
fn storage_allocate_is_two_none_two() {
    assert_eq!(
        sequence(ResourceKind::Storage, ResourceOp::Allocate),
        [2, 0, 2]
    );
}

#[test]
fn storage_grow_is_two_none_two() {
    assert_eq!(sequence(ResourceKind::Storage, ResourceOp::Grow), [2, 0, 2]);
}

#[test]
fn storage_release_does_not_allocate() {
    assert_eq!(
        sequence(ResourceKind::Storage, ResourceOp::Release),
        [2, 2, 2]
    );
}

#[test]
fn storage_shrink_does_not_allocate() {
    assert_eq!(
        sequence(ResourceKind::Storage, ResourceOp::Shrink),
        [2, 2, 2]
    );
}

#[test]
fn storage_commit_does_not_allocate() {
    assert_eq!(
        sequence(ResourceKind::Storage, ResourceOp::Commit),
        [2, 2, 2]
    );
}

/// The pending counters of file patches and network requests go up while the work is queued.
#[test]
fn pending_work_is_counted_while_its_handle_lives() {
    for kind in [ResourceKind::FilePatch, ResourceKind::Network] {
        assert_eq!(sequence(kind, ResourceOp::Commit), [2, 4, 2], "{kind:?}");
    }
}

/// Every other operation on them queues nothing, so there must be nothing to take back:
/// otherwise the release removes work that somebody else queued.
#[test]
fn an_operation_that_queues_nothing_cannot_take_pending_work_away() {
    for kind in [ResourceKind::FilePatch, ResourceKind::Network] {
        for op in OPS {
            if op != ResourceOp::Commit {
                assert_eq!(sequence(kind, op), [2, 2, 2], "{kind:?} {op:?}");
            }
        }
    }
}

/// All 20 combinations: either a handle whose release undoes the allocation exactly, or an
/// error and an untouched pool.
#[test]
fn every_combination_conserves_or_refuses() {
    let mut broken = Vec::new();
    for kind in KINDS {
        for op in OPS {
            let start = pool(2, 2, 2, 2);
            let mut m = manager(start.clone());
            match m.allocate(selector(kind, op), 2) {
                Ok(handle) => {
                    m.release(handle).unwrap();
                }
                Err(_) if *m.pool() != start => broken.push((kind, op, "refused, but changed")),
                Err(_) => {}
            }
            if *m.pool() != start {
                broken.push((kind, op, "not conserved"));
            }
        }
    }
    assert!(broken.is_empty(), "{broken:?}");
}

/// The check word cannot be made for more than 12 low bits. That was found after the chunks
/// had been taken, and no handle existed to give them back.
#[test]
fn a_failure_to_make_the_handle_takes_nothing() {
    let start = pool(2, 0, 0, 0);
    let mut m = ResourceManager::<13>::with_key(1, start.clone(), Key::from_seed(1));
    assert!(
        m.allocate(selector(ResourceKind::Ram, ResourceOp::Allocate), 2)
            .is_err()
    );
    assert_eq!(*m.pool(), start);
}

/// With no tag bits, a key equal to the masked word of the first allocation makes a check word
/// of zero, which cannot be stored. An unlucky key must not cost capacity.
#[test]
fn an_unlucky_key_takes_nothing_it_does_not_hand_out() {
    // Pool 0, slot 0, generation 1, one chunk of K4 RAM by `Allocate`.
    let word = (1usize << 24)
        ^ (1usize << 8)
        ^ selector(ResourceKind::Ram, ResourceOp::Allocate)
            .selector_word()
            .raw() as usize
        ^ (1usize << 16);
    let key = Key::<0>::from_seed(undo_seed_mixing(word) as u64);
    assert_eq!(key.mask(), word);
    let mut m = ResourceManager::<0>::with_key(0, pool(2, 0, 0, 0), key);
    let got = m.allocate(selector(ResourceKind::Ram, ResourceOp::Allocate), 1);
    assert_eq!(m.pool().ram_chunks, if got.is_ok() { 1 } else { 2 });
    if let Ok(handle) = got {
        m.release(handle).unwrap();
    }
    assert_eq!(m.pool().ram_chunks, 2);
}

/// The inverse of the three xor-shifts in `Key::from_seed`, which work on a `usize`.
fn undo_seed_mixing(mut x: usize) -> usize {
    let undo = |y: usize, shift: &dyn Fn(usize) -> usize| {
        let mut x = y;
        for _ in 0..64 {
            x = y ^ shift(x);
        }
        x
    };
    x = undo(x, &|v| v << 17);
    x = undo(x, &|v| v >> 7);
    undo(x, &|v| v << 13)
}

#[test]
fn queueing_past_the_counter_is_an_error_and_not_a_loss() {
    let start = pool(0, 0, u32::MAX - 1, 0);
    let mut m = manager(start.clone());
    if let Ok(handle) = m.allocate(selector(ResourceKind::FilePatch, ResourceOp::Commit), 5) {
        m.release(handle).unwrap();
    }
    assert_eq!(*m.pool(), start);
}

#[test]
fn a_scheduler_release_past_the_counter_is_an_error_and_not_a_loss() {
    for (kind, op) in [
        (ResourceKind::Ram, ResourceOp::Release),
        (ResourceKind::Ram, ResourceOp::Shrink),
        (ResourceKind::Storage, ResourceOp::Release),
        (ResourceKind::Storage, ResourceOp::Shrink),
        (ResourceKind::FilePatch, ResourceOp::Commit),
        (ResourceKind::Network, ResourceOp::Commit),
    ] {
        let start = pool(u32::MAX - 1, u32::MAX - 1, u32::MAX - 1, u32::MAX - 1);
        let mut p = start.clone();
        let result = ResourceScheduler::dispatch(&mut p, selector(kind, op), 2);
        assert!(result.is_err(), "{kind:?} {op:?}: {result:?}");
        assert_eq!(p, start, "{kind:?} {op:?}");
        ResourceScheduler::dispatch(&mut p, selector(kind, op), 1).unwrap();
        assert_eq!(counter(&p, kind), u32::MAX);
    }
}

#[test]
fn a_refused_request_changes_nothing_and_says_what_there_was() {
    let start = pool(2, 3, 1, 1);
    let mut m = manager(start.clone());
    for (kind, chunks, available) in [
        (ResourceKind::Ram, 3, 2),
        (ResourceKind::Ram, u32::MAX, 2),
        (ResourceKind::Storage, 4, 3),
        (ResourceKind::Storage, u32::MAX, 3),
    ] {
        for op in [ResourceOp::Allocate, ResourceOp::Grow] {
            assert_eq!(
                m.allocate(selector(kind, op), chunks),
                Err(ResourceError::NotEnough {
                    kind,
                    requested: chunks,
                    available
                })
            );
            assert_eq!(*m.pool(), start);
        }
    }
}

#[test]
fn the_largest_pool_goes_out_whole_and_comes_back_whole() {
    let start = pool(u32::MAX, u32::MAX, 0, 0);
    let mut m = manager(start.clone());
    for kind in [ResourceKind::Ram, ResourceKind::Storage] {
        let all = m
            .allocate(selector(kind, ResourceOp::Allocate), u32::MAX)
            .unwrap();
        assert_eq!(counter(m.pool(), kind), 0);
        assert!(m.allocate(selector(kind, ResourceOp::Allocate), 1).is_err());
        m.release(all).unwrap();
    }
    assert_eq!(*m.pool(), start);
}

/// A request for nothing is granted, even from an empty pool. Its handle is an ordinary one.
#[test]
fn zero_chunks_are_a_grant_of_nothing() {
    let start = pool(0, 0, 0, 0);
    let mut m = manager(start.clone());
    for (kind, op) in [
        (ResourceKind::Ram, ResourceOp::Allocate),
        (ResourceKind::Storage, ResourceOp::Allocate),
        (ResourceKind::FilePatch, ResourceOp::Commit),
        (ResourceKind::Network, ResourceOp::Commit),
    ] {
        let handle = m.allocate(selector(kind, op), 0).unwrap();
        assert_eq!(handle.chunks(), 0);
        assert_eq!(*m.pool(), start);
        m.release(handle).unwrap();
        assert_eq!(*m.pool(), start);
        assert!(m.release(handle).is_err());
    }
}

#[test]
fn a_handle_is_released_once() {
    let start = pool(4, 0, 0, 0);
    let mut m = manager(start.clone());
    let handle = m
        .allocate(selector(ResourceKind::Ram, ResourceOp::Allocate), 2)
        .unwrap();
    m.release(handle).unwrap();
    for _ in 0..3 {
        assert_eq!(m.release(handle), Err(ResourceError::InvalidHandle));
        assert_eq!(m.commit(handle), Err(ResourceError::InvalidHandle));
        assert_eq!(*m.pool(), start);
    }
}

#[test]
fn a_stale_handle_cannot_release_who_came_after() {
    let mut m = manager(pool(2, 0, 0, 0));
    let ram = selector(ResourceKind::Ram, ResourceOp::Allocate);
    let old = m.allocate(ram, 2).unwrap();
    m.release(old).unwrap();
    let new = m.allocate(ram, 2).unwrap();
    assert_eq!(old.index(), new.index());
    assert!(matches!(
        m.release(old),
        Err(ResourceError::StaleHandle { .. })
    ));
    assert_eq!(m.pool().ram_chunks, 0);
    // Claiming the new generation does not help.
    assert!(m.release(old.with_generation(new.generation())).is_err());
    assert_eq!(m.pool().ram_chunks, 0);
    m.release(new).unwrap();
    assert_eq!(m.pool().ram_chunks, 2);
}

/// With 12 tag bits the check word does not see the low four bits of a generation.
#[test]
fn a_claimed_generation_is_refused_at_every_tag_width() {
    fn check<const LOW_BITS: usize>() {
        let mut m = ResourceManager::<LOW_BITS>::with_key(1, pool(2, 0, 0, 0), Key::from_seed(3));
        let ram = selector(ResourceKind::Ram, ResourceOp::Allocate);
        // Generations 2 and 3 differ only in the lowest bit.
        let first = m.allocate(ram, 2).unwrap();
        m.release(first).unwrap();
        let old = m.allocate(ram, 2).unwrap();
        m.release(old).unwrap();
        let new = m.allocate(ram, 2).unwrap();
        let claimed = old.with_generation(new.generation());
        assert!(m.release(claimed).is_err(), "LOW_BITS = {LOW_BITS}");
        assert_eq!(m.pool().ram_chunks, 0);
        m.release(new).unwrap();
    }
    check::<0>();
    check::<4>();
    check::<8>();
    check::<9>();
    check::<12>();
}

#[test]
fn a_handle_of_another_pool_is_refused_by_both() {
    let ram = selector(ResourceKind::Ram, ResourceOp::Allocate);
    let start = pool(2, 0, 0, 0);

    // A different pool id.
    let mut a = ResourceManager::<4>::with_key(1, start.clone(), Key::from_seed(9));
    let mut b = ResourceManager::<4>::with_key(2, start.clone(), Key::from_seed(9));
    let from_a = a.allocate(ram, 1).unwrap();
    let from_b = b.allocate(ram, 1).unwrap();
    assert_eq!(
        b.release(from_a),
        Err(ResourceError::WrongPool {
            expected: 2,
            found: 1
        })
    );
    assert!(a.release(from_b).is_err());
    assert_eq!((a.pool().ram_chunks, b.pool().ram_chunks), (1, 1));

    // The same pool id, a different key.
    let mut c = ResourceManager::<4>::with_key(1, start, Key::from_seed(10));
    let from_c = c.allocate(ram, 1).unwrap();
    assert_eq!(c.release(from_a), Err(ResourceError::InvalidHandle));
    assert_eq!(a.release(from_c), Err(ResourceError::InvalidHandle));
    assert_eq!((a.pool().ram_chunks, c.pool().ram_chunks), (1, 1));
}

/// `commit` marks a grant. It moves no chunks, may be repeated, and leaves the release alone.
#[test]
fn committing_a_handle_moves_no_chunks() {
    for (kind, op) in [
        (ResourceKind::Ram, ResourceOp::Allocate),
        (ResourceKind::Storage, ResourceOp::Grow),
        (ResourceKind::FilePatch, ResourceOp::Commit),
        (ResourceKind::Network, ResourceOp::Commit),
    ] {
        let start = pool(5, 5, 5, 5);
        let mut m = manager(start.clone());
        let handle = m.allocate(selector(kind, op), 2).unwrap();
        let held = m.pool().clone();
        m.commit(handle).unwrap();
        m.commit(handle).unwrap();
        assert_eq!(*m.pool(), held);
        m.release(handle).unwrap();
        assert_eq!(*m.pool(), start);
    }
}
