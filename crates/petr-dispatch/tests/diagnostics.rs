//! The codes, written out once more: a code that was given does not change.

use liaise::{Liaise, LiaiseRegistry};
use petr_dispatch::DispatchError;

/// An error with its code, slug and evidence.
type Row<'a, E> = (E, u16, &'a str, &'a [(&'a str, &'a str)]);

/// Code, slug and evidence of each error, and that the text is the one it has without the feature.
fn check<E: Liaise + std::error::Error>(expected: &[Row<'_, E>]) {
    let codes: Vec<u16> = expected.iter().map(|(_, code, ..)| *code).collect();
    assert_eq!(codes, E::ALL_CODES);
    for (error, code, slug, evidence) in expected {
        let report = error.liaise_report();
        assert_eq!(report.code, format!("PTDI{code:04}"));
        assert_eq!(error.slug(), *slug);
        assert_eq!(error.message(), error.to_string());
        assert!(error.help().is_some_and(|help| !help.is_empty()));
        assert_eq!(error.evidence().len(), evidence.len());
        for (name, value) in *evidence {
            assert_eq!(report.evidence_value(name), Some(*value), "{slug}");
        }
    }
    let descriptors = expected.iter().map(|(error, ..)| error.descriptor());
    assert!(LiaiseRegistry::new("petr-dispatch", descriptors.collect()).is_ok());
}

#[test]
fn dispatch_error_codes() {
    check(&[
        (
            DispatchError::OperationNotFound(7),
            1,
            "operation-not-found",
            &[("selector", "7")],
        ),
        (
            DispatchError::InvalidInput("why".into()),
            2,
            "invalid-input",
            &[("reason", "why")],
        ),
        (
            DispatchError::UnknownOperationType("x".into()),
            3,
            "unknown-operation-type",
            &[("name", "x")],
        ),
        (
            DispatchError::MissingParam {
                op: "nop".into(),
                param: "value",
            },
            4,
            "missing-param",
            &[("op", "nop"), ("param", "value")],
        ),
        (
            DispatchError::InvalidContinuation(4),
            5,
            "invalid-continuation",
            &[("index", "4")],
        ),
    ]);
}
