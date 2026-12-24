//! The words at their edges: every tag width, addresses that nothing was allocated at, and keys
//! made to measure. The expected words are worked out here with plain arithmetic.

use core::num::NonZeroUsize;
use core::ptr::{self, NonNull};

use petr_core::{
    Key, KeyMaterial, KeyedTaggedNonNull, LowTagLayout, SplitTaggedNonNull, TagError, TaggedNonNull,
};

/// Aligned for the widest layout that is allowed.
#[repr(align(4096))]
struct Page(u8);

/// A pointer to nothing, for its address only.
fn at(address: usize) -> NonNull<u8> {
    NonNull::new(ptr::without_provenance_mut(address)).unwrap()
}

/// The seed that `Key::from_seed` turns into `mask`: its three steps, backwards.
fn seed_for(mask: usize) -> u64 {
    fn undo(value: usize, step: impl Fn(usize) -> usize) -> usize {
        // Every round makes at least seven more bits right.
        (0..usize::BITS).fold(value, |guess, _| value ^ step(guess))
    }
    let x = undo(mask, |x| x << 17);
    let x = undo(x, |x| x >> 7);
    undo(x, |x| x << 13) as u64
}

macro_rules! each_width {
    ($check:ident: $($bits:literal)*) => { $($check::<$bits>();)* };
}

#[test]
fn every_width_and_every_tag_makes_the_word_and_gives_it_back() {
    fn check<const BITS: usize>() {
        let mut page = Box::new(Page(9));
        let ptr = NonNull::from(&mut *page);
        let address = ptr.as_ptr() as usize;
        let states = 1usize << BITS;
        assert_eq!(LowTagLayout::<BITS>::TAG_STATES, states);
        assert_eq!(LowTagLayout::<BITS>::validate_layout(), Ok(()));

        // Every tag up to 256 of them, and both ends of the wider layouts. Miri: a few.
        let ends = if cfg!(miri) { 4 } else { 128 };
        for tag in (0..states).filter(|tag| *tag < ends || *tag >= states - ends.min(states)) {
            let tagged = TaggedNonNull::<Page, BITS>::new(ptr, tag).unwrap();
            assert_eq!(tagged.word(), address + tag);
            assert_eq!((tagged.clean_addr(), tagged.tag()), (address, tag));
            // SAFETY: `page` lives and nothing else borrows it.
            assert_eq!(unsafe { tagged.as_ref() }.0, 9);

            let back = TaggedNonNull::<Page, BITS>::from_word(address + tag).unwrap();
            assert_eq!((back.clean_addr(), back.tag()), (address, tag));

            let split = SplitTaggedNonNull::<Page, BITS>::new(ptr, 0xC3, tag).unwrap();
            let back = SplitTaggedNonNull::<Page, BITS>::from_word(split.word()).unwrap();
            assert_eq!(
                (back.top(), back.clean_addr(), back.low()),
                (0xC3, address, tag)
            );

            let key = Key::<BITS>::from_seed(0x5EED);
            let keyed = KeyedTaggedNonNull::<Page, BITS>::new(ptr, tag, key).unwrap();
            assert_eq!(keyed.tag(), tag);
            assert_eq!(keyed.reveal(key), Ok(ptr));
        }
        for tag in [states, states + 1, usize::MAX] {
            assert_eq!(
                TaggedNonNull::<Page, BITS>::new(ptr, tag).unwrap_err(),
                TagError::TagTooLarge {
                    tag,
                    mask: states - 1
                }
            );
        }
        // One bit below the alignment is enough to be refused.
        for bit in 0..BITS {
            assert_eq!(
                TaggedNonNull::<u8, BITS>::new(at(address + (1 << bit)), 0).unwrap_err(),
                TagError::Misaligned {
                    addr: address + (1 << bit),
                    align: states
                }
            );
        }
    }
    each_width!(check: 0 1 2 3 4 5 6 7 8 9 10 11 12);
}

#[test]
fn a_width_over_twelve_is_an_error_and_not_a_panic() {
    fn check<const BITS: usize>() {
        let refused = TagError::LowBitsTooLarge {
            bits: BITS,
            max: 12,
        };
        assert_eq!(
            LowTagLayout::<BITS>::validate_layout(),
            Err(refused.clone())
        );
        assert_eq!(
            TaggedNonNull::<u8, BITS>::new(at(4096), 0).unwrap_err(),
            refused
        );
        assert_eq!(
            TaggedNonNull::<u8, BITS>::from_word(4096).unwrap_err(),
            refused
        );
    }
    each_width!(check: 13 16 31);
}

#[test]
fn the_smallest_and_the_largest_address_go_through() {
    let largest = !0b1111usize;
    for address in [16, largest] {
        let tagged = TaggedNonNull::<u8, 4>::new(at(address), 0b1010).unwrap();
        assert_eq!(tagged.word(), address | 0b1010);
        let back = TaggedNonNull::<u8, 4>::from_word(tagged.word()).unwrap();
        assert_eq!((back.clean_addr(), back.tag()), (address, 0b1010));
    }
}

/// The user half of the address space with four and with five levels of page tables on x86-64,
/// and with 48 and 52 bits on AArch64, ends below the top byte. What does use it: every address
/// of 16 MiB and more where pointers have 32 bits, a heap that tags its pointers there (as
/// Android does), and the kernel half.
#[test]
fn a_split_word_says_when_the_address_uses_the_top_byte_itself() {
    type Split = SplitTaggedNonNull<u8, 4>;
    let shift = usize::BITS - 8;
    let below = (1usize << shift) - 16;
    for top in [0u8, 1, 0x7F, 0xFF] {
        let split = Split::new(at(below), top, 7).unwrap();
        let word = split.checked_word().unwrap();
        assert_eq!(word, split.word());
        let back = Split::from_word(word).unwrap();
        assert_eq!((back.top(), back.clean_addr(), back.low()), (top, below, 7));
    }
    for address_byte in [1usize, 0x12, 0xB4, 0xFF] {
        let address = (address_byte << shift) | below;
        for top in [0u8, 1, 0xFF] {
            let split = Split::new(at(address), top, 7).unwrap();
            // The parts are right. No word can hold them all.
            assert_eq!(
                (split.top(), split.clean_addr(), split.low()),
                (top, address, 7)
            );
            assert_eq!(split.checked_word(), None);
        }
    }
}

#[test]
fn the_wrong_key_is_an_error_where_the_pointer_is_known() {
    let mut page = Box::new(Page(1));
    let ptr = NonNull::from(&mut *page);
    let key = Key::<4>::from_seed(1);
    let wrong = Key::<4>::from_seed(2);
    let keyed = KeyedTaggedNonNull::<Page, 4>::new(ptr, 3, key).unwrap();
    assert_eq!(keyed.reveal(key), Ok(ptr));
    assert_eq!(keyed.reveal(wrong), Err(TagError::KeyRevealFailed));

    // A word alone has nothing to compare with: some address comes out.
    let word = KeyedTaggedNonNull::<Page, 4>::from_stored_word(keyed.stored_nonzero());
    let address = word.reveal(wrong).unwrap().as_ptr() as usize;
    assert_eq!(address, ptr.as_ptr() as usize ^ key.mask() ^ wrong.mask());
}

#[test]
fn what_is_masked_can_be_revealed() {
    let key = Key::<4>::from_seed(77);
    // Zero is no address: its word would only ever reveal to an error.
    for tag in [0, 5] {
        assert_eq!(key.mask_addr(0, tag), Err(TagError::NullAddress));
    }
    for address in [16, 32, 4096, !0b1111usize] {
        for tag in [0, 1, 15] {
            let word = key.mask_addr(address, tag).unwrap();
            assert_eq!(key.reveal_addr(word), Ok(address));
        }
    }
}

/// One address in all is the mask itself. Its word is only the tag, and with tag zero no word.
#[test]
fn the_address_that_equals_the_mask_needs_a_tag() {
    let address = 0x7_7770usize;
    let key = Key::<4>::from_seed(seed_for(address));
    assert_eq!(key.mask(), address);
    assert_eq!(key.mask_addr(address, 0), Err(TagError::NullAddress));
    let word = key.mask_addr(address, 9).unwrap();
    assert_eq!(word.get(), 9);
    assert_eq!(key.reveal_addr(word), Ok(address));
}

#[test]
fn a_seed_that_mixes_to_nothing_still_makes_a_key() {
    fn check<const BITS: usize>() {
        for seed in [0, seed_for(LowTagLayout::<BITS>::LOW_MASK)] {
            let mask = Key::<BITS>::from_seed(seed).mask();
            assert_ne!(mask, 0);
            assert_eq!(mask & LowTagLayout::<BITS>::LOW_MASK, 0);
        }
    }
    each_width!(check: 0 1 4 12);
}

/// `{:?}` of a manager or an arena prints its key, and that goes into logs.
#[test]
fn debug_output_does_not_have_the_mask() {
    let key = Key::<4>::from_seed(0xD00D);
    let material = KeyMaterial::<4>::from_seed(0xD00D);
    for text in [format!("{key:?}"), format!("{material:?}")] {
        assert!(!text.contains(&key.mask().to_string()), "{text}");
        assert!(text.contains("mask"), "{text}");
    }
    // A handle prints its stored word. With the address beside it the mask could be worked out.
    let mut value = 7u64;
    let handle = petr_core::KeyedTaggedNonNull::<u64, 2>::new(
        core::ptr::NonNull::from(&mut value),
        1,
        Key::<2>::from_seed(0xD00D),
    )
    .unwrap();
    let address = core::ptr::NonNull::from(&mut value).as_ptr() as usize;
    let text = format!("{handle:?}");
    assert!(!text.contains(&format!("{address:#x}")), "{text}");
    assert!(!text.contains(&address.to_string()), "{text}");
}

#[test]
fn any_word_reveals_to_an_aligned_address_or_an_error() {
    let key = Key::<12>::from_seed(3);
    for raw in [1, 0xFFF, 0x1000, key.mask(), key.mask() | 1, usize::MAX] {
        match key.reveal_addr(NonZeroUsize::new(raw).unwrap()) {
            Ok(address) => assert_eq!(address & 0xFFF, 0),
            Err(error) => {
                assert_eq!(error, TagError::NullAddress);
                assert_eq!(raw & !0xFFF, key.mask());
            }
        }
    }
}

/// A generator that gives one key every time is no generator. With 52 bits, two agree by chance
/// once in a few thousand million million runs; three that agree with the first do not.
#[test]
fn random_keys_differ() {
    let first = Key::<12>::random().mask();
    let same = (0..8).filter(|_| Key::<12>::random().mask() == first);
    assert!(same.count() < 3);
    let first = KeyMaterial::<12>::random().key().mask();
    assert_ne!(first, KeyMaterial::<12>::random().key().mask());
}

#[test]
fn key_material_is_wiped_when_it_is_dropped() {
    let mut material = core::mem::MaybeUninit::new(KeyMaterial::<4>::from_seed(9));
    assert_eq!(size_of_val(&material), size_of::<usize>());
    let place = material.as_mut_ptr();
    // SAFETY: it was written above, is dropped once here and not used as key material again. Its
    // memory is a number that stays readable.
    let (before, after) = unsafe {
        let before = place.cast::<usize>().read();
        place.drop_in_place();
        (before, place.cast::<usize>().read())
    };
    assert_eq!(before, Key::<4>::from_seed(9).mask());
    assert_eq!(after, 0);
}

#[test]
fn tagged_pointers_print_their_address_and_tags() {
    let key = Key::<4>::from_seed(3);
    let texts = [
        format!("{:?}", TaggedNonNull::<u8, 4>::new(at(0xAB00), 11).unwrap()),
        format!(
            "{:?}",
            SplitTaggedNonNull::<u8, 4>::new(at(0xAB00), 7, 11).unwrap()
        ),
        format!(
            "{:?}",
            KeyedTaggedNonNull::<u8, 4>::new(at(0xAB00), 11, key).unwrap()
        ),
    ];
    // The keyed one does not print its address: with the stored word it would give the mask.
    for text in &texts[..2] {
        assert!(text.contains("0xab00"), "{text}");
    }
    assert!(!texts[2].contains("0xab00"), "{}", texts[2]);
    assert!(texts[0].contains("tag: 11"), "{}", texts[0]);
    assert!(texts[1].contains("top: 7, low: 11"), "{}", texts[1]);
}
