//! The codes, written out once more: a code that was given does not change.

use liaise::{Liaise, LiaiseRegistry};
use petr_collections::KeyedArenaError;
use petr_core::TagError;

/// An error with its code, slug and evidence.
type Row<'a, E> = (E, u16, &'a str, &'a [(&'a str, &'a str)]);

/// Code, slug and evidence of each error, and that the text is the one it has without the feature.
fn check<E: Liaise + std::error::Error>(expected: &[Row<'_, E>]) {
    let codes: Vec<u16> = expected.iter().map(|(_, code, ..)| *code).collect();
    assert_eq!(codes, E::ALL_CODES);
    for (error, code, slug, evidence) in expected {
        let report = error.liaise_report();
        assert_eq!(report.code, format!("PTCO{code:04}"));
        assert_eq!(error.slug(), *slug);
        assert_eq!(error.message(), error.to_string());
        assert!(error.help().is_some_and(|help| !help.is_empty()));
        assert_eq!(error.evidence().len(), evidence.len());
        for (name, value) in *evidence {
            assert_eq!(report.evidence_value(name), Some(*value), "{slug}");
        }
    }
    let descriptors = expected.iter().map(|(error, ..)| error.descriptor());
    assert!(LiaiseRegistry::new("petr-collections", descriptors.collect()).is_ok());
}

#[test]
fn keyed_arena_error_codes() {
    check(&[
        (
            KeyedArenaError::BadIndex { index: 4 },
            1,
            "bad-index",
            &[("index", "4")],
        ),
        (
            KeyedArenaError::Vacant { index: 4 },
            2,
            "vacant",
            &[("index", "4")],
        ),
        (
            KeyedArenaError::StaleGeneration {
                index: 4,
                handle_generation: 5,
                live_generation: 6,
            },
            3,
            "stale-generation",
            &[
                ("index", "4"),
                ("handle_generation", "5"),
                ("live_generation", "6"),
            ],
        ),
        (
            KeyedArenaError::CheckMismatch { index: 4 },
            4,
            "check-mismatch",
            &[("index", "4")],
        ),
        (
            KeyedArenaError::SelectorMismatch { index: 4 },
            5,
            "selector-mismatch",
            &[("index", "4")],
        ),
        (
            KeyedArenaError::ProphecyMismatch { index: 4 },
            6,
            "prophecy-mismatch",
            &[("index", "4")],
        ),
        (
            KeyedArenaError::RevealMismatch { index: 4 },
            7,
            "reveal-mismatch",
            &[("index", "4")],
        ),
        (
            KeyedArenaError::CapacityExceeded,
            8,
            "capacity-exceeded",
            &[],
        ),
        (
            KeyedArenaError::Tag(TagError::ZeroModulus),
            9,
            "tag",
            &[("source", "residual modulus cannot be zero")],
        ),
    ]);
}
