//! Handles attacked through the public interface: every change of one bit, handles of earlier
//! occupants, destructors and visitors that panic, slots that refuse a value.
//!
//! A test whose name begins with `condition_` shows something that is accepted, and that the
//! documentation says is.

use core::num::NonZeroUsize;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use petr_collections::{
    KeyedArena, KeyedArenaError, KeyedArenaHandle, PagedEntryAction, PagedKeyedArena,
    PagedKeyedArenaHandle, SlabHandle, TaggedSlab,
};
use petr_core::{Key, ProphecyBits, SelectorWord, TagError, TaggedNonNull};

fn sel() -> SelectorWord {
    SelectorWord::new(1, 2, 3)
}

/// The word with these bits. This line has no `SelectorWord::from_raw`.
fn selector_from_raw(raw: u16) -> SelectorWord {
    SelectorWord::new((raw >> 12) as u8, ((raw >> 8) & 0x0F) as u8, raw as u8)
}

fn pro() -> ProphecyBits {
    ProphecyBits::unpack(0)
}

/// Aligned for four low bits wherever it is put.
#[derive(Debug, PartialEq, Clone, Copy)]
#[repr(align(16))]
struct V(u64);

/// No size: every box of it has one address, so every check word of an arena is the same.
#[derive(Debug, PartialEq, Clone, Copy)]
#[repr(align(16))]
struct Z;

/// Counts its drops, and panics in the drop that it is told to.
#[repr(align(16))]
struct Counted {
    drops: Rc<Cell<usize>>,
    panic_in_drop: bool,
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
        if self.panic_in_drop {
            panic!("destructor of a value");
        }
    }
}

fn counted(drops: &Rc<Cell<usize>>, panic_in_drop: bool) -> Counted {
    Counted {
        drops: Rc::clone(drops),
        panic_in_drop,
    }
}

// ---------------------------------------------------------------- KeyedArena

/// Each field of a handle, changed by itself in every way of one bit, is refused.
#[test]
fn keyed_arena_refuses_every_one_bit_change_of_a_handle() {
    let mut arena = KeyedArena::<V, 4>::with_key(Key::from_seed(7));
    let handles: Vec<_> = (0..3)
        .map(|n| arena.insert(V(n), 5, sel(), pro()).unwrap())
        .collect();
    for (slot, handle) in handles.iter().copied().enumerate() {
        assert_eq!(arena.get(handle), Ok(&V(slot as u64)));
        for bit in 0..32 {
            let forged = handle.with_generation(handle.generation() ^ (1 << bit));
            assert!(arena.get(forged).is_err(), "generation bit {bit}");
            let forged = KeyedArenaHandle::<V, 4>::from_validation_parts(
                handle.index() ^ (1 << bit),
                handle.generation(),
                handle.check_word(),
                handle.selector(),
                handle.prophecy(),
            );
            assert!(arena.get(forged).is_err(), "index bit {bit}");
        }
        for bit in 0..usize::BITS {
            if let Some(check) = NonZeroUsize::new(handle.check_word().get() ^ (1 << bit)) {
                assert!(
                    arena.get(handle.with_check_word(check)).is_err(),
                    "check bit {bit}"
                );
            }
        }
        for bit in 0..16 {
            let other = selector_from_raw(handle.selector().raw() ^ (1 << bit));
            assert!(
                arena.get(handle.with_selector(other)).is_err(),
                "selector bit {bit}"
            );
        }
        for byte in 0..=255u8 {
            let other = ProphecyBits::unpack(byte);
            if other != handle.prophecy() {
                assert!(arena.get(handle.with_prophecy(other)).is_err());
            }
        }
        // The handle of another slot, moved to this index.
        for other in handles.iter().copied().filter(|other| *other != handle) {
            let moved = KeyedArenaHandle::<V, 4>::from_validation_parts(
                handle.index(),
                other.generation(),
                other.check_word(),
                other.selector(),
                other.prophecy(),
            );
            assert!(arena.get(moved).is_err());
        }
    }
    // Nothing was changed by the attempts.
    assert_eq!(arena.live_handles(), handles);
}

/// A handle rebuilt from the parts of a live one is that handle: the parts are all there is.
#[test]
fn condition_a_handle_is_its_parts() {
    let mut arena = KeyedArena::<V, 4>::with_key(Key::from_seed(7));
    let handle = arena.insert(V(9), 1, sel(), pro()).unwrap();
    let rebuilt = KeyedArenaHandle::<V, 4>::from_validation_parts(
        handle.index(),
        handle.generation(),
        handle.check_word(),
        handle.selector(),
        handle.prophecy(),
    );
    assert_eq!(rebuilt, handle);
    assert_eq!(arena.get(rebuilt), Ok(&V(9)));
}

/// With a value that has no size, address and check word never change: only index and
/// generation tell the occupants of a slot apart. No handle of an earlier occupant is accepted,
/// over removals, refreshes, tag round trips and `clear`.
#[test]
fn keyed_arena_never_accepts_an_earlier_occupant() {
    let mut arena = KeyedArena::<Z, 4>::with_key(Key::from_seed(11));
    let mut dead: Vec<KeyedArenaHandle<Z, 4>> = Vec::new();
    let mut live: Vec<KeyedArenaHandle<Z, 4>> = Vec::new();
    let mut random = 0x9E37_79B9_7F4A_7C15u64;
    for step in 0..if cfg!(miri) { 120 } else { 1500 } {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let pick = (random >> 16) as usize % live.len().max(1);
        match random % 10 {
            0..=3 => live.push(arena.insert(Z, 3, sel(), pro()).unwrap()),
            4..=6 if !live.is_empty() => {
                let handle = live.swap_remove(pick);
                arena.remove(handle).unwrap();
                dead.push(handle);
            }
            7 if !live.is_empty() => {
                let fresh = arena.refresh_generation(live[pick]).unwrap();
                dead.push(live[pick]);
                live[pick] = fresh;
            }
            8 if !live.is_empty() => {
                // Away from the tag and back: the documentation says the first handle is good
                // again, because the entry is the same.
                let first = live[pick];
                let other = arena.set_tag(first, 4).unwrap();
                assert!(!arena.contains(first));
                let back = arena.set_tag(other, 3).unwrap();
                assert_eq!(back, first);
            }
            9 if random & 0xF00 == 0 => {
                arena.clear();
                dead.append(&mut live);
            }
            _ => {}
        }
        assert_eq!(arena.len(), live.len(), "step {step}");
        for handle in &live {
            assert!(arena.contains(*handle), "step {step}: live {handle:?}");
        }
        for handle in &dead {
            assert!(!arena.contains(*handle), "step {step}: dead {handle:?}");
            assert!(arena.get(*handle).is_err());
        }
        // No pair of index and generation was handed out twice.
        let mut pairs: Vec<_> = dead
            .iter()
            .chain(&live)
            .map(|h| (h.index(), h.generation()))
            .collect();
        pairs.sort_unstable();
        let before = pairs.len();
        pairs.dedup();
        assert_eq!(pairs.len(), before, "step {step}: a pair twice");
    }
}

/// Documented in the crate documentation: two arenas with one key accept each other's handles
/// when the address is the same. With a value without a size it always is.
#[test]
fn condition_two_arenas_with_one_key_and_one_address_share_handles() {
    let mut a = KeyedArena::<Z, 4>::with_key(Key::from_seed(5));
    let mut b = KeyedArena::<Z, 4>::with_key(Key::from_seed(5));
    let from_a = a.insert(Z, 1, sel(), pro()).unwrap();
    let from_b = b.insert(Z, 1, sel(), pro()).unwrap();
    assert_eq!(from_a, from_b);
    assert!(b.contains(from_a));
    // Another key, and it is refused.
    let mut c = KeyedArena::<Z, 4>::with_key(Key::from_seed(6));
    c.insert(Z, 1, sel(), pro()).unwrap();
    assert!(!c.contains(from_a));
    // With a size and both alive, the addresses differ and it is refused with one key too.
    let mut d = KeyedArena::<V, 4>::with_key(Key::from_seed(5));
    let mut e = KeyedArena::<V, 4>::with_key(Key::from_seed(5));
    let from_d = d.insert(V(1), 1, sel(), pro()).unwrap();
    e.insert(V(1), 1, sel(), pro()).unwrap();
    assert!(!e.contains(from_d));
}

/// A destructor that panics in `clear`: every value is dropped once, the arena is empty, every
/// old handle is refused, and the arena takes values again.
#[test]
fn keyed_arena_clear_with_a_panicking_destructor() {
    let drops = Rc::new(Cell::new(0));
    let mut arena = KeyedArena::<Counted, 4>::with_key(Key::from_seed(3));
    let handles: Vec<_> = (0..5)
        .map(|n| {
            arena
                .insert(counted(&drops, n == 2), 0, sel(), pro())
                .unwrap()
        })
        .collect();
    let result = catch_unwind(AssertUnwindSafe(|| arena.clear()));
    assert!(result.is_err());
    assert_eq!(drops.get(), 5, "every value dropped once");
    assert_eq!(
        (arena.len(), arena.slot_capacity(), arena.free_len()),
        (0, 0, 0)
    );
    for handle in &handles {
        assert!(!arena.contains(*handle));
    }
    let again = arena
        .insert(counted(&drops, false), 0, sel(), pro())
        .unwrap();
    assert!(arena.contains(again));
    assert!(
        handles
            .iter()
            .all(|old| old.generation() != again.generation())
    );
    drop(arena);
    assert_eq!(drops.get(), 6);
}

/// What `remove` gives back is not dropped by the arena, and a second removal is refused.
#[test]
fn keyed_arena_remove_gives_the_value_once() {
    let drops = Rc::new(Cell::new(0));
    let mut arena = KeyedArena::<Counted, 4>::with_key(Key::from_seed(3));
    let handle = arena
        .insert(counted(&drops, false), 0, sel(), pro())
        .unwrap();
    let value = arena.remove(handle).unwrap();
    assert_eq!(drops.get(), 0);
    assert!(matches!(
        arena.remove(handle),
        Err(KeyedArenaError::Vacant { .. })
    ));
    drop(value);
    drop(arena);
    assert_eq!(drops.get(), 1);
}

// ---------------------------------------------------------------- PagedKeyedArena

type Paged = PagedKeyedArena<V, 4, 4>;
type PagedHandle = PagedKeyedArenaHandle<V, 4, 4>;

#[test]
fn paged_arena_refuses_every_one_bit_change_of_a_handle() {
    let mut arena = Paged::with_key(Key::from_seed(7));
    let handles: Vec<PagedHandle> = (0..6)
        .map(|n| arena.insert(V(n), 5, sel(), pro()).unwrap())
        .collect();
    for (slot, handle) in handles.iter().copied().enumerate() {
        assert_eq!(arena.get(handle), Ok(&V(slot as u64)));
        for bit in 0..32 {
            let forged = handle.with_generation(handle.generation() ^ (1 << bit));
            assert!(arena.get(forged).is_err());
            let forged = PagedHandle::from_validation_parts(
                handle.index() ^ (1 << bit),
                handle.generation(),
                handle.check_word(),
                handle.selector(),
                handle.prophecy(),
            );
            assert!(arena.get(forged).is_err());
        }
        for bit in 0..usize::BITS {
            if let Some(check) = NonZeroUsize::new(handle.check_word().get() ^ (1 << bit)) {
                assert!(arena.get(handle.with_check_word(check)).is_err());
            }
        }
        for bit in 0..16 {
            let other = selector_from_raw(handle.selector().raw() ^ (1 << bit));
            assert!(arena.get(handle.with_selector(other)).is_err());
        }
    }
    for page in arena.live_page_handles() {
        assert!(arena.validate_page_handle(page).is_ok());
        for bit in 0..32 {
            let forged = page.with_generation(page.generation() ^ (1 << bit));
            assert!(arena.validate_page_handle(forged).is_err());
        }
        for bit in 0..usize::BITS {
            if let Some(check) = NonZeroUsize::new(page.check_word().get() ^ (1 << bit)) {
                assert!(
                    arena
                        .validate_page_handle(page.with_check_word(check))
                        .is_err()
                );
            }
        }
    }
    assert_eq!(arena.live_handles(), handles);
}

/// A retained page keeps its address, so after a reset the check word of a slot is the one it
/// had. Only the generation is new. No handle from before a reset, and no page handle, is
/// accepted after it.
#[test]
fn paged_arena_never_accepts_a_handle_from_before_a_reset() {
    let mut arena = Paged::with_key(Key::from_seed(13));
    let mut dead: Vec<PagedHandle> = Vec::new();
    let mut dead_pages = Vec::new();
    // The handles of the round before, if that round ended with a reset that kept the pages.
    let mut kept: Vec<PagedHandle> = Vec::new();
    for round in 0..if cfg!(miri) { 6 } else { 200 } {
        let live: Vec<PagedHandle> = (0..9)
            .map(|n| arena.insert(V(n), 2, sel(), pro()).unwrap())
            .collect();
        let pages = arena.live_page_handles();
        assert_eq!(pages.len(), 3);
        for old in &dead {
            assert!(!arena.contains(*old), "round {round}: {old:?}");
        }
        // The check words did come back: the generation alone refuses the old handles.
        for old in &kept {
            let now = live[old.index() as usize];
            assert_eq!(now.check_word(), old.check_word(), "round {round}");
            assert_ne!(now.generation(), old.generation(), "round {round}");
        }
        for old in &dead_pages {
            assert!(arena.validate_page_handle(*old).is_err(), "round {round}");
        }
        dead.extend(&live);
        dead_pages.extend(pages);
        if round % 3 == 2 {
            arena.clear();
            kept.clear();
        } else {
            arena.reset_retain_pages();
            kept = live;
        }
        assert_eq!(arena.len(), 0);
        if dead.len() > 90 {
            dead.drain(..45);
        }
        if dead_pages.len() > 30 {
            dead_pages.drain(..15);
        }
    }
}

#[test]
fn paged_arena_reset_and_clear_with_a_panicking_destructor() {
    for clear in [false, true] {
        let drops = Rc::new(Cell::new(0));
        let mut arena = PagedKeyedArena::<Counted, 4, 4>::with_key(Key::from_seed(3));
        let handles: Vec<_> = (0..10)
            .map(|n| {
                arena
                    .insert(counted(&drops, n == 4), 0, sel(), pro())
                    .unwrap()
            })
            .collect();
        let pages = arena.live_page_handles();
        let result = catch_unwind(AssertUnwindSafe(|| {
            if clear {
                arena.clear()
            } else {
                arena.reset_retain_pages()
            }
        }));
        assert!(result.is_err());
        assert_eq!(drops.get(), 10, "clear={clear}: every value dropped once");
        assert_eq!(
            (arena.len(), arena.slot_capacity(), arena.free_len()),
            (0, 0, 0)
        );
        assert!(arena.live_page_handles().is_empty());
        for handle in &handles {
            assert!(!arena.contains(*handle));
        }
        for page in &pages {
            assert!(arena.validate_page_handle(*page).is_err());
        }
        let again = arena
            .insert(counted(&drops, false), 0, sel(), pro())
            .unwrap();
        assert_eq!(again.index(), 0);
        assert!(arena.contains(again));
        drop(arena);
        assert_eq!(drops.get(), 11);
    }
}

/// A visitor that panics in the middle of a page: the arena is as the visitor left it, every
/// count is right, and the entries it changed before have the handles the changes give.
#[test]
fn paged_arena_visitor_that_panics_leaves_a_whole_arena() {
    let mut arena = Paged::with_key(Key::from_seed(21));
    let handles: Vec<PagedHandle> = (0..4)
        .map(|n| arena.insert(V(n), 1, sel(), pro()).unwrap())
        .collect();
    let page = arena.page_handle_at(0).unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        arena.try_visit_page_mut::<KeyedArenaError, _>(page, |index, value, _, prophecy| {
            if index == 2 {
                panic!("visitor");
            }
            value.0 += 100;
            Ok(PagedEntryAction::Transition {
                tag: 2,
                selector: SelectorWord::new(4, 4, 4),
                prophecy,
            })
        })
    }));
    assert!(result.is_err());
    assert_eq!(arena.len(), 4);
    // The two before the panic went through their transition: old handle refused, new one good.
    for (index, old) in handles[..2].iter().enumerate() {
        assert!(!arena.contains(*old));
        let now = arena.handle_at(index).unwrap();
        assert_eq!((now.tag(), now.selector()), (2, SelectorWord::new(4, 4, 4)));
        assert_eq!(now.generation(), old.generation());
        assert_eq!(arena.get(now), Ok(&V(index as u64 + 100)));
    }
    // The two from the panic on are untouched.
    for (index, kept) in handles.iter().enumerate().skip(2) {
        assert_eq!(arena.get(*kept), Ok(&V(index as u64)));
    }
    // The page handle is not spent by a visit.
    assert!(arena.validate_page_handle(page).is_ok());
    // A tag that does not fit ends the visit with an error and changes nothing at that entry.
    let result =
        arena.try_visit_page_mut::<KeyedArenaError, _>(page, |_, _, selector, prophecy| {
            Ok(PagedEntryAction::Transition {
                tag: 16,
                selector,
                prophecy,
            })
        });
    assert!(matches!(
        result,
        Err(KeyedArenaError::Tag(TagError::TagTooLarge { .. }))
    ));
    assert!(arena.contains(arena.handle_at(0).unwrap()));
}

/// What the documentation leads a caller to expect: where one slot takes the value, the slots
/// like it take it too, so 32 values find 32 places.
#[test]
fn paged_arena_goes_on_after_a_slot_that_refuses() {
    let mut arena = PagedKeyedArena::<u32, 4, 8>::with_key(Key::from_seed(1));
    let handles: Vec<_> = (0..32u32)
        .map(|n| arena.insert(n, 0, sel(), pro()).ok())
        .collect();
    let taken = handles.iter().flatten().count();
    let shape: String = handles
        .iter()
        .map(|handle| if handle.is_some() { '+' } else { '-' })
        .collect();
    println!("32 insertions of u32 with four low bits: {shape}");
    // Which slots of a page are aligned to 16, from an arena of the same pages without low bits.
    let mut plain = PagedKeyedArena::<u32, 0, 8>::with_key(Key::from_seed(1));
    let aligned: Vec<bool> = (0..8)
        .map(|n| {
            let handle = plain.insert(n, 0, sel(), pro()).unwrap();
            (plain.get(handle).unwrap() as *const u32 as usize).is_multiple_of(16)
        })
        .collect();
    println!("slots of a page that are aligned to 16: {aligned:?}");
    if !aligned.contains(&true) {
        println!("not shown: with this layout no slot of u32 is aligned to 16");
        assert_eq!(taken, 0);
        return;
    }
    assert_eq!(taken, 32, "the arena stopped: {shape}");
    assert_eq!(arena.len(), 32);
    for (n, handle) in handles.iter().flatten().enumerate() {
        assert_eq!(arena.get(*handle), Ok(&(n as u32)));
    }
    // Every slot that was passed over is vacant, and no handle points at it.
    assert_eq!(arena.live_handles().len(), 32);
}

thread_local! {
    static SMALL_DROPS: Cell<usize> = const { Cell::new(0) };
}

/// Four bytes aligned to four, like a `u32`, with a destructor that can panic.
struct Small(u32);

impl Drop for Small {
    fn drop(&mut self) {
        SMALL_DROPS.with(|drops| drops.set(drops.get() + 1));
        if self.0 == u32::MAX {
            panic!("destructor of a refused value");
        }
    }
}

/// A value that a slot refuses is dropped by the arena, once. If its destructor panics there,
/// the arena has the entries and the counts it had.
#[test]
fn paged_arena_refusal_drops_the_value_once_also_when_its_destructor_panics() {
    let mut arena = PagedKeyedArena::<Small, 4, 8>::with_key(Key::from_seed(1));
    let (mut taken, mut refused) = (0usize, 0usize);
    for n in 0..12u32 {
        let before = SMALL_DROPS.with(Cell::get);
        let panicking = n % 2 == 1;
        let value = if panicking { u32::MAX } else { n };
        let result = catch_unwind(AssertUnwindSafe(|| {
            arena.insert(Small(value), 0, sel(), pro())
        }));
        let dropped = SMALL_DROPS.with(Cell::get) - before;
        match result {
            Ok(Ok(handle)) => {
                taken += 1;
                assert_eq!(dropped, 0);
                assert!(arena.contains(handle));
            }
            Ok(Err(error)) => {
                refused += 1;
                assert!(!panicking, "{error}");
                assert_eq!(dropped, 1);
            }
            Err(_) => {
                refused += 1;
                assert!(panicking);
                assert_eq!(dropped, 1);
            }
        }
        assert_eq!(arena.len(), taken);
        assert_eq!(arena.live_handles().len(), taken);
    }
    println!("Small: {taken} taken, {refused} refused");
    // Two destructors that panic while the arena is dropped would end the process.
    for handle in arena.live_handles() {
        arena.get_mut(handle).unwrap().0 = 0;
    }
    let before = SMALL_DROPS.with(Cell::get);
    drop(arena);
    assert_eq!(SMALL_DROPS.with(Cell::get) - before, taken);
}

// ---------------------------------------------------------------- TaggedSlab

/// The slab compares index and generation, as it says. An old handle is refused after its slot
/// was used again, whatever pointer it carries.
#[test]
fn slab_refuses_old_handles_and_ignores_the_pointer() {
    let mut slab = TaggedSlab::<u64, 2>::new();
    let mut dead = Vec::new();
    let mut live = Vec::new();
    let mut random = 0xD1B5_4A32_D192_ED03u64;
    for _ in 0..if cfg!(miri) { 150 } else { 3000 } {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let pick = (random >> 16) as usize % live.len().max(1);
        if !random.is_multiple_of(3) || live.is_empty() {
            let handle = slab.insert(random, (random % 4) as usize).unwrap();
            live.push((handle, random));
        } else {
            let (handle, value) = live.swap_remove(pick);
            assert_eq!(slab.remove(handle), Some(value));
            assert_eq!(slab.remove(handle), None);
            dead.push(handle);
        }
        for (handle, value) in &live {
            assert_eq!(slab.get(*handle), Some(value));
        }
        for handle in &dead {
            assert_eq!(slab.get(*handle), None);
        }
        assert_eq!(slab.occupied(), live.len());
    }
    live.push((slab.insert(77, 0).unwrap(), 77));
    // A handle written by hand with a pointer to nowhere: the slab does not look at the pointer.
    let (handle, value) = live[0];
    let nowhere = TaggedNonNull::<u64, 2>::from_word(0x1000).unwrap();
    let by_hand = SlabHandle {
        index: handle.index,
        generation: handle.generation,
        tagged: nowhere,
    };
    assert_eq!(slab.get(by_hand), Some(&value));
    // An index that is not there, and a generation that was never given.
    let far = SlabHandle {
        index: usize::MAX,
        ..handle
    };
    assert_eq!(slab.get(far), None);
    assert_eq!(slab.remove(far), None);
    let never = SlabHandle {
        generation: handle.generation.wrapping_add(1),
        ..handle
    };
    assert_eq!(slab.get(never), None);
}

/// Documented: a slab cannot tell its handles from those of another slab.
#[test]
fn condition_a_slab_accepts_the_handle_of_another_slab() {
    let mut a = TaggedSlab::<u64, 2>::new();
    let mut b = TaggedSlab::<u64, 2>::new();
    let from_a = a.insert(1, 0).unwrap();
    b.insert(2, 0).unwrap();
    assert_eq!(b.get(from_a), Some(&2));
}
