//! All four requirements against all four sets of capabilities, by sets of letters.

use petr_protection::{ProtectionCapabilities, ProtectionError, ProtectionRequirement, require};

const REQUIREMENTS: [(ProtectionRequirement, &str); 4] = [
    (ProtectionRequirement::None, ""),
    (ProtectionRequirement::Authentication, "a"),
    (ProtectionRequirement::MemoryTagging, "m"),
    (ProtectionRequirement::AuthenticationAndMemoryTagging, "am"),
];
const CAPABILITIES: [(ProtectionCapabilities, &str); 4] = [
    (ProtectionCapabilities::NONE, ""),
    (ProtectionCapabilities::AUTHENTICATION, "a"),
    (ProtectionCapabilities::MEMORY_TAGGING, "m"),
    (ProtectionCapabilities::ALL, "am"),
];

#[test]
fn a_requirement_is_met_by_the_sets_that_contain_it() {
    for (requirement, needs) in REQUIREMENTS {
        assert_eq!(requirement.is_none(), needs.is_empty());
        for (capabilities, has) in CAPABILITIES {
            let met = needs.chars().all(|need| has.contains(need));
            assert_eq!(capabilities.supports(requirement), met);
            let expected = if met {
                Ok(())
            } else {
                Err(ProtectionError::Unsupported {
                    requirement,
                    capabilities,
                })
            };
            assert_eq!(require(capabilities, requirement), expected);
        }
    }
}

#[test]
fn union_and_intersection_are_those_of_the_sets() {
    for (a, in_a) in CAPABILITIES {
        for (b, in_b) in CAPABILITIES {
            for (both, one_is_enough) in [(a.union(b), true), (a.intersection(b), false)] {
                let has = |c| match one_is_enough {
                    true => in_a.contains(c) || in_b.contains(c),
                    false => in_a.contains(c) && in_b.contains(c),
                };
                assert_eq!(both.authentication(), has('a'));
                assert_eq!(both.memory_tagging(), has('m'));
            }
        }
    }
    assert_eq!(
        ProtectionCapabilities::default(),
        ProtectionCapabilities::NONE
    );
    let none = ProtectionRequirement::default();
    assert_eq!(none, ProtectionRequirement::None);
}

#[test]
fn a_refusal_names_what_was_needed_and_what_there_is() {
    let text = require(
        ProtectionCapabilities::AUTHENTICATION,
        ProtectionRequirement::MemoryTagging,
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        text,
        "protection requirement MemoryTagging is not supported by capabilities \
         ProtectionCapabilities { authentication: true, memory_tagging: false }"
    );
}
