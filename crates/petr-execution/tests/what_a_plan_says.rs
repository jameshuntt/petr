//! What a plan, its state and an admission say about themselves.

#[cfg(not(feature = "core-affinity"))]
use petr_affinity::AffinityError;
use petr_affinity::{CpuSet, Placement};
use petr_core::Key;
use petr_execution::{
    AdmissionEpoch, EffectIdentity, ExecutionError, ExecutionPlan, HandlerReadiness, HandlerSpec,
    Obligation,
};
use petr_resource::{ResourceManager, ResourcePool};
use petr_temporal::{Tick, Window};

fn plan(ids: impl IntoIterator<Item = u32>) -> ExecutionPlan {
    let mut plan = ExecutionPlan::new(CpuSet::from_count(8).unwrap());
    for id in ids {
        plan.insert(HandlerSpec {
            id,
            name: "h",
            window: Window::new(1, 1, 0).unwrap(),
            placement: Placement::Any,
            obligation: Obligation::Required,
            resource: None,
        })
        .unwrap();
    }
    plan
}

fn readiness(plan: &ExecutionPlan, completed: &[u32]) -> Vec<HandlerReadiness> {
    let mut state = plan.state();
    for id in completed {
        state.mark_completed(*id);
    }
    let all = plan.inspect(Tick(3), &state);
    all.into_iter().map(|handler| handler.readiness).collect()
}

#[test]
fn a_handler_runs_once_or_again_as_the_plan_says() {
    use HandlerReadiness::{Completed, Ready};
    let mut plan = plan([1, 2]);
    assert!(!plan.is_once(1));
    assert_eq!(readiness(&plan, &[1]), [Ready, Ready]);
    plan.set_once(1).unwrap();
    assert!(plan.is_once(1) && !plan.is_once(2));
    // Once, and not completed yet.
    assert_eq!(readiness(&plan, &[2]), [Ready, Ready]);
    assert_eq!(readiness(&plan, &[1]), [Completed, Ready]);
    plan.set_repeating(1).unwrap();
    assert!(!plan.is_once(1));
    assert_eq!(readiness(&plan, &[1]), [Ready, Ready]);
    for refused in [plan.set_once(9), plan.set_repeating(9)] {
        assert!(matches!(refused, Err(ExecutionError::UnknownHandler(9))));
    }
}

#[test]
fn dependencies_and_completed_handlers_are_listed_in_order() {
    let mut plan = plan(1..=5);
    for prerequisite in [5, 2, 4, 2] {
        plan.add_dependency(3, prerequisite).unwrap();
    }
    assert_eq!(plan.dependencies(3).unwrap(), [2, 4, 5]);
    assert!(plan.dependencies(1).unwrap().is_empty());
    assert!(matches!(
        plan.dependencies(9),
        Err(ExecutionError::UnknownHandler(9))
    ));

    let mut state = plan.state();
    for id in [5, 2, 4] {
        state.mark_completed(id);
    }
    assert_eq!(state.completed().collect::<Vec<_>>(), [2, 4, 5]);
    state.clear_completed(4);
    assert_eq!(state.completed().collect::<Vec<_>>(), [2, 5]);
}

#[test]
fn an_admission_and_its_leases_carry_their_epoch() {
    let plan = plan([1]);
    let mut resources: ResourceManager =
        ResourceManager::with_key(1, ResourcePool::new(0, 0), Key::from_seed(1));
    let epoch = AdmissionEpoch::new(77);
    let admitted = plan.admit_in_epoch(&mut resources, Tick(3), epoch).unwrap();
    let lease = admitted.lease(1).unwrap();
    assert_eq!((admitted.epoch(), lease.epoch()), (epoch, epoch));
    assert_eq!((admitted.tick(), lease.tick()), (Tick(3), Tick(3)));
    let text = format!("{:?}", lease.authority());
    assert!(text.contains("AdmissionEpoch(77)"), "{text}");
    assert!(text.contains("status: Active"), "{text}");
}

/// Without the feature a lease must say that it did not pin.
#[cfg(not(feature = "core-affinity"))]
#[test]
fn pinning_that_did_not_happen_is_an_error() {
    let plan = plan([1]);
    let mut resources: ResourceManager =
        ResourceManager::with_key(1, ResourcePool::new(0, 0), Key::from_seed(1));
    let admitted = plan.admit(&mut resources, Tick(0)).unwrap();
    let mut env = ();
    let mut built = false;
    let bound = admitted
        .lease(1)
        .unwrap()
        .run_bound_scoped(&mut env, |_| built = true)
        .map(drop);
    assert!(!built);
    let leased = admitted.lease(1).unwrap().pin_current();
    for result in [bound, leased, admitted.pin_current(1)] {
        assert!(matches!(
            result,
            Err(ExecutionError::Affinity(AffinityError::PinningUnsupported))
        ));
    }
}

#[test]
fn an_effect_identity_gives_its_bytes_back() {
    let bytes = std::array::from_fn(|at| at as u8 + 3);
    assert_eq!(EffectIdentity::from_bytes(bytes).bytes(), bytes);
}
