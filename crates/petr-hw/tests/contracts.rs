//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use petr_core::TaggedNonNull;
use petr_hw::{MteError, PacError, PacModifier, SoftwarePac, SoftwarePacKey};
use test_spec_contract::contract_tests;
use test_spec_contract::digest::DigestFraming;
use test_spec_contract::error_system::ErrorSystem;
use test_spec_contract::total_function::TotalFunction;

struct PacErrors;

impl ErrorSystem for PacErrors {
    type Error = PacError;
    const VARIANTS: Option<usize> = Some(2);

    fn samples() -> Vec<PacError> {
        vec![PacError::NativeUnavailable, PacError::AuthenticationFailed]
    }
}

contract_tests!(error_system: pac_errors = PacErrors);

struct MteErrors;

impl ErrorSystem for MteErrors {
    type Error = MteError;
    const VARIANTS: Option<usize> = Some(7);

    fn samples() -> Vec<MteError> {
        vec![
            MteError::InvalidTag,
            MteError::WrongAllocation,
            MteError::TagMismatch,
            MteError::ExpiredGeneration,
            MteError::NativeUnavailable,
            MteError::MisalignedRange,
            MteError::Enforcement(22),
        ]
    }
    fn about() -> Vec<(MteError, Vec<&'static str>)> {
        vec![(MteError::Enforcement(22), vec!["OS error 22"])]
    }
}

contract_tests!(error_system: mte_errors = MteErrors);

/// A modifier is made of three numbers. They are told apart below 2^21, as its documentation says;
/// a larger one is refused here, because it is outside what is promised.
struct Modifier;

impl DigestFraming for Modifier {
    const FIELDS: &'static [&'static str] = &["domain", "generation", "phase"];

    fn plain() -> Vec<Vec<u8>> {
        vec![b"1".to_vec(), b"2".to_vec(), b"3".to_vec()]
    }
    fn digest(fields: &[Vec<u8>]) -> Option<String> {
        let number = |index: usize| {
            let text = std::str::from_utf8(&fields[index]).ok()?;
            text.parse::<u64>().ok().filter(|n| *n < 1 << 21)
        };
        let modifier = PacModifier::from_components(number(0)?, number(1)?, number(2)?);
        // the token's own answer, not only the number: another modifier does not authenticate
        let mut value = 7u64;
        let tagged = TaggedNonNull::<u64, 3>::from_mut(&mut value, 1).ok()?;
        let key = SoftwarePacKey::from_seed(1);
        let token = SoftwarePac::sign(tagged, modifier, key);
        SoftwarePac::authenticate(token, modifier, key).ok()?;
        Some(modifier.0.to_string())
    }
    fn hostile() -> Vec<Vec<u8>> {
        ["0", "1", "2", "3", "1023", "1024", "1048576", "2097151"]
            .iter()
            .map(|number| number.as_bytes().to_vec())
            .collect()
    }
}

contract_tests!(digest_framing: modifier = Modifier);

/// A token signed with one modifier and shown with another.
struct OtherModifier;

impl TotalFunction for OtherModifier {
    const ARGS: &'static [&'static str] = &["signed_with", "shown_with"];

    fn call(args: &[u64]) -> Result<String, String> {
        let mut value = 7u64;
        let tagged =
            TaggedNonNull::<u64, 3>::from_mut(&mut value, 1).map_err(|error| error.to_string())?;
        let key = SoftwarePacKey::from_seed(args[0]);
        let token = SoftwarePac::sign(tagged, PacModifier::new(args[0]), key);
        SoftwarePac::authenticate(token, PacModifier::new(args[1]), key)
            .map(|_| "good".to_string())
            .map_err(|error| error.to_string())
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        Some(if args[0] == args[1] {
            Ok("good".into())
        } else {
            Err(())
        })
    }
}

contract_tests!(total_function: other_modifier = OtherModifier);
