//! The codes, written out once more: a code that was given does not change.

use liaise::{Liaise, LiaiseRegistry};
use petr_core::TagError;
use petr_temporal::TemporalError;

/// An error with its code, slug and evidence.
type Row<'a, E> = (E, u16, &'a str, &'a [(&'a str, &'a str)]);

/// Code, slug and evidence of each error, and that the text is the one it has without the feature.
fn check<E: Liaise + std::error::Error>(expected: &[Row<'_, E>]) {
    let codes: Vec<u16> = expected.iter().map(|(_, code, ..)| *code).collect();
    assert_eq!(codes, E::ALL_CODES);
    for (error, code, slug, evidence) in expected {
        let report = error.liaise_report();
        assert_eq!(report.code, format!("PTTM{code:04}"));
        assert_eq!(error.slug(), *slug);
        assert_eq!(error.message(), error.to_string());
        assert!(error.help().is_some_and(|help| !help.is_empty()));
        assert_eq!(error.evidence().len(), evidence.len());
        for (name, value) in *evidence {
            assert_eq!(report.evidence_value(name), Some(*value), "{slug}");
        }
    }
    let descriptors = expected.iter().map(|(error, ..)| error.descriptor());
    assert!(LiaiseRegistry::new("petr-temporal", descriptors.collect()).is_ok());
}

#[test]
fn temporal_error_codes() {
    check(&[
        (TemporalError::InvalidPeriod, 1, "invalid-period", &[]),
        (TemporalError::EmptyWindow, 2, "empty-window", &[]),
        (
            TemporalError::BitsOutsidePeriod,
            3,
            "bits-outside-period",
            &[],
        ),
        (
            TemporalError::PhaseCountTooLarge,
            4,
            "phase-count-too-large",
            &[],
        ),
        (TemporalError::WrongDomain, 5, "wrong-domain", &[]),
        (TemporalError::ExpiredAuthority, 6, "expired-authority", &[]),
        (
            TemporalError::PhaseMismatch {
                expected: 1,
                found: 2,
            },
            7,
            "phase-mismatch",
            &[("expected", "1"), ("found", "2")],
        ),
        (
            TemporalError::NotEligible { tick: 9 },
            8,
            "not-eligible",
            &[("tick", "9")],
        ),
        (
            TemporalError::MissedSlots {
                expected: 1,
                observed: 4,
            },
            9,
            "missed-slots",
            &[("expected", "1"), ("observed", "4")],
        ),
        (
            TemporalError::Tag(TagError::ZeroModulus),
            10,
            "tag",
            &[("source", "residual modulus cannot be zero")],
        ),
    ]);
}
