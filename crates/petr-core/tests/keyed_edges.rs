//! Keyed words at their edges.

use core::ptr::NonNull;

use petr_core::{Key, KeyedTaggedNonNull, TagError};

#[repr(align(16))]
struct Page(#[allow(dead_code)] u8);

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
