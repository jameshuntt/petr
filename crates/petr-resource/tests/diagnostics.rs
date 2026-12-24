//! The codes, written out once more: a code that was given does not change.

use liaise::{Liaise, LiaiseRegistry};
use petr_core::TagError;
use petr_resource::{ResourceEffect, ResourceError, ResourceKind, ResourceOp, ResourceRefusal};

/// An error with its code, slug and evidence.
type Row<'a, E> = (E, u16, &'a str, &'a [(&'a str, &'a str)]);

/// Code, slug and evidence of each error, and that the text is the one it has without the feature.
fn check<E: Liaise + std::error::Error>(expected: &[Row<'_, E>]) {
    let codes: Vec<u16> = expected.iter().map(|(_, code, ..)| *code).collect();
    assert_eq!(codes, E::ALL_CODES);
    for (error, code, slug, evidence) in expected {
        let report = error.liaise_report();
        assert_eq!(report.code, format!("PTRS{code:04}"));
        assert_eq!(error.slug(), *slug);
        assert_eq!(error.message(), error.to_string());
        assert!(error.help().is_some_and(|help| !help.is_empty()));
        assert_eq!(error.evidence().len(), evidence.len());
        for (name, value) in *evidence {
            assert_eq!(report.evidence_value(name), Some(*value), "{slug}");
        }
    }
    let descriptors = expected.iter().map(|(error, ..)| error.descriptor());
    assert!(LiaiseRegistry::new("petr-resource", descriptors.collect()).is_ok());
}

#[test]
fn resource_error_codes() {
    check(&[
        (
            ResourceError::NotEnough {
                kind: ResourceKind::Ram,
                requested: 3,
                available: 2,
            },
            1,
            "not-enough",
            &[("kind", "Ram"), ("requested", "3"), ("available", "2")],
        ),
        (ResourceError::InvalidHandle, 2, "invalid-handle", &[]),
        (
            ResourceError::WrongPool {
                expected: 1,
                found: 2,
            },
            3,
            "wrong-pool",
            &[("expected", "1"), ("found", "2")],
        ),
        (
            ResourceError::StaleHandle {
                index: 4,
                handle_generation: 5,
                live_generation: 6,
            },
            4,
            "stale-handle",
            &[
                ("index", "4"),
                ("handle_generation", "5"),
                ("live_generation", "6"),
            ],
        ),
    ]);
}

#[test]
fn resource_refusal_codes() {
    check(&[
        (
            ResourceRefusal::NotEnough {
                kind: ResourceKind::Ram,
                requested: 3,
                available: 2,
            },
            11,
            "request-not-enough",
            &[("kind", "Ram"), ("requested", "3"), ("available", "2")],
        ),
        (
            ResourceRefusal::NotAnAllocation {
                kind: ResourceKind::Ram,
                op: ResourceOp::Release,
                effect: ResourceEffect::Relinquish,
            },
            12,
            "not-an-allocation",
            &[("kind", "Ram"), ("op", "Release"), ("effect", "Relinquish")],
        ),
        (
            ResourceRefusal::CounterOverflow {
                kind: ResourceKind::Ram,
                current: u32::MAX,
                added: 1,
            },
            13,
            "counter-overflow",
            &[("kind", "Ram"), ("current", "4294967295"), ("added", "1")],
        ),
        (
            ResourceRefusal::HandlesExhausted,
            14,
            "handles-exhausted",
            &[],
        ),
        (
            ResourceRefusal::CheckWord(TagError::ZeroModulus),
            15,
            "check-word",
            &[("source", "ZeroModulus")],
        ),
    ]);
}
