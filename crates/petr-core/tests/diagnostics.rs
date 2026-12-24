//! The codes, written out once more: a code that was given does not change.

use liaise::{Liaise, LiaiseRegistry};
use petr_core::TagError;

/// An error with its code, slug and evidence.
type Row<'a, E> = (E, u16, &'a str, &'a [(&'a str, &'a str)]);

/// Code, slug and evidence of each error, and that the text is the one it has without the feature.
fn check<E: Liaise + std::error::Error>(expected: &[Row<'_, E>]) {
    let codes: Vec<u16> = expected.iter().map(|(_, code, ..)| *code).collect();
    assert_eq!(codes, E::ALL_CODES);
    for (error, code, slug, evidence) in expected {
        let report = error.liaise_report();
        assert_eq!(report.code, format!("PTCR{code:04}"));
        assert_eq!(error.slug(), *slug);
        assert_eq!(error.message(), error.to_string());
        assert!(error.help().is_some_and(|help| !help.is_empty()));
        assert_eq!(error.evidence().len(), evidence.len());
        for (name, value) in *evidence {
            assert_eq!(report.evidence_value(name), Some(*value), "{slug}");
        }
    }
    let descriptors = expected.iter().map(|(error, ..)| error.descriptor());
    assert!(LiaiseRegistry::new("petr-core", descriptors.collect()).is_ok());
}

#[test]
fn tag_error_codes() {
    check(&[
        (
            TagError::LowBitsTooLarge { bits: 13, max: 12 },
            1,
            "low-bits-too-large",
            &[("bits", "13"), ("max", "12")],
        ),
        (
            TagError::TagTooLarge { tag: 16, mask: 15 },
            2,
            "tag-too-large",
            &[("tag", "16"), ("mask", "15")],
        ),
        (TagError::NullAddress, 3, "null-address", &[]),
        (
            TagError::Misaligned { addr: 8, align: 16 },
            4,
            "misaligned",
            &[("addr", "8"), ("align", "16")],
        ),
        (TagError::KeyRevealFailed, 5, "key-reveal-failed", &[]),
        (TagError::ZeroModulus, 6, "zero-modulus", &[]),
        (
            TagError::BadResidue {
                modulus: 3,
                residue: 3,
            },
            7,
            "bad-residue",
            &[("modulus", "3"), ("residue", "3")],
        ),
    ]);
}
