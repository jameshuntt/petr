//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use petr_protection::{ProtectionCapabilities, ProtectionError, ProtectionRequirement, require};
use test_spec_contract::contract_tests;
use test_spec_contract::error_system::ErrorSystem;

/// Every refusal there is.
struct Errors;

impl ErrorSystem for Errors {
    type Error = ProtectionError;
    const VARIANTS: Option<usize> = Some(1);

    fn samples() -> Vec<ProtectionError> {
        let requirements = [
            ProtectionRequirement::Authentication,
            ProtectionRequirement::MemoryTagging,
            ProtectionRequirement::AuthenticationAndMemoryTagging,
        ];
        let capabilities = [
            ProtectionCapabilities::NONE,
            ProtectionCapabilities::AUTHENTICATION,
            ProtectionCapabilities::MEMORY_TAGGING,
        ];
        requirements
            .iter()
            .flat_map(|needed| capabilities.map(|has| require(has, *needed)))
            .filter_map(Result::err)
            .collect()
    }
}

contract_tests!(error_system: errors = Errors);
