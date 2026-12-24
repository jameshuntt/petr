//! What may cross threads, and that an [`AtomicTaggedWord`] orders what the caller asks for.

use core::cell::UnsafeCell;
use petr_core::{
    AtomicTaggedWord, Key, KeyedTaggedNonNull, SplitTaggedNonNull, TaggedNonNull, ValueWord,
};
use std::sync::atomic::Ordering;

const fn is_send<T: Send>() {}
const fn is_sync<T: Sync>() {}

const _: () = {
    is_send::<AtomicTaggedWord>();
    is_sync::<AtomicTaggedWord>();
    is_send::<Key<4>>();
    is_sync::<Key<4>>();
    is_send::<ValueWord>();
};

/// Compiles only if `$type` does not have `$bound`: with it, the call is ambiguous.
macro_rules! lacks {
    ($bound:ident: $($type:ty),*) => { $(const _: () = {
        trait Lacks<A> { fn here() {} }
        impl<T: ?Sized> Lacks<()> for T {}
        struct Has;
        impl<T: ?Sized + $bound> Lacks<Has> for T {}
        let _ = <$type as Lacks<_>>::here;
    };)* };
}

// They carry the pointer itself, and `clean` gives it out.
lacks!(Send: TaggedNonNull<u8, 3>, SplitTaggedNonNull<u8, 3>, KeyedTaggedNonNull<u8, 3>);
lacks!(Sync: TaggedNonNull<u8, 3>, SplitTaggedNonNull<u8, 3>, KeyedTaggedNonNull<u8, 3>);

struct Shared {
    word: AtomicTaggedWord,
    value: UnsafeCell<u64>,
}
impl Shared {
    /// By method, so that a closure borrows the whole and not the cell alone.
    fn value(&self) -> *mut u64 {
        self.value.get()
    }
}
// SAFETY: `value` is written before the release store of 1 and read after an acquire load of it.
unsafe impl Sync for Shared {}

/// Under Miri this is a data race if an ordering is weakened on its way through the wrapper.
#[test]
fn a_released_word_publishes_what_was_written_before_it() {
    for _ in 0..if cfg!(miri) { 3 } else { 200 } {
        let shared = Shared {
            word: AtomicTaggedWord::new(0),
            value: UnsafeCell::new(0),
        };
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // SAFETY: no reader looks before the store below.
                unsafe { *shared.value() = 42 };
                shared.word.store(1, Ordering::Release);
            });
            scope.spawn(|| {
                while shared.word.load(Ordering::Acquire) == 0 {
                    std::thread::yield_now();
                }
                // SAFETY: the load saw the store, so the write is done.
                assert_eq!(unsafe { *shared.value() }, 42);
            });
        });
    }
}

#[test]
fn exactly_one_exchange_of_many_wins() {
    let word = AtomicTaggedWord::new(8);
    let wins = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..=4)
            .map(|tag| {
                let word = &word;
                scope.spawn(move || {
                    let (new, order) = (8 | tag, Ordering::AcqRel);
                    match word.compare_exchange(8, new, order, Ordering::Acquire) {
                        Ok(before) => {
                            assert_eq!(before, 8);
                            Some(new)
                        }
                        Err(now) => {
                            assert_ne!(now, 8);
                            None
                        }
                    }
                })
            })
            .collect();
        let results = threads.into_iter().map(|thread| thread.join().unwrap());
        results.flatten().collect::<Vec<_>>()
    });
    assert_eq!(wins, [word.load(Ordering::Acquire)]);
}
