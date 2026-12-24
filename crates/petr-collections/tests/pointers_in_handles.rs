//! The pointers inside the handles of the tagged vectors and the slab. This is for Miri: without it the
//! test passes whatever the pointers are worth.

use petr_collections::{DispatchVec, KeyedTaggedVec, TaggedSlab, TaggedVec};
use petr_core::{Key, ProphecyBits, SelectorWord};

#[repr(align(16))]
#[derive(Debug, PartialEq)]
struct Item(u64);

fn selector() -> SelectorWord {
    SelectorWord::new(1, 2, 3)
}

fn prophecy() -> ProphecyBits {
    ProphecyBits::unpack(0)
}

#[test]
fn the_pointer_in_a_handle_can_be_read_through_while_the_value_is_there() {
    let mut vec = TaggedVec::<Item, 4>::new();
    let mut keyed = KeyedTaggedVec::<Item, 4>::with_key(Key::from_seed(5));
    let mut dispatch = DispatchVec::<Item, 4>::new();
    let mut slab = TaggedSlab::<Item, 4>::new();
    let mut in_slab = Vec::new();
    for n in 0..9 {
        vec.push(Item(n), 1).unwrap();
        keyed.push(Item(n), 1).unwrap();
        dispatch.push(Item(n), 1, selector(), prophecy()).unwrap();
        in_slab.push(slab.insert(Item(n), 1).unwrap());
    }
    vec.get_mut(3).unwrap().0 = 30;
    for (n, in_slab) in in_slab.into_iter().enumerate() {
        let expected = if n == 3 { 30 } else { n as u64 };
        // SAFETY, for the four: the value is there and is not borrowed mutably.
        assert_eq!(unsafe { vec.handle(n).unwrap().as_ref() }.0, expected);
        assert_eq!(vec.get(n).unwrap().0, expected);
        let pointer = keyed.handle(n).unwrap().reveal(keyed.key()).unwrap();
        assert_eq!(unsafe { pointer.as_ref() }.0, n as u64);
        assert_eq!(unsafe { in_slab.tagged.as_ref() }.0, n as u64);
        assert_eq!(slab.get(in_slab).unwrap().0, n as u64);
    }
    for (n, handle) in dispatch.handles().enumerate() {
        assert_eq!(unsafe { handle.ptr.as_ref() }.0, n as u64);
    }
}
