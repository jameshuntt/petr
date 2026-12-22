//! What a plan's resource needs may do to the pool they are admitted from.

use petr_affinity::{CpuId, CpuSet, Placement};
use petr_core::{Key, PortHint};
use petr_execution::{ExecutionError, ExecutionPlan, HandlerSpec, Obligation, ResourceNeed};
use petr_resource::{
    ChunkClass, ResourceError, ResourceKind, ResourceManager, ResourceOp, ResourcePool,
    ResourceSelector,
};
use petr_temporal::{Tick, Window};

fn need(op: ResourceOp, chunks: u32) -> Option<ResourceNeed> {
    Some(ResourceNeed {
        selector: ResourceSelector {
            kind: ResourceKind::Ram,
            class: ChunkClass::K4,
            op,
            hint: PortHint::Load,
        },
        chunks,
    })
}

/// One required handler that takes a chunk, and a second one as given.
fn plan(second: Obligation, resource: Option<ResourceNeed>) -> ExecutionPlan {
    let cpus = CpuSet::new(vec![CpuId(0), CpuId(1)]).unwrap();
    let mut plan = ExecutionPlan::new(cpus);
    for (id, obligation, resource) in [
        (1, Obligation::Required, need(ResourceOp::Allocate, 1)),
        (2, second, resource),
    ] {
        plan.insert(HandlerSpec {
            id,
            name: "handler",
            window: Window::new(1, 1, 0).unwrap(),
            placement: Placement::Any,
            obligation,
            resource,
        })
        .unwrap();
    }
    plan
}

fn manager() -> ResourceManager<4> {
    ResourceManager::with_key(1, ResourcePool::new(2, 0), Key::from_seed(1))
}

/// A plan that asks for a release cannot run, whoever asks: it is written wrongly, and the
/// opportunistic handler would otherwise be left out without a word every time.
#[test]
fn a_need_that_is_no_allocation_fails_the_admission_and_makes_no_capacity() {
    for obligation in [Obligation::Required, Obligation::Opportunistic] {
        for op in [ResourceOp::Release, ResourceOp::Shrink, ResourceOp::Commit] {
            let mut resources = manager();
            let result = plan(obligation, need(op, 2)).admit(&mut resources, Tick(0));
            assert!(
                matches!(result, Err(ExecutionError::Resource(_))),
                "{obligation:?} {op:?} was admitted"
            );
            drop(result);
            assert_eq!(resources.pool().ram_chunks, 2, "{obligation:?} {op:?}");
        }
    }
}

#[test]
fn opportunistic_work_is_left_out_when_there_is_not_enough() {
    let mut resources = manager();
    let plan = plan(Obligation::Opportunistic, need(ResourceOp::Allocate, 2));
    let admitted = plan.admit(&mut resources, Tick(0)).unwrap();
    assert!(admitted.handler(1).is_some());
    assert!(admitted.handler(2).is_none());
    drop(admitted);
    assert_eq!(resources.pool().ram_chunks, 2);
}

#[test]
fn required_work_without_enough_fails_and_gives_back_what_was_taken() {
    let mut resources = manager();
    let result = plan(Obligation::Required, need(ResourceOp::Allocate, 2))
        .admit(&mut resources, Tick(0))
        .map(drop);
    assert!(matches!(
        result,
        Err(ExecutionError::Resource(ResourceError::NotEnough {
            available: 1,
            ..
        }))
    ));
    assert_eq!(resources.pool().ram_chunks, 2);
}
