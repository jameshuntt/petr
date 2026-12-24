//! A reservation for more than there can be.

use petr_collections::{KeyedArenaError, PagedKeyedArena};
use petr_core::{Key, ProphecyBits, SelectorWord};

const SELECTOR: SelectorWord = SelectorWord::new(1, 2, 3);
const HINT: ProphecyBits = ProphecyBits::unpack(0);

/// An index has 32 bits. A reservation for more was a panic, or would have allocated without end.
#[test]
fn reserving_more_than_there_can_be_is_an_error() {
    let mut arena = PagedKeyedArena::<u64, 2, 4>::with_key(Key::from_seed(5));
    let handle = arena.insert(1, 0, SELECTOR, HINT).unwrap();
    let mut requests = vec![usize::MAX, usize::MAX - 1, usize::MAX / 2];
    if usize::BITS > 32 {
        requests.extend([1 << 32, 1 << 33, 1 << 40, usize::MAX / 64]);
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
