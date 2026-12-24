//! What a failure leaves behind: a destructor that panics while an arena is emptied, a request
//! for more than there can be, a page size of zero.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};

use petr_collections::{KeyedArena, KeyedArenaError, PagedEntryAction, PagedKeyedArena};
use petr_core::{Key, ProphecyBits, SelectorWord, TagError};

/// Counts how often one was dropped, and panics once if it is the unlucky one.
#[repr(align(16))]
struct Fragile<'a> {
    unlucky: bool,
    drops: &'a AtomicUsize,
}

impl Drop for Fragile<'_> {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
        if self.unlucky && !std::thread::panicking() {
            panic!("unlucky");
        }
    }
}

const SELECTOR: SelectorWord = SelectorWord::new(1, 2, 3);
const HINT: ProphecyBits = ProphecyBits::unpack(0);

/// For both arenas and all three ways to empty one: afterwards it is empty, every value was
/// dropped once, no old handle is good, and it can be used as if new.
macro_rules! emptied_by_a_panic {
    ($name:ident, $arena:ty, $empty:ident) => {
        #[test]
        fn $name() {
            for unlucky in 0..5 {
                let drops = AtomicUsize::new(0);
                let fragile = |unlucky| Fragile {
                    unlucky,
                    drops: &drops,
                };
                let mut arena = <$arena>::with_key(Key::from_seed(5));
                let mut old: Vec<_> = (0..6)
                    .map(|n| {
                        arena
                            .insert(fragile(n == unlucky), 1, SELECTOR, HINT)
                            .unwrap()
                    })
                    .collect();
                // A free slot, which must not be taken from a list that is out of date.
                drop(arena.remove(old.pop().unwrap()).unwrap());

                let result = catch_unwind(AssertUnwindSafe(|| arena.$empty()));
                assert!(result.is_err());
                assert_eq!(drops.load(Ordering::Relaxed), 6);
                assert_eq!((arena.len(), arena.free_len()), (0, 0));
                assert_eq!(arena.slot_capacity(), 0);
                assert!(arena.live_handles().is_empty());
                assert!(old.iter().all(|handle| !arena.contains(*handle)));

                let new: Vec<_> = (0..6)
                    .map(|_| arena.insert(fragile(false), 1, SELECTOR, HINT).unwrap())
                    .collect();
                assert_eq!(arena.live_handles(), new);
                assert!(old.iter().all(|handle| !arena.contains(*handle)));
                drop(arena);
                assert_eq!(drops.load(Ordering::Relaxed), 12);
            }
        }
    };
}

emptied_by_a_panic!(keyed_arena_clear, KeyedArena<Fragile<'_>, 4>, clear);
emptied_by_a_panic!(paged_arena_clear, PagedKeyedArena<Fragile<'_>, 4, 2>, clear);
emptied_by_a_panic!(
    paged_arena_reset,
    PagedKeyedArena<Fragile<'_>, 4, 2>,
    reset_retain_pages
);

/// An index has 32 bits. A reservation for more was a panic, or would have allocated without end.
#[test]
fn reserving_more_than_there_can_be_is_an_error() {
    let mut arena = PagedKeyedArena::<u64, 2, 4>::with_key(Key::from_seed(5));
    let handle = arena.insert(1, 0, SELECTOR, HINT).unwrap();
    let mut requests = vec![usize::MAX, usize::MAX - 1, usize::MAX / 2, usize::MAX / 64];
    if usize::BITS > 32 {
        requests.extend([1 << 32, 1 << 33, 1 << 40]);
    }
    for additional in requests {
        assert_eq!(
            arena.reserve_entries(additional),
            Err(KeyedArenaError::CapacityExceeded),
            "{additional}"
        );
        assert_eq!(arena.page_count(), 1);
    }
    assert_eq!(arena.get(handle), Ok(&1));
    arena.reserve_entries(0).unwrap();
    assert_eq!(arena.page_count(), 1);
    arena.reserve_entries(4).unwrap();
    assert_eq!(arena.page_count(), 2);
}

#[test]
#[should_panic = "PAGE_SIZE must be nonzero"]
fn a_page_of_nothing_is_refused_at_the_start() {
    let _ = PagedKeyedArena::<u64, 2, 0>::with_key(Key::from_seed(5));
}

#[test]
fn a_kernel_that_fails_keeps_what_was_done_before_it() {
    let mut arena = PagedKeyedArena::<u64, 2, 4>::with_key(Key::from_seed(5));
    let handles: Vec<_> = (0..4)
        .map(|n| arena.insert(n, 0, SELECTOR, HINT).unwrap())
        .collect();
    let page = arena.page_handle_at(0).unwrap();
    let result = arena.try_visit_page_mut::<KeyedArenaError, _>(page, |index, value, _, _| {
        *value += 10;
        Ok(match index {
            0 => PagedEntryAction::Transition {
                tag: 3,
                selector: SELECTOR,
                prophecy: HINT,
            },
            2 => PagedEntryAction::Transition {
                tag: 4,
                selector: SELECTOR,
                prophecy: HINT,
            },
            _ => PagedEntryAction::Preserve,
        })
    });
    assert_eq!(
        result,
        Err(TagError::TagTooLarge { tag: 4, mask: 3 }.into())
    );
    // The first has a new tag. The third was changed and keeps its handle. The last was not seen.
    assert!(!arena.contains(handles[0]));
    let first = arena.handle_at(0).unwrap();
    assert_eq!((first.tag(), arena.get(first)), (3, Ok(&10)));
    assert_eq!(arena.get(handles[1]), Ok(&11));
    assert_eq!(arena.get(handles[2]), Ok(&12));
    assert_eq!(arena.get(handles[3]), Ok(&3));
}

/// The value is lost if it cannot be inserted, and nothing else happens.
#[test]
fn a_tag_that_does_not_fit_changes_nothing() {
    let mut arena = KeyedArena::<u64, 2>::with_key(Key::from_seed(5));
    let handle = arena.insert(1, 3, SELECTOR, HINT).unwrap();
    let refused = TagError::TagTooLarge { tag: 4, mask: 3 };
    assert_eq!(
        arena.try_insert(2, 4, SELECTOR, HINT),
        Err(KeyedArenaError::Tag(refused.clone()))
    );
    assert_eq!(arena.set_tag(handle, 4), Err(KeyedArenaError::Tag(refused)));
    assert_eq!((arena.len(), arena.slot_capacity()), (1, 1));
    assert_eq!(arena.get(handle), Ok(&1));
}
