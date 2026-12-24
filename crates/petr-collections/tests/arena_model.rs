//! Both arenas, and the dispatch vector over the first, against a model that has no slots: the list of every handle ever given out, each
//! with the value it stands for or nothing. A handle is good exactly while it has one.

use petr_collections::{
    KeyedArena, KeyedArenaHandle, KeyedArenaResult, KeyedDispatchVec, PagedKeyedArena,
    PagedKeyedArenaHandle,
};
use petr_core::{Key, ProphecyBits, SelectorWord};
use proptest::prelude::*;

#[derive(Debug, Clone, Copy)]
enum Step {
    Insert(u8),
    /// The number picks among all handles, live or not.
    Remove(usize),
    Write(usize),
    Tag(usize, u8),
    Select(usize, u8),
    Foresee(usize, u8),
    Refresh(usize),
    Clear,
    Reset,
}

fn steps(length: usize) -> impl Strategy<Value = Vec<Step>> {
    let pick = 0..1000usize;
    prop::collection::vec(
        prop_oneof![
            6 => any::<u8>().prop_map(Step::Insert),
            4 => pick.clone().prop_map(Step::Remove),
            1 => pick.clone().prop_map(Step::Write),
            1 => (pick.clone(), any::<u8>()).prop_map(|(at, to)| Step::Tag(at, to)),
            1 => (pick.clone(), any::<u8>()).prop_map(|(at, to)| Step::Select(at, to)),
            1 => (pick.clone(), any::<u8>()).prop_map(|(at, to)| Step::Foresee(at, to)),
            1 => pick.prop_map(Step::Refresh),
            1 => prop_oneof![Just(Step::Clear), Just(Step::Reset)],
        ],
        0..length,
    )
}

fn hint(byte: u8) -> ProphecyBits {
    ProphecyBits::unpack(byte % 80)
}

/// What the two arenas have in common. They have two low bits, because a `u64` is aligned to 4 only
/// on some targets.
trait Arena {
    type Handle: Copy + PartialEq + std::fmt::Debug;
    fn make() -> Self;
    fn insert(&mut self, value: u64, byte: u8) -> Self::Handle;
    fn remove(&mut self, handle: Self::Handle) -> KeyedArenaResult<u64>;
    fn get(&self, handle: Self::Handle) -> KeyedArenaResult<&u64>;
    fn get_mut(&mut self, handle: Self::Handle) -> KeyedArenaResult<&mut u64>;
    fn change(&mut self, step: Step, handle: Self::Handle) -> KeyedArenaResult<Self::Handle>;
    fn empty(&mut self, step: Step);
    fn live(&self) -> Vec<Self::Handle>;
    fn at(&self, index: usize) -> Option<Self::Handle>;
    fn has(&self, handle: Self::Handle) -> bool;
    fn index(handle: Self::Handle) -> usize;
    /// Entries, vacant slots, slots.
    fn sizes(&self) -> (usize, usize, usize);
}

macro_rules! arena {
    ([$($generics:tt)*] $arena:ty, $handle:ty, $insert:ident, [$($inner:tt)*], $reset:ident) => {
        impl<$($generics)*> Arena for $arena {
            type Handle = $handle;
            fn make() -> Self {
                Self::with_key(Key::from_seed(0xA11))
            }
            fn insert(&mut self, value: u64, byte: u8) -> Self::Handle {
                let selector = SelectorWord::new(byte, 1, byte);
                self.$insert(value, (byte % 4) as usize, selector, hint(byte)).unwrap()
            }
            fn remove(&mut self, handle: Self::Handle) -> KeyedArenaResult<u64> {
                self.remove(handle)
            }
            fn get(&self, handle: Self::Handle) -> KeyedArenaResult<&u64> {
                self.get(handle)
            }
            fn get_mut(&mut self, handle: Self::Handle) -> KeyedArenaResult<&mut u64> {
                self.get_mut(handle)
            }
            fn change(&mut self, step: Step, handle: Self::Handle) -> KeyedArenaResult<Self::Handle> {
                match step {
                    Step::Tag(_, to) => self.set_tag(handle, (to % 4) as usize),
                    Step::Select(_, to) => self.set_selector(handle, SelectorWord::new(1, 1, to)),
                    Step::Foresee(_, to) => self.set_prophecy(handle, hint(to)),
                    _ => self $($inner)*.refresh_generation(handle),
                }
            }
            fn empty(&mut self, step: Step) {
                if matches!(step, Step::Clear) { self.clear() } else { self.$reset() }
            }
            fn live(&self) -> Vec<Self::Handle> {
                self.live_handles()
            }
            fn at(&self, index: usize) -> Option<Self::Handle> {
                self.handle_at(index)
            }
            fn has(&self, handle: Self::Handle) -> bool {
                self.contains(handle)
            }
            fn index(handle: Self::Handle) -> usize {
                handle.index() as usize
            }
            fn sizes(&self) -> (usize, usize, usize) {
                assert_eq!(self.is_empty(), self.len() == 0);
                (self.len(), self.free_len(), self.slot_capacity())
            }
        }
    };
}
arena!([] KeyedArena<u64, 2>, KeyedArenaHandle<u64, 2>, insert, [], clear);
arena!([] KeyedDispatchVec<u64, 2>, KeyedArenaHandle<u64, 2>, push, [.arena_mut()], clear);
arena!([const PAGE: usize] PagedKeyedArena<u64, 2, PAGE>, PagedKeyedArenaHandle<u64, 2, PAGE>, insert, [], reset_retain_pages);

fn compare<A: Arena>(steps: &[Step]) {
    let mut arena = A::make();
    let mut model: Vec<(A::Handle, Option<u64>)> = Vec::new();
    // The most entries there were at one time since the arena was last emptied.
    let mut most = 0;
    for (at, step) in steps.iter().enumerate() {
        let picked = |pick: usize| (!model.is_empty()).then(|| pick % model.len());
        match *step {
            Step::Insert(byte) => {
                let handle = arena.insert(at as u64, byte);
                assert!(model.iter().all(|(old, _)| *old != handle), "issued twice");
                model.push((handle, Some(at as u64)));
            }
            Step::Remove(pick) => {
                let Some(pick) = picked(pick) else { continue };
                let (handle, value) = &mut model[pick];
                assert_eq!(arena.remove(*handle).ok(), value.take());
            }
            Step::Write(pick) => {
                let Some(pick) = picked(pick) else { continue };
                let (handle, value) = &mut model[pick];
                let place = arena.get_mut(*handle).ok();
                assert_eq!(place.is_some(), value.is_some());
                if let Some(place) = place {
                    *place += 1000;
                    *value = value.map(|value| value + 1000);
                }
            }
            Step::Tag(pick, _)
            | Step::Select(pick, _)
            | Step::Foresee(pick, _)
            | Step::Refresh(pick) => {
                let Some(pick) = picked(pick) else { continue };
                let (handle, value) = model[pick];
                match arena.change(*step, handle) {
                    Err(_) => assert_eq!(value, None),
                    Ok(new) => {
                        assert!(value.is_some());
                        // The same tag, selector or bits again give the same handle.
                        if new != handle {
                            model[pick].1 = None;
                            let known = model.iter().position(|(old, _)| *old == new);
                            if let Some(known) = known {
                                // Back to what it was before: the generation is the entry's.
                                assert!(!matches!(step, Step::Refresh(_)));
                                model[known].1 = value;
                            } else {
                                model.push((new, value));
                            }
                        } else {
                            assert!(!matches!(step, Step::Refresh(_)));
                        }
                    }
                }
            }
            Step::Clear | Step::Reset => {
                arena.empty(*step);
                model.iter_mut().for_each(|(_, value)| *value = None);
                most = 0;
            }
        }
        for (handle, value) in &model {
            assert_eq!(arena.get(*handle).ok(), value.as_ref(), "step {at}");
            assert_eq!(arena.has(*handle), value.is_some());
        }
        let mut live: Vec<_> = model.iter().filter(|(_, value)| value.is_some()).collect();
        live.sort_by_key(|(handle, _)| A::index(*handle));
        let live: Vec<_> = live.into_iter().map(|(handle, _)| *handle).collect();
        assert_eq!(arena.live(), live);
        for index in 0..most + 2 {
            let there = live.iter().find(|handle| A::index(**handle) == index);
            assert_eq!(arena.at(index).as_ref(), there);
        }
        // A slot is made only when there is none to use again.
        most = most.max(live.len());
        assert_eq!(arena.sizes(), (live.len(), most - live.len(), most));
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: if cfg!(miri) { 3 } else { 400 },
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x5E7C),
        ..ProptestConfig::default()
    })]

    #[test]
    fn arenas_agree_with_the_list(steps in steps(if cfg!(miri) { 20 } else { 80 })) {
        compare::<KeyedArena<u64, 2>>(&steps);
        compare::<KeyedDispatchVec<u64, 2>>(&steps);
        // One entry to a page, two, an odd number, and more than there are entries.
        compare::<PagedKeyedArena<u64, 2, 1>>(&steps);
        compare::<PagedKeyedArena<u64, 2, 2>>(&steps);
        compare::<PagedKeyedArena<u64, 2, 7>>(&steps);
        compare::<PagedKeyedArena<u64, 2, 128>>(&steps);
    }
}
