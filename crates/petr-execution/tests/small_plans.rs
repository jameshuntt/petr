//! Every plan of three handlers over two CPUs and a pool of up to three chunks. What has to hold is
//! said by counting, not by going through the handlers in the order that the crate does.

use std::collections::BTreeSet;

use petr_affinity::{AffinityError, CpuId, CpuSet, Placement};
use petr_core::{Key, PortHint};
use petr_execution::{ExecutionError, ExecutionPlan, HandlerSpec, Obligation, ResourceNeed};
use petr_resource::{
    ChunkClass, ResourceError, ResourceKind, ResourceManager, ResourceOp, ResourcePool,
    ResourceSelector,
};
use petr_temporal::{Tick, Window};

const PLACEMENTS: [Placement; 5] = [
    Placement::Any,
    Placement::Prefer(CpuId(0)),
    Placement::Prefer(CpuId(1)),
    Placement::Require(CpuId(0)),
    Placement::Require(CpuId(1)),
];
const OBLIGATIONS: [Obligation; 2] = [Obligation::Required, Obligation::Opportunistic];

fn handler(id: u32, choice: usize) -> HandlerSpec {
    let chunks = (choice / 10) as u32;
    let selector = ResourceSelector {
        kind: ResourceKind::Ram,
        class: ChunkClass::K4,
        op: ResourceOp::Allocate,
        hint: PortHint::Load,
    };
    HandlerSpec {
        id,
        name: "h",
        window: Window::new(1, 1, 0).unwrap(),
        placement: PLACEMENTS[choice % 5],
        obligation: OBLIGATIONS[choice / 5 % 2],
        resource: (chunks > 0).then_some(ResourceNeed { selector, chunks }),
    }
}

fn need(spec: &HandlerSpec) -> u32 {
    spec.resource.map_or(0, |need| need.chunks)
}

/// Whether nothing is free for `placement`.
fn no_room(placement: Placement, taken: &BTreeSet<CpuId>) -> bool {
    match placement {
        Placement::Require(cpu) => taken.contains(&cpu),
        Placement::Prefer(_) | Placement::Any => taken.len() == 2,
    }
}

fn check(specs: &[HandlerSpec], pool: u32) {
    let mut plan = ExecutionPlan::new(CpuSet::from_count(2).unwrap());
    // The order in which they come does not matter.
    for spec in specs.iter().rev() {
        plan.insert(*spec).unwrap();
    }
    let required: Vec<_> = specs
        .iter()
        .filter(|spec| spec.obligation == Obligation::Required)
        .collect();
    let fixed: Vec<_> = required
        .iter()
        .filter_map(|spec| match spec.placement {
            Placement::Require(cpu) => Some(cpu),
            _ => None,
        })
        .collect();
    let collide = fixed.iter().collect::<BTreeSet<_>>().len() < fixed.len();
    let chunks: u32 = required.iter().map(|spec| need(spec)).sum();

    let mut resources: ResourceManager =
        ResourceManager::with_key(1, ResourcePool::new(pool, 0), Key::from_seed(1));
    let assignments = plan.assignments(Tick(0));
    let admitted = plan.admit(&mut resources, Tick(0));
    if collide || required.len() > 2 {
        for error in [assignments.err().unwrap(), admitted.err().unwrap()] {
            assert_eq!(
                matches!(error, ExecutionError::Affinity(AffinityError::CpuBusy(_))),
                collide
            );
            assert_eq!(matches!(error, ExecutionError::NoCpu { .. }), !collide);
        }
    } else if chunks > pool {
        assert!(assignments.is_ok());
        assert!(matches!(
            admitted.err().unwrap(),
            ExecutionError::Resource(ResourceError::NotEnough { .. })
        ));
    } else {
        let (assignments, admitted) = (assignments.unwrap(), admitted.unwrap());
        let taken: BTreeSet<_> = assignments.iter().map(|a| a.cpu).collect();
        assert_eq!(taken.len(), assignments.len(), "one CPU for each");
        let running = admitted.handlers();
        let left = pool
            - specs
                .iter()
                .filter(|spec| admitted.handler(spec.id).is_some())
                .map(need)
                .sum::<u32>();
        for spec in specs {
            let assigned = assignments.iter().find(|a| a.handler_id == spec.id);
            let runs = running.iter().find(|handler| handler.id == spec.id);
            if let (Placement::Require(cpu), Some(a)) = (spec.placement, assigned) {
                assert_eq!(a.cpu, cpu);
            }
            assert_eq!(runs.map(|h| h.cpu), runs.and(assigned).map(|a| a.cpu));
            if spec.obligation == Obligation::Required {
                assert!(runs.is_some());
            } else if assigned.is_none() {
                assert!(no_room(spec.placement, &taken), "left out for no reason");
            } else if runs.is_none() {
                assert!(need(spec) > left, "left out for no reason");
            }
        }
    }
    assert_eq!(resources.pool().ram_chunks, pool, "all of it comes back");
}

#[test]
fn required_work_runs_and_the_rest_is_left_out_only_for_a_reason() {
    let step = if cfg!(miri) { 7 } else { 1 };
    for code in (0..27_000).step_by(step * step * step) {
        let specs = [
            handler(1, code % 30),
            handler(2, code / 30 % 30),
            handler(3, code / 900),
        ];
        for pool in 0..=3 {
            check(&specs, pool);
        }
    }
}

/// CPUs are given out before chunks. A handler that then gets no chunks has kept its CPU from the
/// next one, which waits for a tick at which the first is not there.
#[test]
fn a_cpu_is_not_given_on_when_its_handler_gets_no_chunks() {
    let specs = [handler(1, 5 + 20), handler(2, 5), handler(3, 5)];
    let mut plan = ExecutionPlan::new(CpuSet::from_count(1).unwrap());
    for spec in specs {
        plan.insert(spec).unwrap();
    }
    let mut resources: ResourceManager =
        ResourceManager::with_key(1, ResourcePool::new(1, 0), Key::from_seed(1));
    assert_eq!(plan.assignments(Tick(0)).unwrap()[0].handler_id, 1);
    let admitted = plan.admit(&mut resources, Tick(0)).unwrap();
    assert!(admitted.handlers().is_empty());
}
