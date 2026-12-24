//! Pages of a `PagedKeyedArena`: which entries a visit shows, and where a handle says it is.

use std::num::NonZeroUsize;

use petr_collections::{
    KeyedArenaError, KeyedTaggedVec, PagedEntryAction, PagedKeyedArena, PagedKeyedArenaHandle,
};
use petr_core::{Key, ProphecyBits, SelectorWord};

type Arena = PagedKeyedArena<u64, 2, 3>;
type Handle = PagedKeyedArenaHandle<u64, 2, 3>;

fn selector(n: usize) -> SelectorWord {
    SelectorWord::new(1, 2, n as u8)
}

fn prophecy(n: usize) -> ProphecyBits {
    ProphecyBits::unpack((n % 80) as u8)
}

/// Ten entries on four pages of three, and of these some removed: all of page 1, one of page 2.
fn arena() -> (Arena, Vec<(usize, Handle)>) {
    let mut arena = Arena::new_randomized();
    let mut entries: Vec<_> = (0..10)
        .map(|n| {
            let value = 100 + n as u64;
            (
                n,
                arena
                    .insert(value, n % 4, selector(n), prophecy(n))
                    .unwrap(),
            )
        })
        .collect();
    for gone in [7, 5, 4, 3] {
        arena.remove(entries.remove(gone).1).unwrap();
    }
    (arena, entries)
}

#[test]
fn a_handle_says_its_page_and_its_slot() {
    let (arena, entries) = arena();
    assert_eq!((arena.page_size(), arena.page_count()), (3, 4));
    for (n, handle) in entries {
        assert_eq!((handle.page_index(), handle.slot_index()), (n / 3, n % 3));
        assert_eq!(handle.selector(), selector(n));
        assert_eq!(handle.prophecy(), prophecy(n));
        assert_eq!(handle.tag(), n % 4);
    }
    for page in 0..4 {
        assert_eq!(arena.page_handle_at(page).unwrap().page_index(), page);
    }
    assert_eq!(arena.page_handle_at(4), None);
}

#[test]
fn a_visit_shows_each_entry_of_the_page_with_its_index() {
    let (mut arena, entries) = arena();
    let pages = arena.live_page_handles();
    let numbers: Vec<_> = pages.iter().map(|page| page.page_index()).collect();
    assert_eq!(numbers, [0, 2, 3], "page 1 is empty");
    let mut scratch = vec![pages[0]; 9];
    arena.collect_live_page_handles(&mut scratch);
    assert_eq!(scratch, pages);

    let mut seen = Vec::new();
    for page in &pages {
        let visit = arena.try_visit_page::<KeyedArenaError, _>(*page, |index, value, s, p| {
            seen.push((index, *value, s, p));
            Ok(())
        });
        visit.unwrap();
    }
    let expected: Vec<_> = entries
        .iter()
        .map(|(n, _)| (*n, 100 + *n as u64, selector(*n), prophecy(*n)))
        .collect();
    assert_eq!(seen, expected);

    seen.clear();
    for page in &pages {
        let visit = arena.try_visit_page_mut::<KeyedArenaError, _>(*page, |index, value, s, p| {
            seen.push((index, *value, s, p));
            *value += 1000;
            Ok(PagedEntryAction::Preserve)
        });
        visit.unwrap();
    }
    assert_eq!(seen, expected);
    for (n, handle) in entries {
        assert_eq!(arena.get(handle), Ok(&(1100 + n as u64)));
    }
}

#[test]
fn a_handle_with_one_part_changed_is_refused_for_that_part() {
    let (arena, entries) = arena();
    let index = 0;
    let handle = entries[index].1;
    let other = |word: NonZeroUsize| NonZeroUsize::new(word.get() ^ 0x100).unwrap();
    let index = index as u32;
    assert_eq!(
        arena.get(handle.with_generation(77)),
        Err(KeyedArenaError::StaleGeneration {
            index,
            handle_generation: 77,
            live_generation: 1
        })
    );
    assert_eq!(
        arena.get(handle.with_check_word(other(handle.check_word()))),
        Err(KeyedArenaError::CheckMismatch { index })
    );
    assert_eq!(
        arena.get(handle.with_selector(selector(99))),
        Err(KeyedArenaError::SelectorMismatch { index })
    );
    assert_eq!(
        arena.get(handle.with_prophecy(prophecy(33))),
        Err(KeyedArenaError::ProphecyMismatch { index })
    );
    assert_eq!(arena.get(handle), Ok(&100));

    let page = arena.page_handle_at(2).unwrap();
    assert_eq!(arena.validate_page_handle(page), Ok(2));
    assert_eq!(
        arena.validate_page_handle(page.with_generation(77)),
        Err(KeyedArenaError::StaleGeneration {
            index: 2,
            handle_generation: 77,
            live_generation: 3
        })
    );
    assert_eq!(
        arena.validate_page_handle(page.with_check_word(other(page.check_word()))),
        Err(KeyedArenaError::CheckMismatch { index: 2 })
    );
}

/// The key of a new arena is its own.
#[test]
fn two_new_arenas_have_different_keys() {
    let keys = [0; 3].map(|_| Arena::new_randomized().key());
    assert!(keys[0] != keys[1] || keys[1] != keys[2]);
}

#[test]
fn a_keyed_vector_is_empty_until_something_is_pushed() {
    let mut vec = KeyedTaggedVec::<u64, 2>::with_key(Key::from_seed(1));
    assert!(vec.is_empty());
    vec.push(1, 0).unwrap();
    assert!(!vec.is_empty());
}
