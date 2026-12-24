use core::{marker::PhantomData, num::NonZeroUsize};

use petr_core::{Key, LowTagLayout, ProphecyBits, SelectorWord};

use crate::{
    KeyedArenaError, KeyedArenaResult, generations::Generations, handle_traits::handle_traits,
};

/// Opaque handle for one live entry in a [`PagedKeyedArena`].
///
/// The handle carries a flat slot index so it remains compact and serializable,
/// while the arena maps that index to a stable boxed page and slot. As with
/// [`crate::KeyedArenaHandle`], this is validation metadata rather than a raw
/// pointer authority.
pub struct PagedKeyedArenaHandle<T, const LOW_BITS: usize, const PAGE_SIZE: usize> {
    index: u32,
    generation: u32,
    check: NonZeroUsize,
    selector: SelectorWord,
    prophecy: ProphecyBits,
    _marker: PhantomData<fn() -> T>,
}

handle_traits! {
    [T, const LOW_BITS: usize, const PAGE_SIZE: usize]
    PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>:
    index, generation, check; selector, prophecy
}

/// Opaque capability for one stable physical page in a [`PagedKeyedArena`].
///
/// A page handle is validated once before a page kernel may traverse its live
/// entries. Page generations advance when retained pages are reset, so a handle
/// from a previous workspace execution cannot lease the recycled page.
pub struct PagedKeyedArenaPageHandle<T, const LOW_BITS: usize, const PAGE_SIZE: usize> {
    page_index: u32,
    generation: u32,
    check: NonZeroUsize,
    _marker: PhantomData<fn() -> T>,
}

handle_traits! {
    [T, const LOW_BITS: usize, const PAGE_SIZE: usize]
    PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>:
    page_index, generation, check;
}

impl<T, const LOW_BITS: usize, const PAGE_SIZE: usize>
    PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>
{
    /// Physical page index carried by this capability.
    pub const fn page_index(self) -> usize {
        self.page_index as usize
    }

    /// Page generation carried by this capability.
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// Masked keyed page-address check word.
    pub const fn check_word(self) -> NonZeroUsize {
        self.check
    }

    /// Build a forged/test capability with another generation.
    pub const fn with_generation(self, generation: u32) -> Self {
        Self { generation, ..self }
    }

    /// Build a forged/test capability with another check word.
    pub const fn with_check_word(self, check: NonZeroUsize) -> Self {
        Self { check, ..self }
    }
}

/// Metadata action returned by an exclusive page kernel for one live entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagedEntryAction {
    /// Keep the entry's keyed tag, selector, and prophecy metadata unchanged.
    Preserve,
    /// Apply one keyed metadata transition after the value kernel returns.
    Transition {
        /// New low lifecycle tag.
        tag: usize,
        /// New selector word.
        selector: SelectorWord,
        /// New prophecy metadata.
        prophecy: ProphecyBits,
    },
}

impl<T, const LOW_BITS: usize, const PAGE_SIZE: usize>
    PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>
{
    /// Flat slot index carried by this handle.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// Physical page index derived from the flat slot index. Panics if `PAGE_SIZE` is zero, for
    /// which there is no arena.
    pub const fn page_index(self) -> usize {
        self.index as usize / PAGE_SIZE
    }

    /// Slot index within the physical page. Panics if `PAGE_SIZE` is zero.
    pub const fn slot_index(self) -> usize {
        self.index as usize % PAGE_SIZE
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

    /// Low state tag visible in the keyed check word.
    pub const fn tag(self) -> usize {
        self.check.get() & LowTagLayout::<LOW_BITS>::LOW_MASK
    }

    /// Build a forged/test handle by changing only the check word.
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
    /// The owning arena still has to validate every field before granting access.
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
struct PagedArenaEntry<T> {
    value: T,
    generation: u32,
    check: NonZeroUsize,
    selector: SelectorWord,
    prophecy: ProphecyBits,
}

impl<T> PagedArenaEntry<T> {
    fn handle<const LOW_BITS: usize, const PAGE_SIZE: usize>(
        &self,
        index: usize,
    ) -> PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE> {
        PagedKeyedArenaHandle {
            index: index as u32,
            generation: self.generation,
            check: self.check,
            selector: self.selector,
            prophecy: self.prophecy,
            _marker: PhantomData,
        }
    }
}

#[repr(align(16))]
#[derive(Debug)]
struct ArenaPage<T, const PAGE_SIZE: usize> {
    slots: [Option<PagedArenaEntry<T>>; PAGE_SIZE],
    live: usize,
    generation: u32,
    /// `None` for a page that is retired, because its index has no generation left. Such a page
    /// has no handle and gets no entries.
    check: Option<NonZeroUsize>,
}

impl<T, const PAGE_SIZE: usize> ArenaPage<T, PAGE_SIZE> {
    fn retired() -> Self {
        Self {
            slots: core::array::from_fn(|_| None),
            live: 0,
            generation: u32::MAX,
            check: None,
        }
    }

    fn handle<const LOW_BITS: usize>(
        &self,
        page_index: usize,
    ) -> Option<PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>> {
        Some(PagedKeyedArenaPageHandle {
            page_index: page_index as u32,
            generation: self.generation,
            check: self.check?,
            _marker: PhantomData,
        })
    }
}

/// A provenance-preserving keyed arena backed by stable, fixed-size pages.
///
/// Each page is separately boxed. Growing the outer `Vec` moves only box
/// handles, never the page allocations, so addresses of live `T` values remain
/// stable. A flat handle index maps to `(page, slot)` without storing raw
/// addresses outside the owning arena.
///
/// With low tag bits, `T` needs an alignment of `2^LOW_BITS`, as `#[repr(align(16))]` gives it
/// for four bits. With less, some slots of a page take a value and others refuse it.
///
/// Compared with [`crate::KeyedArena`], this form amortizes allocation cost over
/// `PAGE_SIZE` entries and improves locality for record-oriented runtimes.
/// A new page is built on the stack of the calling thread and then moved to its
/// box, so keep it well below what a thread has: 2 MiB unless told otherwise.
///
/// No pair of slot index and generation is issued twice in the life of an arena, `clear` and
/// `reset_retain_pages` included, and no pair of page index and page generation. The first
/// 2^32 - 1 generations come from one counter for all entries, and from one for all pages.
/// After that each slot and each page counts on by itself. One that has used `u32::MAX` is
/// retired: it stays vacant and insertion passes over it.
#[derive(Debug)]
pub struct PagedKeyedArena<T, const LOW_BITS: usize, const PAGE_SIZE: usize> {
    key: Key<LOW_BITS>,
    pages: Vec<Box<ArenaPage<T, PAGE_SIZE>>>,
    free: Vec<usize>,
    live: usize,
    next_slot: usize,
    generations: Generations,
    page_generations: Generations,
}

impl<T, const LOW_BITS: usize, const PAGE_SIZE: usize> Default
    for PagedKeyedArena<T, LOW_BITS, PAGE_SIZE>
{
    fn default() -> Self {
        Self::new_randomized()
    }
}

impl<T, const LOW_BITS: usize, const PAGE_SIZE: usize> PagedKeyedArena<T, LOW_BITS, PAGE_SIZE> {
    /// Create an arena with an OS-random key when available. Panics if `PAGE_SIZE` is zero.
    pub fn new_randomized() -> Self {
        Self::with_key(Key::random())
    }

    /// Create an arena with a deterministic key, mostly useful for tests. Panics if `PAGE_SIZE`
    /// is zero.
    pub fn with_key(key: Key<LOW_BITS>) -> Self {
        assert!(PAGE_SIZE != 0, "PagedKeyedArena PAGE_SIZE must be nonzero");
        Self {
            key,
            pages: Vec::new(),
            free: Vec::new(),
            live: 0,
            next_slot: 0,
            generations: Generations::new(),
            page_generations: Generations::new(),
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

    /// Number of allocated physical pages.
    pub const fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Number of entries each page can hold.
    pub const fn page_size(&self) -> usize {
        PAGE_SIZE
    }

    /// Number of slot indexes that have been issued at least once, or passed over as retired,
    /// since the arena was new, cleared or reset.
    pub const fn slot_capacity(&self) -> usize {
        self.next_slot
    }

    /// Total slots in already allocated pages, retired ones included.
    pub const fn allocated_slot_capacity(&self) -> usize {
        self.pages.len() * PAGE_SIZE
    }

    /// Number of vacant reusable slots.
    pub const fn free_len(&self) -> usize {
        self.free.len()
    }

    /// Return the current capability for one allocated physical page. A retired page has none.
    pub fn page_handle_at(
        &self,
        page_index: usize,
    ) -> Option<PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>> {
        self.pages
            .get(page_index)
            .and_then(|page| page.handle::<LOW_BITS>(page_index))
    }

    /// Return capabilities for every allocated page containing live entries.
    pub fn live_page_handles(&self) -> Vec<PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>> {
        self.pages
            .iter()
            .enumerate()
            .filter(|(_, page)| page.live != 0)
            .filter_map(|(page_index, page)| page.handle::<LOW_BITS>(page_index))
            .collect()
    }

    /// Refill a caller-owned scratch vector with live page capabilities.
    pub fn collect_live_page_handles(
        &self,
        output: &mut Vec<PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>>,
    ) {
        output.clear();
        output.extend(
            self.pages
                .iter()
                .enumerate()
                .filter(|(_, page)| page.live != 0)
                .filter_map(|(page_index, page)| page.handle::<LOW_BITS>(page_index)),
        );
    }

    /// Validate one page capability once before a page-oriented kernel executes.
    pub fn validate_page_handle(
        &self,
        handle: PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>,
    ) -> KeyedArenaResult<usize> {
        let page_index = handle.page_index as usize;
        let Some(page) = self.pages.get(page_index) else {
            return Err(KeyedArenaError::BadIndex {
                index: handle.page_index,
            });
        };
        let Some(check) = page.check else {
            return Err(KeyedArenaError::Vacant {
                index: handle.page_index,
            });
        };
        if page.generation != handle.generation {
            return Err(KeyedArenaError::StaleGeneration {
                index: handle.page_index,
                handle_generation: handle.generation,
                live_generation: page.generation,
            });
        }
        if check != handle.check {
            return Err(KeyedArenaError::CheckMismatch {
                index: handle.page_index,
            });
        }
        let revealed = self.key.reveal_addr(handle.check)?;
        let address = (&**page as *const ArenaPage<T, PAGE_SIZE>) as usize;
        if revealed != address {
            return Err(KeyedArenaError::RevealMismatch {
                index: handle.page_index,
            });
        }
        Ok(page_index)
    }

    /// Visit every live value in one validated page without per-entry handle checks.
    ///
    /// The page capability is checked once. Entry order is stable slot order, which
    /// is also insertion order for dense workspace executions.
    pub fn try_visit_page<E, F>(
        &self,
        handle: PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>,
        mut visitor: F,
    ) -> Result<(), E>
    where
        E: From<KeyedArenaError>,
        F: FnMut(usize, &T, SelectorWord, ProphecyBits) -> Result<(), E>,
    {
        let page_index = self.validate_page_handle(handle).map_err(E::from)?;
        let page = &self.pages[page_index];
        for (slot_index, slot) in page.slots.iter().enumerate() {
            if let Some(entry) = slot.as_ref() {
                let index = page_index * PAGE_SIZE + slot_index;
                visitor(index, &entry.value, entry.selector, entry.prophecy)?;
            }
        }
        Ok(())
    }

    /// Mutate every live value in one exclusively borrowed, validated page.
    ///
    /// Validation is amortized over the whole page. The visitor may preserve
    /// metadata or request one keyed tag/selector/prophecy transition per entry.
    ///
    /// An error of the visitor, or a tag that does not fit, ends the visit there. What was done
    /// to the entries before stays done, and so does what the visitor did to the value it failed
    /// at; that entry keeps its metadata and its handle.
    pub fn try_visit_page_mut<E, F>(
        &mut self,
        handle: PagedKeyedArenaPageHandle<T, LOW_BITS, PAGE_SIZE>,
        mut visitor: F,
    ) -> Result<(), E>
    where
        E: From<KeyedArenaError>,
        F: FnMut(usize, &mut T, SelectorWord, ProphecyBits) -> Result<PagedEntryAction, E>,
    {
        let page_index = self.validate_page_handle(handle).map_err(E::from)?;
        let key = self.key;
        let page = &mut self.pages[page_index];
        for (slot_index, slot) in page.slots.iter_mut().enumerate() {
            let Some(entry) = slot.as_mut() else { continue };
            let index = page_index * PAGE_SIZE + slot_index;
            match visitor(index, &mut entry.value, entry.selector, entry.prophecy)? {
                PagedEntryAction::Preserve => {}
                PagedEntryAction::Transition {
                    tag,
                    selector,
                    prophecy,
                } => {
                    LowTagLayout::<LOW_BITS>::validate_tag(tag)
                        .map_err(KeyedArenaError::from)
                        .map_err(E::from)?;
                    let address = (&entry.value as *const T) as usize;
                    entry.check = key
                        .mask_addr(address, tag)
                        .map_err(KeyedArenaError::from)
                        .map_err(E::from)?;
                    entry.selector = selector;
                    entry.prophecy = prophecy;
                }
            }
        }
        Ok(())
    }

    /// Allocate enough stable pages for at least `additional` new slots.
    ///
    /// [`CapacityExceeded`](KeyedArenaError::CapacityExceeded) if there are not that many slot
    /// indexes left, or no room for the list of pages. If memory for the pages themselves runs
    /// out, the process ends, as for any `Box`.
    pub fn reserve_entries(&mut self, additional: usize) -> KeyedArenaResult<()> {
        let required = self
            .next_slot
            .checked_add(additional)
            .ok_or(KeyedArenaError::CapacityExceeded)?;
        // The last slot index is `u32::MAX`.
        if required.saturating_sub(1) > u32::MAX as usize {
            return Err(KeyedArenaError::CapacityExceeded);
        }
        let required_pages = required.div_ceil(PAGE_SIZE);
        self.pages
            .try_reserve(required_pages.saturating_sub(self.pages.len()))
            .map_err(|_| KeyedArenaError::CapacityExceeded)?;
        while self.pages.len() < required_pages {
            self.push_page()?;
        }
        // Retired pages and slots are there and cannot be used.
        if self.generations.may_have_retired() || self.page_generations.may_have_retired() {
            let first = self.next_slot / PAGE_SIZE;
            let mut usable: usize = (first..self.pages.len())
                .map(|page_index| self.usable_slots(page_index))
                .sum();
            while usable < additional {
                self.push_page()?;
                usable += self.usable_slots(self.pages.len() - 1);
            }
        }
        Ok(())
    }

    /// How many slots of a page have not been issued and can be.
    fn usable_slots(&self, page_index: usize) -> usize {
        if self.pages[page_index].check.is_none() {
            return 0;
        }
        let start = page_index * PAGE_SIZE;
        (start.max(self.next_slot)..start + PAGE_SIZE)
            .filter(|index| self.generations.next(*index).is_some())
            .count()
    }

    /// Allocate one more page. If its index has no generation left, the page is a retired one.
    fn push_page(&mut self) -> KeyedArenaResult<()> {
        let mut page = Box::new(ArenaPage::retired());
        if let Some(generation) = self.page_generations.issue(self.pages.len()) {
            let address = (&*page as *const ArenaPage<T, PAGE_SIZE>) as usize;
            page.generation = generation;
            page.check = Some(self.key.mask_addr(address, 0)?);
        }
        self.pages.push(page);
        Ok(())
    }

    /// The next slot from `from` on that was not issued and can be: it has a generation left,
    /// and its page is there and is not retired.
    fn fresh_slot(&mut self, from: usize) -> KeyedArenaResult<usize> {
        let mut index = from;
        loop {
            if index > u32::MAX as usize {
                return Err(KeyedArenaError::CapacityExceeded);
            }
            let page_index = index / PAGE_SIZE;
            if page_index == self.pages.len() {
                self.push_page()?;
            }
            if self.pages[page_index].check.is_none() {
                index = (page_index + 1) * PAGE_SIZE;
            } else if self.generations.next(index).is_none() {
                index += 1;
            } else {
                return Ok(index);
            }
        }
    }

    /// Insert a value and return an opaque paged-arena handle.
    ///
    /// The slot is the last one that was given back, or else the next one that was never used.
    /// A value with less alignment than the low bits need fits some slots of a page and not
    /// others. A new slot that does not fit is passed over for good, as long as one of the next
    /// `PAGE_SIZE` new slots does; if none does, the result is
    /// [`Misaligned`](petr_core::TagError::Misaligned) for the first of them and nothing is
    /// passed over.
    pub fn insert(
        &mut self,
        value: T,
        tag: usize,
        selector: SelectorWord,
        prophecy: ProphecyBits,
    ) -> KeyedArenaResult<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        LowTagLayout::<LOW_BITS>::validate_tag(tag)?;

        // Only slots that can be used again are put into `free`, and a reset empties it.
        let given_back = self.free.last().copied();
        let key = self.key;
        let placeholder = NonZeroUsize::new(1).expect("one is nonzero");
        let mut value = value;
        let mut from = self.next_slot;
        let mut first_refusal = None;
        let mut refusals = 0usize;
        loop {
            let index = match given_back {
                Some(index) => index,
                None => self.fresh_slot(from)?,
            };
            let page_index = index / PAGE_SIZE;
            let slot_index = index % PAGE_SIZE;
            // Handed out below, once nothing can fail.
            let generation = self
                .generations
                .next(index)
                .ok_or(KeyedArenaError::CapacityExceeded)?;

            let page = self
                .pages
                .get_mut(page_index)
                .expect("reserved page exists");
            debug_assert!(page.slots[slot_index].is_none());
            let entry = page.slots[slot_index].insert(PagedArenaEntry {
                value,
                generation,
                check: placeholder,
                selector,
                prophecy,
            });
            let address = &entry.value as *const T as usize;
            match key.mask_addr(address, tag) {
                Ok(check) => {
                    entry.check = check;
                    let handle = entry.handle(index);
                    page.live += 1;
                    self.generations.issue(index);
                    if self.free.pop().is_none() {
                        self.next_slot = index + 1;
                    }
                    self.live += 1;
                    return Ok(handle);
                }
                Err(error) => {
                    let entry = page.slots[slot_index]
                        .take()
                        .expect("inserted entry exists");
                    refusals += 1;
                    // Only the place of a new slot can be wrong for the low bits, and then
                    // another new slot may do. The places repeat from page to page.
                    let another_may_do = given_back.is_none()
                        && matches!(error, petr_core::TagError::Misaligned { .. })
                        && refusals < PAGE_SIZE;
                    let first = first_refusal.get_or_insert(error).clone();
                    if !another_may_do {
                        // The value is dropped here, after the slot was emptied.
                        return Err(KeyedArenaError::Tag(first));
                    }
                    value = entry.value;
                    from = index + 1;
                }
            }
        }
    }

    fn entry(&self, index: usize) -> Option<&PagedArenaEntry<T>> {
        let page = self.pages.get(index / PAGE_SIZE)?;
        page.slots.get(index % PAGE_SIZE)?.as_ref()
    }

    fn entry_mut(&mut self, index: usize) -> Option<&mut PagedArenaEntry<T>> {
        let page = self.pages.get_mut(index / PAGE_SIZE)?;
        page.slots.get_mut(index % PAGE_SIZE)?.as_mut()
    }

    /// Validate a handle and return its flat live slot index.
    pub fn validate_handle(
        &self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
    ) -> KeyedArenaResult<usize> {
        let index = handle.index as usize;
        if index >= self.next_slot {
            return Err(KeyedArenaError::BadIndex {
                index: handle.index,
            });
        }
        let Some(entry) = self.entry(index) else {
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
        if revealed != &entry.value as *const T as usize {
            return Err(KeyedArenaError::RevealMismatch {
                index: handle.index,
            });
        }
        Ok(index)
    }

    /// Return true if the handle currently resolves to a live entry.
    pub fn contains(&self, handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>) -> bool {
        self.validate_handle(handle).is_ok()
    }

    /// Return a shared reference through a validated handle.
    pub fn get(
        &self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
    ) -> KeyedArenaResult<&T> {
        let index = self.validate_handle(handle)?;
        Ok(&self.entry(index).expect("validated live paged entry").value)
    }

    /// Return a mutable reference through a validated handle.
    pub fn get_mut(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
    ) -> KeyedArenaResult<&mut T> {
        let index = self.validate_handle(handle)?;
        Ok(&mut self
            .entry_mut(index)
            .expect("validated live paged entry")
            .value)
    }

    /// Return the current handle for a flat index when it is live.
    pub fn handle_at(&self, index: usize) -> Option<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        self.entry(index).map(|entry| entry.handle(index))
    }

    /// Return all current live handles in flat slot order.
    pub fn live_handles(&self) -> Vec<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        (0..self.next_slot)
            .filter_map(|index| self.handle_at(index))
            .collect()
    }

    /// Set tag, selector, and prophecy in one validated metadata transition.
    ///
    /// The previous handle becomes invalid after this call, unless nothing was changed. It is
    /// good again if all three are set back: the entry is the same. To end it for good, use
    /// [`refresh_generation`](Self::refresh_generation).
    pub fn transition(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
        tag: usize,
        selector: SelectorWord,
        prophecy: ProphecyBits,
    ) -> KeyedArenaResult<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        LowTagLayout::<LOW_BITS>::validate_tag(tag)?;
        let index = self.validate_handle(handle)?;
        let key = self.key;
        let entry = self.entry_mut(index).expect("validated live paged entry");
        let address = &entry.value as *const T as usize;
        entry.check = key.mask_addr(address, tag)?;
        entry.selector = selector;
        entry.prophecy = prophecy;
        Ok(entry.handle(index))
    }

    /// Set only the low tag and return the refreshed handle.
    pub fn set_tag(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
        tag: usize,
    ) -> KeyedArenaResult<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        self.transition(handle, tag, handle.selector, handle.prophecy)
    }

    /// Set only the selector and return the refreshed handle.
    pub fn set_selector(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
        selector: SelectorWord,
    ) -> KeyedArenaResult<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        self.transition(handle, handle.tag(), selector, handle.prophecy)
    }

    /// Set only prophecy bits and return the refreshed handle.
    pub fn set_prophecy(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
        prophecy: ProphecyBits,
    ) -> KeyedArenaResult<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        self.transition(handle, handle.tag(), handle.selector, prophecy)
    }

    /// Refresh the generation for a live slot and return the updated handle.
    ///
    /// If the slot has used its last generation, the result is
    /// [`CapacityExceeded`](KeyedArenaError::CapacityExceeded) and nothing has changed: the
    /// handle is still good. To end it, remove the value and insert it again.
    pub fn refresh_generation(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
    ) -> KeyedArenaResult<PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>> {
        let index = self.validate_handle(handle)?;
        let generation = self
            .generations
            .issue(index)
            .ok_or(KeyedArenaError::CapacityExceeded)?;
        let entry = self.entry_mut(index).expect("validated live paged entry");
        entry.generation = generation;
        Ok(entry.handle(index))
    }

    /// Remove a value. The old handle becomes invalid immediately.
    pub fn remove(
        &mut self,
        handle: PagedKeyedArenaHandle<T, LOW_BITS, PAGE_SIZE>,
    ) -> KeyedArenaResult<T> {
        let index = self.validate_handle(handle)?;
        let page_index = index / PAGE_SIZE;
        let slot_index = index % PAGE_SIZE;
        let value = {
            let page = self
                .pages
                .get_mut(page_index)
                .expect("validated page exists");
            let entry = page.slots[slot_index]
                .take()
                .expect("validated entry exists");
            page.live -= 1;
            entry.value
        };
        self.live -= 1;
        if self.generations.next(index).is_some() {
            self.free.push(index);
        }
        Ok(value)
    }

    /// Drop every live entry while retaining all allocated physical pages.
    ///
    /// All previously issued handles become invalid immediately. Future inserts
    /// reuse the retained pages from slot zero and receive fresh generations and
    /// keyed check words. This is the reset operation for reusable workspaces.
    /// A page whose index has no page generation left is retired and passed over.
    ///
    /// If dropping a value panics, the other values are dropped too and the arena is reset all
    /// the same. A second panic then aborts, as it does when a `Vec` is dropped.
    pub fn reset_retain_pages(&mut self) {
        /// Drops the values, and goes on behind the one whose destructor panicked.
        struct Emptying<'a, T, const LOW_BITS: usize, const PAGE_SIZE: usize> {
            arena: &'a mut PagedKeyedArena<T, LOW_BITS, PAGE_SIZE>,
            next: usize,
        }
        impl<T, const LOW_BITS: usize, const PAGE_SIZE: usize> Emptying<'_, T, LOW_BITS, PAGE_SIZE> {
            fn run(&mut self) {
                while let Some(page) = self.arena.pages.get_mut(self.next / PAGE_SIZE) {
                    let slot = &mut page.slots[self.next % PAGE_SIZE];
                    self.next += 1;
                    drop(slot.take());
                }
            }
        }
        impl<T, const LOW_BITS: usize, const PAGE_SIZE: usize> Drop
            for Emptying<'_, T, LOW_BITS, PAGE_SIZE>
        {
            fn drop(&mut self) {
                self.run();
                self.arena.reset_empty_pages();
            }
        }

        Emptying {
            arena: self,
            next: 0,
        }
        .run();
    }

    /// The rest of a reset, once no page has an entry.
    fn reset_empty_pages(&mut self) {
        let key = self.key;
        for (page_index, page) in self.pages.iter_mut().enumerate() {
            debug_assert!(page.slots.iter().all(Option::is_none));
            page.live = 0;
            let Some(generation) = self.page_generations.issue(page_index) else {
                page.check = None;
                continue;
            };
            page.generation = generation;
            let address = (&**page as *const ArenaPage<T, PAGE_SIZE>) as usize;
            page.check = Some(
                key.mask_addr(address, 0)
                    .expect("aligned retained page address remains maskable"),
            );
        }
        self.free.clear();
        self.live = 0;
        self.next_slot = 0;
        self.generations.skip();
    }

    /// Remove all live entries and release every page.
    ///
    /// If dropping a value panics, the arena is empty all the same and can be used.
    pub fn clear(&mut self) {
        self.free.clear();
        self.live = 0;
        self.next_slot = 0;
        self.generations.skip();
        // Last, because it runs the destructors.
        self.pages.clear();
    }
}

#[cfg(test)]
mod tests {
    //! What happens when the 32-bit generations run out, of entries and of pages. A slot of a
    //! retained page has one address for good, so there only the generation tells its occupants
    //! apart.

    use super::*;

    // Two low bits: where pointers have 32 bits, a `u64` may be aligned to 4.
    type Arena = PagedKeyedArena<u64, 2, 2>;
    type Handle = PagedKeyedArenaHandle<u64, 2, 2>;

    fn arena() -> Arena {
        Arena::with_key(Key::from_seed(0xA11))
    }

    /// Leave `left` numbers for entries before the largest.
    fn wind(arena: &mut Arena, left: u32) {
        arena.generations.wind(left);
    }

    /// Leave `left` numbers for pages before the largest.
    fn wind_pages(arena: &mut Arena, left: u32) {
        arena.page_generations.wind(left);
    }

    fn insert(arena: &mut Arena) -> Handle {
        arena
            .insert(7, 3, SelectorWord::new(1, 2, 3), ProphecyBits::unpack(0))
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
        assert_eq!(
            arena.refresh_generation(last),
            Err(KeyedArenaError::CapacityExceeded)
        );
        assert!(arena.contains(last));
        assert!(!arena.contains(old));
        arena.remove(last).unwrap();
        assert_eq!(arena.free_len(), 0);
        assert_eq!(insert(&mut arena).index(), 1);
    }

    #[test]
    fn reset_does_not_bring_an_old_handle_back() {
        let mut arena = arena();
        let old = [insert(&mut arena), insert(&mut arena), insert(&mut arena)];
        wind(&mut arena, 1);
        let last = arena.refresh_generation(old[0]).unwrap();
        for _ in 0..3 {
            arena.reset_retain_pages();
            let now = [insert(&mut arena), insert(&mut arena), insert(&mut arena)];
            assert!(now.is_sorted_by_key(|handle| handle.index()));
            for stale in [old[0], old[1], old[2], last] {
                assert!(!arena.contains(stale), "{stale:?} among {now:?}");
            }
        }
    }

    /// A workspace resets all its pages at every execution, so page numbers go fastest.
    #[test]
    fn an_old_page_handle_does_not_become_good_again() {
        let mut arena = arena();
        insert(&mut arena);
        let old = arena.page_handle_at(0).unwrap();
        wind_pages(&mut arena, 1);
        arena.reset_retain_pages();
        insert(&mut arena);
        let last = arena.page_handle_at(0).unwrap();
        assert_eq!(last.generation(), u32::MAX);
        assert!(arena.validate_page_handle(old).is_err());

        for round in 0..4 {
            arena.reset_retain_pages();
            insert(&mut arena);
            for stale in [old, last] {
                assert!(arena.validate_page_handle(stale).is_err(), "round {round}");
            }
            // The entry is on a page that can be visited.
            let pages = arena.live_page_handles();
            assert_eq!(pages.len(), 1);
            let mut seen = 0;
            arena
                .try_visit_page::<KeyedArenaError, _>(pages[0], |_, _, _, _| {
                    seen += 1;
                    Ok(())
                })
                .unwrap();
            assert_eq!(seen, 1);
        }
    }

    #[test]
    fn reserving_counts_only_what_can_be_used() {
        let mut arena = arena();
        wind(&mut arena, 1);
        wind_pages(&mut arena, 1);
        // Slot 0 and page 0 use the last number of each counter, and are retired by the reset.
        let last = insert(&mut arena);
        assert_eq!(last.generation(), u32::MAX);
        arena.reset_retain_pages();
        assert_eq!(arena.page_handle_at(0), None);
        arena.reserve_entries(5).unwrap();
        let pages = arena.page_count();
        assert_eq!(pages, 4);
        let handles: Vec<_> = (0..5).map(|_| insert(&mut arena)).collect();
        assert_eq!(arena.page_count(), pages);
        assert_eq!(handles[0].index(), 2);
        assert_eq!(arena.live_handles(), handles);
        assert!(!arena.contains(last));
        // `clear` gives the pages back and still knows which are retired.
        arena.clear();
        assert_eq!(arena.page_count(), 0);
        assert_eq!(insert(&mut arena).index(), 2);
        assert_eq!(arena.page_handle_at(0), None);
    }

    #[test]
    fn reserving_after_clear_does_not_count_retired_slots() {
        let mut arena = arena();
        // Four slots, each with its last number: all of the first two pages.
        for index in 0..4 {
            wind(&mut arena, 1);
            let handle = insert(&mut arena);
            assert_eq!((handle.index(), handle.generation()), (index, u32::MAX));
        }
        arena.clear();
        arena.reserve_entries(2).unwrap();
        assert_eq!(arena.page_count(), 3);
        assert_eq!(insert(&mut arena).index(), 4);
        assert_eq!(insert(&mut arena).index(), 5);
        assert_eq!(arena.page_count(), 3);
    }

    #[test]
    fn a_handle_of_another_arena_is_refused_at_the_end_too() {
        let mut a = arena();
        let mut b = arena();
        wind(&mut a, 1);
        wind(&mut b, 1);
        for _ in 0..4 {
            // The same key, but both alive: their pages have different addresses.
            let (from_a, from_b) = (insert(&mut a), insert(&mut b));
            assert_eq!(from_a.generation(), from_b.generation());
            assert!(!a.contains(from_b));
            assert!(!b.contains(from_a));
            a.remove(from_a).unwrap();
            b.remove(from_b).unwrap();
        }
    }

    #[test]
    fn no_handle_is_issued_twice_across_the_end() {
        for seed in 1..=if cfg!(miri) { 2 } else { 200u64 } {
            let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut arena = arena();
            let mut live: Vec<Handle> = (0..3).map(|_| insert(&mut arena)).collect();
            let mut issued = live.clone();
            let mut pages = arena.live_page_handles();
            wind(&mut arena, 1 + (seed % 7) as u32);
            wind_pages(&mut arena, 1 + (seed % 5) as u32);
            for _ in 0..60 {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                let pick = (random >> 8) as usize % live.len().max(1);
                match random % 8 {
                    0..=3 => {
                        let handle = insert(&mut arena);
                        issued.push(handle);
                        live.push(handle);
                    }
                    4 if !live.is_empty() => {
                        arena.remove(live.swap_remove(pick)).unwrap();
                    }
                    5 if !live.is_empty() => {
                        if let Ok(handle) = arena.refresh_generation(live[pick]) {
                            issued.push(handle);
                            live[pick] = handle;
                        }
                    }
                    6 if random & 0x300 == 0 => {
                        arena.reset_retain_pages();
                        live.clear();
                    }
                    7 if random & 0x700 == 0 => {
                        arena.clear();
                        live.clear();
                    }
                    _ => {}
                }
                assert_eq!(arena.len(), live.len());
                // By index and generation alone: an address may come back after `clear`.
                let mut seen: Vec<_> = issued.iter().map(|h| (h.index, h.generation)).collect();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), issued.len(), "seed {seed}: issued twice");
                for handle in &issued {
                    assert_eq!(
                        arena.contains(*handle),
                        live.contains(handle),
                        "seed {seed}"
                    );
                }
                let current = arena.live_page_handles();
                for page in &current {
                    if !pages.contains(page) {
                        assert!(
                            !pages.iter().any(|old| old.page_index == page.page_index
                                && old.generation == page.generation),
                            "seed {seed}: page issued twice"
                        );
                        pages.push(*page);
                    }
                }
                let covered: usize = current
                    .iter()
                    .map(|page| {
                        let mut n = 0;
                        arena
                            .try_visit_page::<KeyedArenaError, _>(*page, |_, _, _, _| {
                                n += 1;
                                Ok(())
                            })
                            .unwrap();
                        n
                    })
                    .sum();
                assert_eq!(covered, live.len(), "seed {seed}: an entry no page shows");
            }
        }
    }
}
