use core::{marker::PhantomData, num::NonZeroUsize};

use petr_core::{Key, LowTagLayout, ProphecyBits, SelectorWord, TagResult};
use petr_dispatch::{DispatchResult, OpFrame, OperationTable};

use crate::{generations::Generations, handle_traits::handle_traits};

/// Opaque handle for a live [`KeyedArena`] entry.
///
/// The handle is intentionally copyable and inspectable, but it is not a raw
/// pointer. It only becomes useful when validated by the arena that created it.
/// The arena checks index, generation, keyed check word, selector, prophecy, and
/// revealed address before returning access to the stored value.
pub struct KeyedArenaHandle<T, const LOW_BITS: usize> {
    index: u32,
    generation: u32,
    check: NonZeroUsize,
    selector: SelectorWord,
    prophecy: ProphecyBits,
    _marker: PhantomData<fn() -> T>,
}

handle_traits! {
    [T, const LOW_BITS: usize] KeyedArenaHandle<T, LOW_BITS>:
    index, generation, check; selector, prophecy
}

impl<T, const LOW_BITS: usize> KeyedArenaHandle<T, LOW_BITS> {
    /// Slot index carried by this handle.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// Generation carried by this handle.
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// Masked nonzero verification word. This is not a raw pointer authority.
    pub const fn check_word(self) -> NonZeroUsize {
        self.check
    }

    /// Trait/implementation/function selector attached to this handle.
    pub const fn selector(self) -> SelectorWord {
        self.selector
    }

    /// Prophecy/hint bits attached to this handle.
    pub const fn prophecy(self) -> ProphecyBits {
        self.prophecy
    }

    /// Low state tag visible in the check word.
    pub const fn tag(self) -> usize {
        self.check.get() & LowTagLayout::<LOW_BITS>::LOW_MASK
    }

    /// Build a forged/test handle by changing only the check word.
    ///
    /// This is intentionally safe because validation must reject forged handles.
    pub const fn with_check_word(self, check: NonZeroUsize) -> Self {
        Self { check, ..self }
    }

    /// Build a forged/test handle by changing only the generation.
    pub const fn with_generation(self, generation: u32) -> Self {
        Self { generation, ..self }
    }

    /// Build a forged/test handle by changing only the selector.
    pub const fn with_selector(self, selector: SelectorWord) -> Self {
        Self { selector, ..self }
    }

    /// Build a forged/test handle by changing only the prophecy bits.
    pub const fn with_prophecy(self, prophecy: ProphecyBits) -> Self {
        Self { prophecy, ..self }
    }

    /// Rebuild a handle from opaque validation parts.
    ///
    /// This constructor is intentionally safe because a handle produced from
    /// serialized/user-controlled data still has no authority by itself. The
    /// owning arena must validate index, generation, check word, selector,
    /// prophecy bits, and revealed address before access is granted.
    pub const fn from_validation_parts(
        index: u32,
        generation: u32,
        check: NonZeroUsize,
        selector: SelectorWord,
        prophecy: ProphecyBits,
    ) -> Self {
        Self {
            index,
            generation,
            check,
            selector,
            prophecy,
            _marker: PhantomData,
        }
    }
}

#[derive(Debug)]
struct ArenaEntry<T, const LOW_BITS: usize> {
    value: Box<T>,
    generation: u32,
    check: NonZeroUsize,
    selector: SelectorWord,
    prophecy: ProphecyBits,
}

impl<T, const LOW_BITS: usize> ArenaEntry<T, LOW_BITS> {
    /// Where the value is, for as long as the entry lives. A number: access goes through the box.
    fn address(&self) -> usize {
        (&raw const *self.value) as usize
    }

    fn handle(&self, index: usize) -> KeyedArenaHandle<T, LOW_BITS> {
        KeyedArenaHandle {
            index: index as u32,
            generation: self.generation,
            check: self.check,
            selector: self.selector,
            prophecy: self.prophecy,
            _marker: PhantomData,
        }
    }
}

/// Error returned when a keyed arena handle does not validate.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyedArenaError {
    /// The handle index is outside the arena.
    #[error("arena handle index {index} is outside the arena")]
    BadIndex { index: u32 },

    /// The slot has been removed.
    #[error("arena slot {index} is vacant")]
    Vacant { index: u32 },

    /// The handle generation does not match the live slot generation.
    #[error(
        "stale arena handle at index {index}: handle generation {handle_generation}, live generation {live_generation}"
    )]
    StaleGeneration {
        index: u32,
        handle_generation: u32,
        live_generation: u32,
    },

    /// The check word does not match the live masked pointer/tag word.
    #[error("arena capability/check word mismatch at index {index}")]
    CheckMismatch { index: u32 },

    /// The handle selector does not match the live selector.
    #[error("arena selector mismatch at index {index}")]
    SelectorMismatch { index: u32 },

    /// The handle prophecy bits do not match the live prophecy bits.
    #[error("arena prophecy mismatch at index {index}")]
    ProphecyMismatch { index: u32 },

    /// The masked word did not reveal to the live pointer address.
    #[error("arena keyed reveal did not match the live pointer at index {index}")]
    RevealMismatch { index: u32 },

    /// The arena cannot represent or allocate another flat slot index, or the slot has no
    /// generation left that it has not used.
    #[error("arena capacity exceeded")]
    CapacityExceeded,

    /// Underlying tag/key validation failed.
    #[error(transparent)]
    Tag(#[from] petr_core::TagError),
}

/// Result type for keyed arena operations.
pub type KeyedArenaResult<T> = Result<T, KeyedArenaError>;

/// A provenance-preserving, keyed, generation-checked arena.
///
/// This is the hardened general-purpose form behind the workspace's collection
/// ideas. Values are owned by stable `Box<T>` allocations and reached through
/// them only. The masked check word is a validation/capability word: no pointer
/// is ever made from it.
///
/// With low tag bits, `T` needs an alignment of `2^LOW_BITS`, as `#[repr(align(16))]` gives it
/// for four bits. With less, it depends on the allocator whether a value can be inserted.
///
/// Each handle carries:
///
/// - slot index
/// - generation
/// - keyed check word
/// - low tag
/// - 4/4/8 selector word
/// - prophecy bits
///
/// A handle cannot access anything unless the owning arena validates all of that
/// metadata against the live slot.
///
/// No pair of slot index and generation is issued twice in the life of an arena, `clear`
/// included. The first 2^32 - 1 generations come from one counter for the whole arena. After
/// that each slot counts on by itself, and a slot that has used `u32::MAX` is retired: it stays
/// vacant, is not in [`free_len`](Self::free_len), and insertion goes on with other slots.
#[derive(Debug)]
pub struct KeyedArena<T, const LOW_BITS: usize> {
    key: Key<LOW_BITS>,
    entries: Vec<Option<ArenaEntry<T, LOW_BITS>>>,
    free: Vec<usize>,
    live: usize,
    generations: Generations,
}

impl<T, const LOW_BITS: usize> Default for KeyedArena<T, LOW_BITS> {
    fn default() -> Self {
        Self::new_randomized()
    }
}

impl<T, const LOW_BITS: usize> KeyedArena<T, LOW_BITS> {
    /// Create an arena with an OS-random key when available.
    pub fn new_randomized() -> Self {
        Self::with_key(Key::random())
    }

    /// Create an arena with a deterministic key, mostly useful for tests.
    pub fn with_key(key: Key<LOW_BITS>) -> Self {
        Self {
            key,
            entries: Vec::new(),
            free: Vec::new(),
            live: 0,
            generations: Generations::new(),
        }
    }

    /// Return the arena key value.
    pub const fn key(&self) -> Key<LOW_BITS> {
        self.key
    }

    /// Number of live entries.
    pub const fn len(&self) -> usize {
        self.live
    }

    /// Return true when the arena has no live entries.
    pub const fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Number of allocated slots, including vacant reusable slots and retired ones.
    pub fn slot_capacity(&self) -> usize {
        self.entries.len()
    }

    /// Number of vacant reusable slots.
    pub fn free_len(&self) -> usize {
        self.free.len()
    }

    /// Reserve backing slot capacity. Panics if it cannot be, as [`Vec::reserve`] does.
    pub fn reserve_slots(&mut self, additional: usize) {
        self.entries.reserve(additional);
    }

    /// Insert a value and return an opaque arena handle.
    ///
    /// # Panics
    ///
    /// If all 2^32 slot indexes are in use or retired, which [`TagError`](petr_core::TagError)
    /// cannot say. [`try_insert`](Self::try_insert) returns that as an error.
    pub fn insert(
        &mut self,
        value: T,
        tag: usize,
        selector: SelectorWord,
        prophecy: ProphecyBits,
    ) -> TagResult<KeyedArenaHandle<T, LOW_BITS>> {
        match self.try_insert(value, tag, selector, prophecy) {
            Ok(handle) => Ok(handle),
            Err(KeyedArenaError::Tag(error)) => Err(error),
            Err(error) => panic!("{error}"),
        }
    }

    /// Insert a value and return an opaque arena handle, or
    /// [`CapacityExceeded`](KeyedArenaError::CapacityExceeded) if there is no slot index left.
    ///
    /// The value is dropped if it cannot be inserted.
    pub fn try_insert(
        &mut self,
        value: T,
        tag: usize,
        selector: SelectorWord,
        prophecy: ProphecyBits,
    ) -> KeyedArenaResult<KeyedArenaHandle<T, LOW_BITS>> {
        LowTagLayout::<LOW_BITS>::validate_tag(tag)?;
        let value = Box::new(value);
        let check = self.key.mask_addr((&raw const *value) as usize, tag)?;
        let index = self.vacant_slot()?;
        let generation = self
            .generations
            .issue(index)
            .ok_or(KeyedArenaError::CapacityExceeded)?;

        let entry = ArenaEntry {
            value,
            generation,
            check,
            selector,
            prophecy,
        };
        if self.free.pop().is_some() {
            self.entries[index] = Some(entry);
        } else {
            self.entries.push(Some(entry));
        }
        self.live += 1;
        Ok(self.entries[index]
            .as_ref()
            .expect("inserted arena entry exists")
            .handle(index))
    }

    /// The slot for the next entry: the last one in `free`, or the one after the last entry.
    /// It has a generation left.
    fn vacant_slot(&mut self) -> KeyedArenaResult<usize> {
        // Only slots that can be used again are put there.
        if let Some(index) = self.free.last() {
            return Ok(*index);
        }
        // After `clear`, retired slots are passed over again.
        while self.generations.next(self.entries.len()).is_none() {
            self.entries.push(None);
        }
        let index = self.entries.len();
        if index > u32::MAX as usize {
            return Err(KeyedArenaError::CapacityExceeded);
        }
        Ok(index)
    }

    /// Validate a handle and return the live slot index.
    pub fn validate_handle(
        &self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
    ) -> KeyedArenaResult<usize> {
        let index = handle.index as usize;
        let Some(slot) = self.entries.get(index) else {
            return Err(KeyedArenaError::BadIndex {
                index: handle.index,
            });
        };
        let Some(entry) = slot.as_ref() else {
            return Err(KeyedArenaError::Vacant {
                index: handle.index,
            });
        };
        if entry.generation != handle.generation {
            return Err(KeyedArenaError::StaleGeneration {
                index: handle.index,
                handle_generation: handle.generation,
                live_generation: entry.generation,
            });
        }
        if entry.check != handle.check {
            return Err(KeyedArenaError::CheckMismatch {
                index: handle.index,
            });
        }
        if entry.selector != handle.selector {
            return Err(KeyedArenaError::SelectorMismatch {
                index: handle.index,
            });
        }
        if entry.prophecy != handle.prophecy {
            return Err(KeyedArenaError::ProphecyMismatch {
                index: handle.index,
            });
        }
        let revealed = self.key.reveal_addr(handle.check)?;
        if revealed != entry.address() {
            return Err(KeyedArenaError::RevealMismatch {
                index: handle.index,
            });
        }
        Ok(index)
    }

    /// Return true if the handle currently resolves to a live entry in this arena.
    pub fn contains(&self, handle: KeyedArenaHandle<T, LOW_BITS>) -> bool {
        self.validate_handle(handle).is_ok()
    }

    /// Return a shared reference through a validated handle.
    pub fn get(&self, handle: KeyedArenaHandle<T, LOW_BITS>) -> KeyedArenaResult<&T> {
        let index = self.validate_handle(handle)?;
        Ok(self.entries[index]
            .as_ref()
            .expect("validated live arena entry")
            .value
            .as_ref())
    }

    /// Return a mutable reference through a validated handle.
    pub fn get_mut(&mut self, handle: KeyedArenaHandle<T, LOW_BITS>) -> KeyedArenaResult<&mut T> {
        let index = self.validate_handle(handle)?;
        Ok(self.entries[index]
            .as_mut()
            .expect("validated live arena entry")
            .value
            .as_mut())
    }

    /// Return the current handle for an index if it is live.
    pub fn handle_at(&self, index: usize) -> Option<KeyedArenaHandle<T, LOW_BITS>> {
        self.entries
            .get(index)?
            .as_ref()
            .map(|entry| entry.handle(index))
    }

    /// Return all current live handles in slot order.
    pub fn live_handles(&self) -> Vec<KeyedArenaHandle<T, LOW_BITS>> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.as_ref().map(|entry| entry.handle(index)))
            .collect()
    }

    /// Return the selector for a validated handle.
    pub fn selector(
        &self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
    ) -> KeyedArenaResult<SelectorWord> {
        let index = self.validate_handle(handle)?;
        Ok(self.entries[index]
            .as_ref()
            .expect("validated live arena entry")
            .selector)
    }

    /// Return the prophecy bits for a validated handle.
    pub fn prophecy(
        &self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
    ) -> KeyedArenaResult<ProphecyBits> {
        let index = self.validate_handle(handle)?;
        Ok(self.entries[index]
            .as_ref()
            .expect("validated live arena entry")
            .prophecy)
    }

    /// Set the low tag and refresh the check word, returning the updated handle.
    ///
    /// The old handle becomes invalid because its check word still contains the
    /// old tag. It is good again if the old tag is set again: the entry is the same. To end it
    /// for good, use [`refresh_generation`](Self::refresh_generation). The same holds for
    /// [`set_selector`](Self::set_selector) and [`set_prophecy`](Self::set_prophecy).
    pub fn set_tag(
        &mut self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
        tag: usize,
    ) -> KeyedArenaResult<KeyedArenaHandle<T, LOW_BITS>> {
        LowTagLayout::<LOW_BITS>::validate_tag(tag)?;
        let index = self.validate_handle(handle)?;
        let entry = self.entries[index]
            .as_mut()
            .expect("validated live arena entry");
        entry.check = self.key.mask_addr(entry.address(), tag)?;
        Ok(entry.handle(index))
    }

    /// Set the selector and return the updated handle.
    ///
    /// The old handle becomes invalid because selectors are part of handle
    /// validation. This prevents accidentally dispatching with stale operation
    /// metadata.
    pub fn set_selector(
        &mut self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
        selector: SelectorWord,
    ) -> KeyedArenaResult<KeyedArenaHandle<T, LOW_BITS>> {
        let index = self.validate_handle(handle)?;
        let entry = self.entries[index]
            .as_mut()
            .expect("validated live arena entry");
        entry.selector = selector;
        Ok(entry.handle(index))
    }

    /// Set prophecy bits and return the updated handle.
    ///
    /// The old handle becomes invalid because prophecy bits are part of handle
    /// validation.
    pub fn set_prophecy(
        &mut self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
        prophecy: ProphecyBits,
    ) -> KeyedArenaResult<KeyedArenaHandle<T, LOW_BITS>> {
        let index = self.validate_handle(handle)?;
        let entry = self.entries[index]
            .as_mut()
            .expect("validated live arena entry");
        entry.prophecy = prophecy;
        Ok(entry.handle(index))
    }

    /// Refresh the generation for a live slot and return the updated handle.
    ///
    /// This is useful when a subsystem wants to explicitly invalidate borrowed or
    /// cached handles without moving or removing the value.
    ///
    /// If the slot has used its last generation, the result is
    /// [`CapacityExceeded`](KeyedArenaError::CapacityExceeded) and nothing has changed: the
    /// handle is still good. To end it, remove the value and insert it again.
    pub fn refresh_generation(
        &mut self,
        handle: KeyedArenaHandle<T, LOW_BITS>,
    ) -> KeyedArenaResult<KeyedArenaHandle<T, LOW_BITS>> {
        let index = self.validate_handle(handle)?;
        let entry = self.entries[index]
            .as_mut()
            .expect("validated live arena entry");
        entry.generation = self
            .generations
            .issue(index)
            .ok_or(KeyedArenaError::CapacityExceeded)?;
        Ok(entry.handle(index))
    }

    /// Remove a value. The old handle becomes invalid immediately.
    pub fn remove(&mut self, handle: KeyedArenaHandle<T, LOW_BITS>) -> KeyedArenaResult<T> {
        let index = self.validate_handle(handle)?;
        let entry = self.entries[index]
            .take()
            .expect("validated live arena entry");
        if self.generations.next(index).is_some() {
            self.free.push(index);
        }
        self.live -= 1;
        Ok(*entry.value)
    }

    /// Dispatch a validated handle's selector.
    pub fn dispatch_handle(
        &self,
        table: &OperationTable,
        handle: KeyedArenaHandle<T, LOW_BITS>,
        seed_frame: OpFrame,
    ) -> KeyedArenaResult<DispatchResult<OpFrame>> {
        let index = self.validate_handle(handle)?;
        let entry = self.entries[index]
            .as_ref()
            .expect("validated live arena entry");
        if entry.prophecy.skip_hint {
            Ok(Ok(seed_frame))
        } else {
            Ok(table.execute_word(entry.selector, seed_frame))
        }
    }

    /// Dispatch all live entries in slot order.
    pub fn dispatch_all(
        &self,
        table: &OperationTable,
        seed_frame: OpFrame,
    ) -> KeyedArenaResult<Vec<DispatchResult<OpFrame>>> {
        let mut out = Vec::with_capacity(self.live);
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(entry) = entry.as_ref() else {
                continue;
            };
            let handle = entry.handle(index);
            self.validate_handle(handle)?;
            if entry.prophecy.skip_hint {
                out.push(Ok(seed_frame.clone()));
            } else {
                out.push(table.execute_word(entry.selector, seed_frame.clone()));
            }
        }
        Ok(out)
    }

    /// Remove all live entries and reset reusable slot state.
    ///
    /// If dropping a value panics, the arena is empty all the same and can be used.
    pub fn clear(&mut self) {
        self.free.clear();
        self.live = 0;
        self.generations.skip();
        // Last, because it runs the destructors.
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    //! What happens when the 32-bit generations run out. Counters are wound forward here;
    //! nobody inserts four thousand million values.

    use super::*;

    /// A value without a size: every box of it has the same address, so every check word in an
    /// arena is the same and only index and generation tell two entries apart.
    #[derive(Debug, PartialEq)]
    #[repr(align(16))]
    struct Unit;

    type Arena = KeyedArena<Unit, 4>;
    type Handle = KeyedArenaHandle<Unit, 4>;

    fn arena() -> Arena {
        Arena::with_key(Key::from_seed(0xA11))
    }

    /// Leave `left` numbers before the largest, as after that many fewer than 2^32 insertions.
    fn wind(arena: &mut Arena, left: u32) {
        arena.generations.wind(left);
    }

    fn insert(arena: &mut Arena) -> Handle {
        arena
            .insert(Unit, 3, SelectorWord::new(1, 2, 3), ProphecyBits::unpack(0))
            .unwrap()
    }

    #[test]
    fn an_old_handle_does_not_become_good_again() {
        let mut arena = arena();
        let old = insert(&mut arena);
        arena.remove(old).unwrap();
        wind(&mut arena, 1);
        let last = insert(&mut arena);
        assert_eq!((last.index(), last.generation()), (0, u32::MAX));
        arena.remove(last).unwrap();

        let later = insert(&mut arena);
        assert_ne!(later, old);
        assert!(!arena.contains(old));
        assert!(!arena.contains(last));
        assert!(arena.remove(old).is_err());
        assert!(arena.contains(later));
    }

    #[test]
    fn a_refresh_does_not_bring_an_old_handle_back() {
        let mut arena = arena();
        let old = insert(&mut arena);
        wind(&mut arena, 1);
        let last = arena.refresh_generation(old).unwrap();
        assert!(!arena.contains(old));

        // There is no larger number for this slot. The handle that is good stays good.
        assert!(arena.refresh_generation(last).is_err());
        assert!(arena.contains(last));
        assert!(!arena.contains(old));

        // And the slot is not used again.
        arena.remove(last).unwrap();
        assert_eq!(arena.free_len(), 0);
        assert_eq!(insert(&mut arena).index(), 1);
    }

    #[test]
    fn clear_does_not_bring_an_old_handle_back() {
        let mut arena = arena();
        let old = [insert(&mut arena), insert(&mut arena)];
        wind(&mut arena, 1);
        let last = arena.refresh_generation(old[0]).unwrap();
        for _ in 0..3 {
            arena.clear();
            assert_eq!((arena.len(), arena.slot_capacity()), (0, 0));
            let now = [insert(&mut arena), insert(&mut arena), insert(&mut arena)];
            for stale in [old[0], old[1], last] {
                assert!(!arena.contains(stale), "{stale:?} among {now:?}");
            }
        }
    }

    #[test]
    fn a_handle_of_another_arena_is_refused_at_the_end_too() {
        let mut a = arena();
        let mut b = Arena::with_key(Key::from_seed(0xB22));
        wind(&mut a, 1);
        wind(&mut b, 1);
        for _ in 0..4 {
            let (from_a, from_b) = (insert(&mut a), insert(&mut b));
            assert_eq!(from_a.generation(), from_b.generation());
            assert!(!a.contains(from_b));
            assert!(!b.contains(from_a));
            a.remove(from_a).unwrap();
            b.remove(from_b).unwrap();
        }
    }

    /// Insert, remove, refresh and clear in a mixed order across the end: no pair of index and
    /// generation is issued twice, and a handle is good exactly while its entry lives.
    #[test]
    fn no_handle_is_issued_twice_across_the_end() {
        for seed in 1..=if cfg!(miri) { 2 } else { 200u64 } {
            let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut arena = arena();
            let mut live: Vec<Handle> = (0..3).map(|_| insert(&mut arena)).collect();
            let mut issued = live.clone();
            wind(&mut arena, 1 + (seed % 7) as u32);
            for _ in 0..60 {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                let pick = (random >> 8) as usize % live.len().max(1);
                match random % 8 {
                    0..=3 => {
                        let handle = insert(&mut arena);
                        assert!(!issued.contains(&handle), "seed {seed}: {handle:?} again");
                        issued.push(handle);
                        live.push(handle);
                    }
                    4 | 5 if !live.is_empty() => {
                        arena.remove(live.swap_remove(pick)).unwrap();
                    }
                    6 if !live.is_empty() => {
                        if let Ok(handle) = arena.refresh_generation(live[pick]) {
                            assert!(!issued.contains(&handle), "seed {seed}: {handle:?} again");
                            issued.push(handle);
                            live[pick] = handle;
                        }
                    }
                    7 if random & 0x700 == 0 => {
                        arena.clear();
                        live.clear();
                    }
                    _ => {}
                }
                assert_eq!(arena.len(), live.len());
                for handle in &issued {
                    assert_eq!(
                        arena.contains(*handle),
                        live.contains(handle),
                        "seed {seed}"
                    );
                }
            }
        }
    }
}
