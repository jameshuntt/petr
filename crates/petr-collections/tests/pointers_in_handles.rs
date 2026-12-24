//! The pointers that petr-collections and petr-core hand out, used the way their documentation
//! allows. For Miri, under Stacked Borrows and with `MIRIFLAGS=-Zmiri-tree-borrows`.
//!
//! Each test first does everything that could end an older pointer (growth of the vector that
//! holds the boxes, shared reads through the collection, other insertions and removals) and then
//! reads through the pointer.

use core::ptr::NonNull;

use petr_collections::{DispatchVec, KeyedTaggedVec, TaggedSlab, TaggedVec};
use petr_core::{
    Key, KeyedTaggedNonNull, ProphecyBits, SelectorWord, SplitTaggedNonNull, TaggedNonNull,
};

const MANY: u64 = 70;

/// Slab: "reading through it is sound from insert until the value is removed or the slab is
/// dropped".
#[test]
fn slab_pointer_is_good_for_reading_until_removal() {
    let mut slab = TaggedSlab::<u64, 2>::new();
    let first = slab.insert(1000, 1).unwrap();
    let mut others = Vec::new();
    for n in 0..MANY {
        // The vector of slots grows and moves its boxes several times.
        others.push(slab.insert(n, 0).unwrap());
        assert_eq!(slab.get(first), Some(&1000));
    }
    for (n, other) in others.iter().enumerate() {
        if n % 2 == 0 {
            assert_eq!(slab.remove(*other), Some(n as u64));
        }
    }
    // A slot is used again; the first value does not move.
    let again = slab.insert(5, 3).unwrap();
    let shared = slab.get(first).unwrap();
    // SAFETY: the value was not removed and the slab lives; only reads go on.
    let through_pointer = unsafe { *first.tagged.as_ref() };
    assert_eq!((through_pointer, *shared), (1000, 1000));
    // SAFETY: as above, for the values that were not removed.
    for (n, other) in others.iter().enumerate().filter(|(n, _)| n % 2 == 1) {
        assert_eq!(unsafe { *other.tagged.as_ref() }, n as u64);
    }
    assert_eq!(unsafe { *again.tagged.as_ref() }, 5);
    assert_eq!(first.tagged.clean_addr(), shared as *const u64 as usize);
}

/// Keyed vector: "the pointer it reveals may be read through for as long as the vector lives".
#[test]
fn keyed_vec_pointer_is_good_for_reading_while_the_vector_lives() {
    let key = Key::<3>::from_seed(9);
    let mut vec = KeyedTaggedVec::<u64, 3>::with_key(key);
    let first = vec.push(1000, 1).unwrap();
    let early = vec.handle(first).unwrap();
    for n in 0..MANY {
        vec.push(n, 0).unwrap();
        // A search over every box, by shared reference.
        assert_eq!(vec.get_by_handle(early).unwrap(), Some(&1000));
    }
    for index in 0..vec.len() {
        let handle = vec.handle(index).unwrap();
        let pointer = handle.reveal(key).unwrap();
        let shared = vec.get_by_handle(handle).unwrap().unwrap();
        // SAFETY: the vector lives and nothing writes.
        assert_eq!(unsafe { *pointer.as_ptr() }, *shared);
    }
    // The handle taken before the vector grew is as good as one taken now.
    // SAFETY: as above.
    assert_eq!(unsafe { *early.reveal(key).unwrap().as_ptr() }, 1000);
    // A wrong key is noticed, because the handle knows its pointer.
    assert!(early.reveal(Key::<3>::from_seed(10)).is_err());
    // A word without a pointer is found by its address and read through the box.
    let by_word = KeyedTaggedNonNull::<u64, 3>::from_stored_word(early.stored_nonzero());
    assert_eq!(vec.get_by_handle(by_word).unwrap(), Some(&1000));
}

#[test]
fn dispatch_vec_pointer_is_good_for_reading_while_the_vector_lives() {
    let mut vec = DispatchVec::<u64, 3>::new();
    for n in 0..MANY {
        vec.push(
            n,
            (n % 8) as usize,
            SelectorWord::new(1, 1, n as u8),
            ProphecyBits::unpack(0),
        )
        .unwrap();
        // The handles are looked at while the vector grows.
        assert_eq!(vec.handles().count() as u64, n + 1);
    }
    for (n, handle) in vec.handles().enumerate() {
        // SAFETY: the vector lives and nothing writes.
        assert_eq!(unsafe { *handle.ptr.as_ref() }, n as u64);
        assert_eq!(handle.ptr.tag(), n % 8);
    }
}

/// Tagged vector: "for reading only, and only until the item is next borrowed mutably".
#[test]
fn tagged_vec_pointer_is_taken_again_after_a_mutable_borrow() {
    let mut vec = TaggedVec::<u64, 3>::new();
    for n in 0..MANY {
        vec.push(n, 0).unwrap();
    }
    let before = vec.handle(3).unwrap();
    // SAFETY: nothing was borrowed mutably since the handle was taken.
    assert_eq!(unsafe { *before.as_ref() }, 3);
    *vec.get_mut(3).unwrap() = 33;
    vec.set_tag(3, 5).unwrap();
    let after = vec.handle(3).unwrap();
    // SAFETY: taken after the mutable borrow ended.
    assert_eq!(unsafe { *after.as_ref() }, 33);
    assert_eq!((after.tag(), after.clean_addr()), (5, before.clean_addr()));
}

/// petr-core: a tagged pointer made from a mutable reference writes and reads; one made from a
/// word has an address and nothing else, and is never dereferenced here.
#[test]
fn core_pointers_keep_what_they_were_made_from() {
    let mut value = 5u64;
    let tagged = TaggedNonNull::<u64, 3>::from_mut(&mut value, 7).unwrap();
    // SAFETY: `value` lives, and nothing else touches it until the last use of `tagged`.
    unsafe {
        *tagged.as_mut() += 1;
        assert_eq!(*tagged.as_ref(), 6);
    }
    let again = tagged.with_tag(1).unwrap();
    // SAFETY: as above; a copy with another tag is the same pointer.
    unsafe { *again.as_mut() += 1 };
    assert_eq!(value, 7);

    let mut value = 9u64;
    let pointer = NonNull::from(&mut value);
    let split = SplitTaggedNonNull::<u64, 3>::new(pointer, 0xAB, 5).unwrap();
    // SAFETY: `value` lives and is not otherwise used meanwhile.
    unsafe { *split.clean().as_ptr() += 1 };
    let keyed = KeyedTaggedNonNull::<u64, 3>::new(pointer, 2, Key::from_seed(3)).unwrap();
    // SAFETY: as above.
    unsafe { *keyed.reveal(Key::from_seed(3)).unwrap().as_ptr() += 1 };
    assert_eq!(value, 11);

    // From words: only numbers come back out.
    let word = TaggedNonNull::<u64, 3>::from_word(0x1000 | 3).unwrap();
    assert_eq!(
        (word.clean_addr(), word.tag(), word.word()),
        (0x1000, 3, 0x1003)
    );
    let word = SplitTaggedNonNull::<u64, 3>::from_word(0x2000 | 1).unwrap();
    assert_eq!((word.clean_addr(), word.low(), word.top()), (0x2000, 1, 0));
}
