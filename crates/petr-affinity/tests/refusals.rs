//! Placement against a rule written with sets, and what the system refuses.

use std::collections::BTreeSet;

use petr_affinity::{AffinityError, CpuId, CpuSet, Placement, pin_current};

fn cpus(mask: u32) -> Vec<CpuId> {
    (0..5).filter(|n| mask >> n & 1 == 1).map(CpuId).collect()
}

/// Five CPUs: every allowed set, every occupied one, every placement.
#[test]
fn every_small_placement_is_as_the_rule_says() {
    for allowed_mask in 1u32..32 {
        let allowed = CpuSet::new(cpus(allowed_mask)).unwrap();
        for occupied_mask in 0u32..32 {
            let occupied = cpus(occupied_mask);
            let free: BTreeSet<usize> = (0..5)
                .filter(|n| (allowed_mask & !occupied_mask) >> n & 1 == 1)
                .collect();
            let lowest = free.first().copied().map(CpuId);
            assert_eq!(Placement::Any.resolve(&allowed, &occupied), Ok(lowest));
            for wanted in 0..6 {
                let cpu = CpuId(wanted);
                let preferred = if free.contains(&wanted) {
                    Some(cpu)
                } else {
                    lowest
                };
                assert_eq!(
                    Placement::Prefer(cpu).resolve(&allowed, &occupied),
                    Ok(preferred)
                );
                let required = if allowed_mask >> wanted & 1 == 0 {
                    Err(AffinityError::CpuNotAllowed(cpu))
                } else if free.contains(&wanted) {
                    Ok(Some(cpu))
                } else {
                    Err(AffinityError::CpuBusy(cpu))
                };
                assert_eq!(
                    Placement::Require(cpu).resolve(&allowed, &occupied),
                    required
                );
            }
        }
    }
}

#[test]
fn a_set_has_a_cpu() {
    assert_eq!(CpuSet::new(Vec::new()), Err(AffinityError::EmptyCpuSet));
    assert_eq!(CpuSet::from_count(0), Err(AffinityError::EmptyCpuSet));
    let visible = CpuSet::system_visible().unwrap();
    assert!(!visible.is_empty());
    assert!(visible.as_slice().is_sorted());
}

#[test]
fn messages_name_the_cpu_by_its_number() {
    for (error, text) in [
        (
            AffinityError::CpuNotAllowed(CpuId(3)),
            "CPU 3 is outside the allowed set",
        ),
        (
            AffinityError::CpuBusy(CpuId(0)),
            "CPU 0 is already occupied",
        ),
        (
            AffinityError::PinningFailed(CpuId(70)),
            "failed to pin current thread to CPU 70",
        ),
    ] {
        assert_eq!(error.to_string(), text);
    }
}

/// The places in the CPU sets of the systems end at 32, 64, 128, 256 or 1024.
#[test]
fn pinning_to_a_cpu_that_cannot_exist_is_an_error() {
    let beyond = [64, 100_000, 1 << 20, usize::MAX];
    for id in beyond {
        let cpu = CpuId(id);
        let expected = if cfg!(feature = "core-affinity") {
            AffinityError::PinningFailed(cpu)
        } else {
            AffinityError::PinningUnsupported
        };
        assert_eq!(pin_current(cpu), Err(expected), "{id}");
    }
}

/// Where the system can pin, every CPU that it says is visible can be taken. macOS cannot.
#[test]
fn pinning_works_or_says_that_it_does_not() {
    let visible = CpuSet::system_visible().unwrap();
    std::thread::spawn(move || {
        for cpu in visible.as_slice() {
            let result = pin_current(*cpu);
            if !cfg!(feature = "core-affinity") {
                assert_eq!(result, Err(AffinityError::PinningUnsupported));
            } else if cfg!(target_os = "macos") {
                assert_eq!(result, Err(AffinityError::PinningFailed(*cpu)));
            } else if cfg!(target_os = "linux") {
                assert_eq!(result, Ok(()));
                assert_eq!(CpuSet::system_visible().unwrap().as_slice(), [*cpu]);
            }
        }
    })
    .join()
    .unwrap();
}
