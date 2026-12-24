//! Handles that were damaged, that come from elsewhere, or whose value has no traits, and the
//! pointers inside the handles of the tagged vectors. The pointer tests are for Miri: without it
//! they pass whatever the pointers are worth.

use std::collections::HashSet;

use petr_collections::{
    ArenaEngine, DispatchVec, EncodedArenaHandle, KeyedArena, KeyedArenaError, KeyedArenaHandle,
    KeyedTaggedVec, PagedKeyedArena, PagedKeyedArenaHandle, TaggedSlab, TaggedVec,
};
use petr_core::{Key, PortHint, ProphecyBits, SelectorWord, TagError};
use petr_dispatch::OperationTable;

#[repr(align(16))]
#[derive(Debug, PartialEq)]
struct Item(u64);

/// Nothing is derived for it.
#[repr(align(16))]
struct Plain;

fn selector() -> SelectorWord {
    SelectorWord::new(1, 2, 3)
}

fn prophecy() -> ProphecyBits {
    ProphecyBits::unpack(0)
}

/// Every single damaged bit of an encoded handle, except in the copy of the tag, which is said
/// to be for logs only.
#[test]
fn a_damaged_bit_is_refused_wherever_it_is() {
    let table = OperationTable::new();
    let mut engine = ArenaEngine::<Item, 4>::with_key_and_table(Key::from_seed(5), table);
    for lane in [PortHint::Integer, PortHint::Dispatch] {
        let prophecy = ProphecyBits {
            port_hint: lane,
            ..prophecy()
        };
        let handle = engine.insert(Item(1), 9, selector(), prophecy).unwrap();
        let good = engine.encode_handle(handle).unwrap();
        assert_eq!(engine.decode_handle(good), Ok(handle));

        let mut damaged = Vec::new();
        for bit in 0..32 {
            damaged.push(EncodedArenaHandle {
                index: good.index ^ (1 << bit),
                ..good
            });
            damaged.push(EncodedArenaHandle {
                generation: good.generation ^ (1 << bit),
                ..good
            });
        }
        for bit in 0..usize::BITS {
            damaged.push(EncodedArenaHandle {
                check: good.check ^ (1 << bit),
                ..good
            });
        }
        for bit in 0..16 {
            damaged.push(EncodedArenaHandle {
                selector: good.selector ^ (1 << bit),
                ..good
            });
        }
        // All of them, because several bytes are read as the same bits.
        for byte in (0..=u8::MAX).filter(|byte| *byte != good.prophecy) {
            damaged.push(EncodedArenaHandle {
                prophecy: byte,
                ..good
            });
        }
        damaged.push(EncodedArenaHandle { check: 0, ..good });
        for bad in damaged {
            assert!(engine.decode_handle(bad).is_err(), "{bad:?} for {good:?}");
        }
        let relabelled = EncodedArenaHandle { tag: 1, ..good };
        assert_eq!(engine.decode_handle(relabelled), Ok(handle));
    }
}

#[test]
fn each_part_of_a_handle_has_its_own_refusal() {
    let mut arena = KeyedArena::<Item, 4>::with_key(Key::from_seed(5));
    let gone = arena.insert(Item(0), 0, selector(), prophecy()).unwrap();
    let handle = arena.insert(Item(1), 9, selector(), prophecy()).unwrap();
    arena.remove(gone).unwrap();
    let encoded = EncodedArenaHandle::from(handle);
    let error = |encoded: EncodedArenaHandle| arena.get(encoded.to_handle().unwrap()).unwrap_err();
    assert_eq!(
        error(EncodedArenaHandle {
            index: 2,
            ..encoded
        }),
        KeyedArenaError::BadIndex { index: 2 }
    );
    assert_eq!(arena.get(gone), Err(KeyedArenaError::Vacant { index: 0 }));
    assert_eq!(
        error(EncodedArenaHandle {
            generation: 77,
            ..encoded
        }),
        KeyedArenaError::StaleGeneration {
            index: 1,
            handle_generation: 77,
            live_generation: 2
        }
    );
    assert_eq!(
        error(EncodedArenaHandle {
            check: encoded.check ^ 1,
            ..encoded
        }),
        KeyedArenaError::CheckMismatch { index: 1 }
    );
    assert_eq!(
        error(EncodedArenaHandle {
            selector: 0,
            ..encoded
        }),
        KeyedArenaError::SelectorMismatch { index: 1 }
    );
    assert_eq!(
        error(EncodedArenaHandle {
            prophecy: 1,
            ..encoded
        }),
        KeyedArenaError::ProphecyMismatch { index: 1 }
    );
}

#[test]
fn arenas_that_live_together_refuse_each_others_handles() {
    // The same key and the same history, so only the address tells the two apart.
    let key = Key::from_seed(5);
    let (mut a, mut b) = (KeyedArena::with_key(key), KeyedArena::with_key(key));
    let (mut c, mut d) = (
        PagedKeyedArena::<Item, 4, 2>::with_key(key),
        PagedKeyedArena::<Item, 4, 2>::with_key(key),
    );
    for round in 0..9 {
        let from_a: KeyedArenaHandle<Item, 4> =
            a.insert(Item(round), 1, selector(), prophecy()).unwrap();
        let from_b = b.insert(Item(round), 1, selector(), prophecy()).unwrap();
        assert_eq!(from_a.index(), from_b.index());
        assert_eq!(from_a.generation(), from_b.generation());
        let refused = Err(KeyedArenaError::CheckMismatch {
            index: from_a.index(),
        });
        assert_eq!(a.remove(from_b), refused);
        assert_eq!(b.remove(from_a), refused);

        let from_c = c.insert(Item(round), 1, selector(), prophecy()).unwrap();
        let from_d = d.insert(Item(round), 1, selector(), prophecy()).unwrap();
        assert_eq!(c.remove(from_d), refused);
        assert_eq!(d.remove(from_c), refused);
        assert!(a.contains(from_a) && b.contains(from_b));
        assert!(c.contains(from_c) && d.contains(from_d));
    }
}

/// A handle is an index and some numbers. What the value can do has nothing to do with it.
#[test]
fn a_handle_can_be_compared_printed_and_hashed_whatever_the_value_is() {
    let mut arena = KeyedArena::<Plain, 4>::with_key(Key::from_seed(5));
    let a = arena.insert(Plain, 1, selector(), prophecy()).unwrap();
    let b = arena.insert(Plain, 1, selector(), prophecy()).unwrap();
    assert_eq!(a, a);
    assert_ne!(a, b);
    assert!(format!("{a:?}").starts_with("KeyedArenaHandle"));
    assert_eq!(HashSet::from([a, b, a]).len(), 2);

    let mut paged = PagedKeyedArena::<Plain, 4, 2>::with_key(Key::from_seed(5));
    let a: PagedKeyedArenaHandle<Plain, 4, 2> =
        paged.insert(Plain, 1, selector(), prophecy()).unwrap();
    let page = paged.page_handle_at(0).unwrap();
    assert_eq!(HashSet::from([a, a]).len(), 1);
    assert_eq!(HashSet::from([page, page]).len(), 1);
    assert!(format!("{a:?} {page:?}").contains("PagedKeyedArenaPageHandle"));

    let mut slab = TaggedSlab::<Plain, 4>::new();
    let handle = slab.insert(Plain, 1).unwrap();
    assert!(format!("{handle:?}").starts_with("SlabHandle"));
    let encoded = EncodedArenaHandle::from(b);
    assert_eq!(HashSet::from([encoded, encoded]).len(), 1);
}

const fn is_send_and_sync<T: Send + Sync>() {}
const _: () = {
    is_send_and_sync::<KeyedArena<u64, 3>>();
    is_send_and_sync::<PagedKeyedArena<u64, 3, 4>>();
    is_send_and_sync::<ArenaEngine<u64, 3>>();
    is_send_and_sync::<TaggedSlab<u64, 3>>();
    // A handle carries no value, so it may go where the value may not.
    is_send_and_sync::<KeyedArenaHandle<std::rc::Rc<u8>, 3>>();
    is_send_and_sync::<PagedKeyedArenaHandle<std::rc::Rc<u8>, 3, 4>>();
};

/// Compiles only if `$type` is not `Send`: if it is, the call is ambiguous.
macro_rules! not_send {
    ($($type:ty),*) => { $(const _: () = {
        trait NotSend<A> { fn here() {} }
        impl<T: ?Sized> NotSend<()> for T {}
        struct Send_;
        impl<T: ?Sized + Send> NotSend<Send_> for T {}
        let _ = <$type as NotSend<_>>::here;
    };)* };
}
not_send!(
    KeyedArena<std::rc::Rc<u8>, 3>,
    PagedKeyedArena<std::rc::Rc<u8>, 3, 4>,
    TaggedSlab<std::rc::Rc<u8>, 3>,
    petr_collections::SlabHandle<u64, 3>,
    TaggedVec<u64, 3>
);

#[test]
fn an_arena_can_be_given_to_another_thread() {
    let mut arena = KeyedArena::<Item, 4>::new_randomized();
    let handle = arena.insert(Item(1), 1, selector(), prophecy()).unwrap();
    let (mut arena, handle) = std::thread::spawn(move || {
        arena.get_mut(handle).unwrap().0 = 2;
        (arena, handle)
    })
    .join()
    .unwrap();
    assert_eq!(arena.remove(handle), Ok(Item(2)));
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

/// Four low bits need a value that is aligned to 16. In a page some slots may be, by accident
/// of their place, and others not. Those that are not are passed over.
#[test]
fn a_value_that_is_not_aligned_for_the_tag_finds_a_slot_that_is_or_is_refused() {
    let mut arena = PagedKeyedArena::<u64, 4, 8>::with_key(Key::from_seed(5));
    let mut handles = Vec::new();
    let mut refused = None;
    for _ in 0..20 {
        match arena.insert(1, 0, selector(), prophecy()) {
            Ok(handle) => handles.push(handle),
            Err(error) => {
                refused = Some(error);
                break;
            }
        }
    }
    match refused {
        // No slot of a page is aligned: the first insertion says so.
        Some(error) => {
            assert!(matches!(
                error,
                KeyedArenaError::Tag(TagError::Misaligned { align: 16, .. })
            ));
            assert!(handles.is_empty());
        }
        // Some are: every value found one.
        None => assert_eq!(handles.len(), 20),
    }
    assert_eq!(arena.len(), handles.len());
    assert_eq!(arena.live_handles(), handles);
    for handle in handles {
        assert_eq!(arena.remove(handle), Ok(1));
    }
    assert!(arena.is_empty());
}
