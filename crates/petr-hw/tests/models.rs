//! The software models over small whole domains, and what the native side says about itself.

use std::ptr::NonNull;

use petr_core::TaggedNonNull;
use petr_hw::{
    MteAllocation, MteError, MteTag, NativePacToken, PacError, PacModifier, ProtectionBackend,
    ProtectionRequirement, SoftwarePac, SoftwarePacKey, insert_random_tag, native_mte_compiled,
    native_pac_active, native_pac_compiled, require_backend, set_mem_tag, tag_range,
    tag_range_fast,
};

#[repr(align(16))]
struct Aligned([u8; 64]);

#[test]
fn a_key_does_not_print_its_number() {
    let texts = [1, 2].map(|seed| format!("{:?}", SoftwarePacKey::from_seed(seed)));
    assert_eq!(texts, ["SoftwarePacKey(<hidden>)"; 2]);
}

/// The model has 64 bits, so among these few hundred no two agree by chance.
#[test]
fn a_software_signature_passes_only_as_it_was_made() {
    let mut values = [Aligned([1; 64]), Aligned([2; 64])];
    let [a, b] = &mut values;
    let mut all = Vec::new();
    for value in [a, b] {
        for tag in (0..16).step_by(if cfg!(miri) { 9 } else { 1 }) {
            let tagged = TaggedNonNull::<Aligned, 4>::from_mut(value, tag).unwrap();
            for modifier in 0..4 {
                for seed in 0..3 {
                    let key = SoftwarePacKey::from_seed(seed);
                    all.push((tagged, PacModifier::new(modifier), key));
                }
            }
        }
    }
    let tokens: Vec<_> = all
        .iter()
        .map(|(t, m, k)| SoftwarePac::sign(*t, *m, *k))
        .collect();
    for (at, token) in tokens.iter().enumerate() {
        for (other, (_, modifier, key)) in all.iter().enumerate() {
            // Those that differ only in the pointer and the tag, which the token carries.
            let same = at % 12 == other % 12;
            let result = SoftwarePac::authenticate(*token, *modifier, *key);
            assert_eq!(result.is_ok(), same, "{at} with {other}");
        }
    }
    let mut signatures: Vec<_> = tokens.iter().map(|token| token.signature()).collect();
    signatures.sort_unstable();
    signatures.dedup();
    assert_eq!(signatures.len(), all.len());
}

#[test]
fn components_are_told_apart_below_the_width_that_is_named() {
    let edges = [0u64, 1, 2, 3, 1 << 10, (1 << 21) - 1];
    let mut seen = std::collections::HashSet::new();
    for domain in edges {
        for generation in edges {
            for phase in edges {
                assert!(seen.insert(PacModifier::from_components(domain, generation, phase)));
            }
        }
    }
    assert_eq!(
        PacModifier::from_components(1 << 21, 0, 0),
        PacModifier::from_components(0, 1, 0)
    );
}

/// What `from_components` does with a component of 2^21 or more, and what the checked form does.
#[test]
fn the_checked_form_refuses_a_component_that_would_be_taken_for_another() {
    let limit = PacModifier::COMPONENT_LIMIT;
    // the hurt: four pairs of different contexts with one modifier each, and nothing says so
    for (a, b) in [
        ((limit, 0, 0), (0, 1, 0)),
        ((0, 2 * limit, 0), (0, 0, 1)),
        ((0, 0, limit), (1, 0, 0)),
        ((7, 2 * limit + 5, 2), (7, 5, 3)),
    ] {
        assert_ne!(a, b);
        assert_eq!(
            PacModifier::from_components(a.0, a.1, a.2),
            PacModifier::from_components(b.0, b.1, b.2)
        );
        // the refusal: the one with the wide component is not made; the other is the same as before
        assert_eq!(PacModifier::try_from_components(a.0, a.1, a.2), None);
        assert_eq!(
            PacModifier::try_from_components(b.0, b.1, b.2),
            Some(PacModifier::from_components(b.0, b.1, b.2))
        );
    }
    // each component alone at the limit, at the top, and just below
    for wide in [limit, limit + 1, u64::MAX] {
        assert_eq!(PacModifier::try_from_components(wide, 0, 0), None);
        assert_eq!(PacModifier::try_from_components(0, wide, 0), None);
        assert_eq!(PacModifier::try_from_components(0, 0, wide), None);
    }
    // below the limit nothing is refused and no two triples meet, the edges of every component included
    let edges = [0u64, 1, 2, 1 << 10, (1 << 20) + 1, limit - 2, limit - 1];
    let mut seen = std::collections::HashSet::new();
    for domain in edges {
        for generation in edges {
            for phase in edges {
                let modifier = PacModifier::try_from_components(domain, generation, phase).unwrap();
                assert_eq!(
                    modifier,
                    PacModifier::from_components(domain, generation, phase)
                );
                assert!(seen.insert(modifier), "{domain} {generation} {phase}");
            }
        }
    }
}

#[test]
fn a_tag_is_accepted_for_its_own_allocation_only() {
    for tag in 0..=u8::MAX {
        assert_eq!(MteTag::new(tag).is_ok(), tag < 16);
    }
    let mut value = Aligned([0; 64]);
    let tagged = TaggedNonNull::<Aligned, 4>::from_mut(&mut value, 1).unwrap();
    for own in 0..16 {
        let allocation = MteAllocation::new(tagged, MteTag::new(own).unwrap());
        for claimed in 0..16 {
            let handle = allocation
                .issue()
                .with_pointer_tag(MteTag::new(claimed).unwrap());
            let expected = if own == claimed {
                Ok(tagged.clean())
            } else {
                Err(MteError::TagMismatch)
            };
            assert_eq!(allocation.validate(handle), expected);
        }
    }
}

/// With the feature `aarch64-pac` this runs the instruction. On macOS the key is off and the
/// address comes back as it was: a token made of it would pass with any modifier.
#[test]
fn a_native_token_tells_modifiers_apart_or_is_not_made() {
    let mut value = Aligned([0; 64]);
    let tagged = TaggedNonNull::<Aligned, 4>::from_mut(&mut value, 1).unwrap();
    let modifiers: Vec<_> = (0..64).map(PacModifier::new).collect();
    match NativePacToken::sign(tagged, modifiers[0]) {
        Err(error) => {
            assert_eq!(error, PacError::NativeUnavailable);
            assert!(!native_pac_active());
        }
        Ok(token) => {
            assert!(native_pac_compiled() && native_pac_active());
            assert_eq!(token.authenticate(modifiers[0]), Ok(tagged.clean()));
            let passed = modifiers
                .iter()
                .filter(|modifier| token.authenticate(**modifier).is_ok());
            // Itself, and with 7 bits half of one other by chance.
            assert!(passed.count() < 8);
        }
    }
    if !native_pac_compiled() {
        assert!(!native_pac_active());
    }
}

/// None of these reaches an instruction: the range is wrong, or there is no MTE in this build.
#[test]
fn native_memory_tagging_refuses_before_it_touches_memory() {
    let mut value = Aligned([7; 64]);
    let start = value.0.as_mut_ptr();
    let inside = NonNull::new(start.wrapping_add(8)).unwrap().as_ptr();
    for (pointer, size) in [(inside, 16), (start, 8), (start, 17), (inside, 0)] {
        // SAFETY: refused for the alignment before anything else, whatever was compiled.
        unsafe {
            assert_eq!(tag_range(pointer, size), Err(MteError::MisalignedRange));
            assert_eq!(
                tag_range_fast(pointer, size),
                Err(MteError::MisalignedRange)
            );
        }
    }
    if !native_mte_compiled() {
        // SAFETY: nothing is compiled that could be executed.
        unsafe {
            assert_eq!(tag_range(start, 64), Err(MteError::NativeUnavailable));
            assert_eq!(set_mem_tag(start), Err(MteError::NativeUnavailable));
            let tagged = insert_random_tag(start, 0);
            assert_eq!(tagged, Err(MteError::NativeUnavailable));
        }
    }
    assert_eq!(value.0, [7; 64]);
}

#[test]
fn the_native_backend_offers_what_was_compiled_and_no_more() {
    let native = ProtectionBackend::NativeHardware;
    for (requirement, compiled) in [
        (ProtectionRequirement::None, true),
        (ProtectionRequirement::Authentication, native_pac_compiled()),
        (ProtectionRequirement::MemoryTagging, native_mte_compiled()),
        (
            ProtectionRequirement::AuthenticationAndMemoryTagging,
            native_pac_compiled() && native_mte_compiled(),
        ),
    ] {
        assert_eq!(require_backend(native, requirement).is_ok(), compiled);
    }
}

#[test]
fn a_token_can_be_printed_whatever_the_value_is() {
    let mut value = Aligned([0; 64]);
    let tagged = TaggedNonNull::<Aligned, 4>::from_mut(&mut value, 1).unwrap();
    let token = SoftwarePac::sign(tagged, PacModifier::new(1), SoftwarePacKey::from_seed(1));
    let allocation = MteAllocation::new(tagged, MteTag::new(9).unwrap());
    let word = format!("{:#x}", tagged.word());
    for text in [
        format!("{token:?}"),
        format!("{allocation:?}"),
        format!("{:?}", allocation.issue()),
    ] {
        assert!(text.contains(&word), "{text}");
    }
}

/// The mixer is the last step of SplitMix64, whose first numbers from state 0 are well known.
/// Modifiers and signatures change with it.
#[test]
fn the_mixer_is_that_of_splitmix64() {
    const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
    for (state, output) in [
        (GAMMA, 0xE220_A839_7B1D_CDAF),
        (GAMMA.wrapping_mul(2), 0x6E78_9E6A_A1B9_65F4),
        (GAMMA.wrapping_mul(3), 0x06C4_5D18_8009_454F),
    ] {
        assert_eq!(PacModifier::from_components(state, 0, 0).0, output);
    }
}

#[test]
fn a_generation_counts_the_retags() {
    let mut value = Aligned([0; 64]);
    let tagged = TaggedNonNull::<Aligned, 4>::from_mut(&mut value, 1).unwrap();
    let tag = MteTag::new(3).unwrap();
    let mut allocation = MteAllocation::new(tagged, tag);
    for generation in 1..5 {
        assert_eq!(allocation.generation(), generation);
        assert_eq!(allocation.issue().generation(), generation);
        allocation.retag(tag).unwrap();
    }
}
