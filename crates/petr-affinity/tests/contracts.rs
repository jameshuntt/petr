//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use petr_affinity::{AffinityError, CpuId, CpuSet, Placement};
use test_spec_contract::contract_tests;
use test_spec_contract::error_system::ErrorSystem;
use test_spec_contract::total_function::TotalFunction;

struct Errors;

impl ErrorSystem for Errors {
    type Error = AffinityError;
    const VARIANTS: Option<usize> = Some(6);

    fn samples() -> Vec<AffinityError> {
        vec![
            AffinityError::EmptyCpuSet,
            AffinityError::DiscoveryUnavailable,
            AffinityError::CpuNotAllowed(CpuId(7)),
            AffinityError::CpuBusy(CpuId(7)),
            AffinityError::PinningUnsupported,
            AffinityError::PinningFailed(CpuId(7)),
        ]
    }
    fn about() -> Vec<(AffinityError, Vec<&'static str>)> {
        vec![
            (AffinityError::CpuNotAllowed(CpuId(7)), vec!["CPU 7"]),
            (AffinityError::CpuBusy(CpuId(7)), vec!["CPU 7"]),
            (AffinityError::PinningFailed(CpuId(7)), vec!["CPU 7"]),
        ]
    }
}

contract_tests!(error_system: errors = Errors);

/// Which CPU is chosen, whatever its number: against the rules written out on sorted lists.
struct Chosen;

impl TotalFunction for Chosen {
    const ARGS: &'static [&'static str] = &["wanted", "allowed", "occupied"];

    fn call(args: &[u64]) -> Result<String, String> {
        let [wanted, allowed, occupied] = [args[0], args[1], args[2]].map(|n| CpuId(n as usize));
        let set = CpuSet::new(vec![allowed, CpuId(3), allowed]).map_err(|e| e.to_string())?;
        let prefer = Placement::Prefer(wanted).resolve(&set, &[occupied]);
        let any = Placement::Any.resolve(&set, &[occupied]);
        let required = Placement::Require(wanted).resolve(&set, &[occupied]);
        Ok(format!("{:?} {:?} {:?}", required.ok(), prefer, any))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let [wanted, allowed, occupied] = [args[0], args[1], args[2]].map(|n| CpuId(n as usize));
        let lowest = [allowed.min(CpuId(3)), allowed.max(CpuId(3))]
            .into_iter()
            .find(|cpu| *cpu != occupied);
        let good = (wanted == allowed || wanted == CpuId(3)) && wanted != occupied;
        let required = good.then_some(Some(wanted));
        let prefer = if good { Some(wanted) } else { lowest };
        Some(Ok(format!("{required:?} Ok({prefer:?}) Ok({lowest:?})")))
    }
}

contract_tests!(total_function: chosen = Chosen);
