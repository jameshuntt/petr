//! The same mistake with both ways in: chunks are released twice. `ResourceManager` keeps the
//! account and refuses. `ResourceScheduler` works on a pool that is yours, and so is the account.
//!
//! `cargo run -p petr-resource --example managed_or_not`

use petr_core::PortHint;
use petr_resource::{
    ChunkClass, ResourceKind, ResourceManager, ResourceOp, ResourcePool, ResourceScheduler,
    ResourceSelector,
};

fn ram(op: ResourceOp) -> ResourceSelector {
    ResourceSelector {
        kind: ResourceKind::Ram,
        class: ChunkClass::K4,
        op,
        hint: PortHint::Dispatch,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The manager owns the pool. Only a handle gives chunks back, and only once.
    let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(2, 0));
    let handle = manager.allocate(ram(ResourceOp::Allocate), 2)?;
    manager.release(handle)?;
    assert!(manager.release(handle).is_err());
    println!("manager: 2 at first, {} now", manager.pool().ram_chunks);
    assert_eq!(manager.pool().ram_chunks, 2);

    // The scheduler does what it is told. It cannot know that nothing was out any more.
    let mut pool = ResourcePool::new(2, 0);
    ResourceScheduler::dispatch(&mut pool, ram(ResourceOp::Allocate), 2)?;
    ResourceScheduler::dispatch(&mut pool, ram(ResourceOp::Release), 2)?;
    ResourceScheduler::dispatch(&mut pool, ram(ResourceOp::Release), 2)?;
    println!("scheduler: 2 at first, {} now", pool.ram_chunks);
    assert_eq!(pool.ram_chunks, 4);

    // Use it where the pairing is known already: a simulation, a replay of a log, or a ledger of
    // your own. What it does keep to is the pool: it never takes more than there is.
    let refusal = ResourceScheduler::dispatch(&mut pool, ram(ResourceOp::Allocate), 5);
    println!("scheduler: {}", refusal.unwrap_err());
    assert_eq!(pool.ram_chunks, 4);
    Ok(())
}
