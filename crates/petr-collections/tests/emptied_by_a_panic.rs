//! A destructor that panics while an arena is emptied.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};

use petr_collections::{KeyedArena, PagedKeyedArena};
use petr_core::{Key, ProphecyBits, SelectorWord};

/// Counts how often one was dropped, and panics once if it is the unlucky one.
#[repr(align(16))]
struct Fragile<'a> {
    unlucky: bool,
    drops: &'a AtomicUsize,
}

// The handles of this line can be compared and printed only if the value can.
impl PartialEq for Fragile<'_> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl std::fmt::Debug for Fragile<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Fragile")
    }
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
