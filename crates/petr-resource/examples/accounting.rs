//! Allocate, look at what is left, release. Then everything that is refused, with its message.
//!
//! `cargo run -p petr-resource --example accounting`

use petr_core::PortHint;
use petr_resource::{
    ChunkClass, ResourceKind, ResourceManager, ResourceOp, ResourcePool, ResourceSelector,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Four chunks of RAM and none of storage. The type is written out because of its default
    // parameter, the number of low tag bits.
    let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(4, 0));

    let first = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 3)?;
    println!("3 taken, {} left", manager.pool().ram_chunks);
    assert_eq!(manager.pool().ram_chunks, 1);

    // More than there is: nothing is taken, and less can still be had.
    let refusal = manager
        .acquire(ResourceKind::Ram, ChunkClass::K64, 2)
        .unwrap_err();
    println!("asked for 2: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 1);

    // An operation that takes nothing has no handle.
    let release = ResourceSelector {
        kind: ResourceKind::Ram,
        class: ChunkClass::K64,
        op: ResourceOp::Release,
        hint: PortHint::Dispatch,
    };
    let refusal = manager.try_allocate(release, 2).unwrap_err();
    println!("allocate with Release: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 1);

    // A handle gives back what it stands for, once.
    manager.release(first)?;
    println!("released, {} left", manager.pool().ram_chunks);
    let refusal = manager.release(first).unwrap_err();
    println!("released again: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 4);

    // The slot is used again. The old handle does not reach who has it now.
    let second = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 4)?;
    assert_eq!(second.index(), first.index());
    let refusal = manager.release(first).unwrap_err();
    println!("the old handle: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 0);

    // Another manager does not take it either.
    let mut other: ResourceManager = ResourceManager::new_randomized(2, ResourcePool::new(4, 0));
    println!("elsewhere: {}", other.release(second).unwrap_err());

    manager.release(second)?;
    assert_eq!(*manager.pool(), ResourcePool::new(4, 0));
    Ok(())
}
