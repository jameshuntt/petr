//! Chunk-oriented resource scheduler driven by selector words.
//!
//! What an operation does to the chunks of a kind is [`ResourceOp::effect_on`]:
//!
//! | | `Allocate`, `Grow` | `Release`, `Shrink` | `Commit` |
//! | --- | --- | --- | --- |
//! | `Ram`, `Storage` | acquire | relinquish | unsupported |
//! | `FilePatch`, `Network` | unsupported | unsupported | enqueue |
//!
//! There are two ways in, and they promise different things:
//!
//! * [`ResourceManager`] owns its pool and keeps a ledger of what it handed out.
//!   [`ResourceManager::allocate`] accepts only operations that acquire or enqueue, and a handle
//!   gives back exactly what it stands for, once. An error leaves the pool as it was.
//! * [`ResourceScheduler`] applies one operation to a pool that the caller owns. It has no
//!   ledger, so it cannot know whether the chunks being released were ever acquired. Pairing
//!   them is up to the caller. Unsupported combinations are events that change nothing.
//!
//! [`ResourceError`] has no word for every refusal. [`ResourceManager::try_allocate`] and
//! [`ResourceScheduler::try_dispatch`] do the same as `allocate` and `dispatch` and say exactly
//! what was wrong, as a [`ResourceRefusal`]. The two others say the nearest thing:
//!
//! | [`ResourceRefusal`] | [`ResourceError`] |
//! | --- | --- |
//! | `NotEnough` | `NotEnough` |
//! | `CounterOverflow` | `NotEnough`; `available` is the room that the counter has left |
//! | `NotAnAllocation`, `HandlesExhausted`, `CheckWord` | `InvalidHandle`: there can be no handle for this request |
//!
//! Left to the caller in both cases:
//!
//! * Synchronization. Everything takes `&mut`; share a manager behind a lock.
//! * The size of a chunk. A pool counts chunks, not bytes: one 4 KiB chunk and one 2 MiB chunk
//!   cost the same. Keep to one [`ChunkClass`] for each counter if bytes matter.
//! * Telling managers apart. A manager knows its own handles by pool id and key. Two managers
//!   with the same id *and* the same key accept each other's handles; use different ids, or
//!   [`ResourceManager::new_randomized`].
//! * Dropping a handle releases nothing.
#![forbid(unsafe_code)]

#[cfg(feature = "liaise")]
mod diagnostics;

use petr_core::{PortHint, SelectorWord};
use thiserror::Error;

/// Result type for resource scheduling.
pub type ResourceResult<T> = Result<T, ResourceError>;

/// Resource errors. An operation that returns one has changed no counter and no allocation.
///
/// See [`ResourceRefusal`] for the exact reason of a refused request.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ResourceError {
    /// The pool does not have enough chunks, or its counter not enough room: where the operation
    /// adds to a counter, `available` is how much it can still take below `u32::MAX`.
    #[error("not enough chunks for {kind:?}: requested {requested}, available {available}")]
    NotEnough {
        kind: ResourceKind,
        requested: u32,
        available: u32,
    },

    /// A resource handle failed validation, or there can be no valid handle for the request: the
    /// operation takes nothing that a handle could stand for, or no handle can be made.
    /// Releasing a handle twice is this error, until its slot is used again.
    #[error(
        "invalid resource handle: it was released, this manager did not issue it, or the request takes nothing that a handle could stand for"
    )]
    InvalidHandle,

    /// The resource handle belongs to a different pool.
    #[error("resource handle belongs to pool {found}, expected pool {expected}")]
    WrongPool { expected: u16, found: u16 },

    /// The resource handle points at a stale generation.
    #[error(
        "stale resource handle at index {index}: handle generation {handle_generation}, live generation {live_generation}"
    )]
    StaleHandle {
        index: u32,
        handle_generation: u32,
        live_generation: u32,
    },
}

/// Exactly why a request was refused. Nothing has changed.
#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ResourceRefusal {
    /// The pool does not have enough chunks.
    #[error("not enough chunks for {kind:?}: requested {requested}, available {available}")]
    NotEnough {
        kind: ResourceKind,
        requested: u32,
        available: u32,
    },

    /// The selector names an operation that does not take anything, so there is nothing a
    /// handle could stand for.
    #[error("{op:?} on {kind:?} is not an allocation: its effect is {effect:?}")]
    NotAnAllocation {
        kind: ResourceKind,
        op: ResourceOp,
        effect: ResourceEffect,
    },

    /// Adding the chunks would take the counter past `u32::MAX`.
    #[error("the {kind:?} counter is at {current} and cannot take {added} more chunks")]
    CounterOverflow {
        kind: ResourceKind,
        current: u32,
        added: u32,
    },

    /// Every slot index or generation has been used.
    #[error("the manager has no handles left to issue")]
    HandlesExhausted,

    /// The check word of the handle cannot be made, as with more than 12 low bits.
    #[error("the check word of the handle cannot be made")]
    CheckWord(#[source] TagError),
}

impl From<ResourceRefusal> for ResourceError {
    fn from(refusal: ResourceRefusal) -> Self {
        match refusal {
            ResourceRefusal::NotEnough {
                kind,
                requested,
                available,
            } => Self::NotEnough {
                kind,
                requested,
                available,
            },
            ResourceRefusal::CounterOverflow {
                kind,
                current,
                added,
            } => Self::NotEnough {
                kind,
                requested: added,
                available: u32::MAX - current,
            },
            ResourceRefusal::NotAnAllocation { .. }
            | ResourceRefusal::HandlesExhausted
            | ResourceRefusal::CheckWord(_) => Self::InvalidHandle,
        }
    }
}

/// Major resource type; maps naturally into the 4-bit trait field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    /// RAM-backed chunk.
    Ram = 1,
    /// Storage-backed chunk.
    Storage = 2,
    /// File patch/change request chunk.
    FilePatch = 3,
    /// Network/request chunk.
    Network = 4,
}

/// Chunk class; maps naturally into the 4-bit implementation field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChunkClass {
    /// 4 KiB chunk.
    K4 = 1,
    /// 64 KiB chunk.
    K64 = 2,
    /// 2 MiB chunk.
    M2 = 3,
}

impl ChunkClass {
    /// Size in bytes.
    pub const fn bytes(self) -> usize {
        match self {
            Self::K4 => 4 * 1024,
            Self::K64 => 64 * 1024,
            Self::M2 => 2 * 1024 * 1024,
        }
    }
}

/// Resource operation; maps into the 8-bit function selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceOp {
    /// Allocate chunks.
    Allocate = 1,
    /// Release chunks.
    Release = 2,
    /// Grow allocation.
    Grow = 3,
    /// Shrink allocation.
    Shrink = 4,
    /// Commit RAM chunk to storage/file patch.
    Commit = 5,
}

/// What a [`ResourceOp`] does to the chunks of a [`ResourceKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceEffect {
    /// Takes chunks out of the available ones. Fails if there are not enough.
    Acquire,
    /// Puts chunks back into the available ones.
    Relinquish,
    /// Adds chunks to the work that is pending. Nothing available is used up.
    Enqueue,
    /// Means nothing for this kind.
    Unsupported,
}

impl ResourceOp {
    /// What this operation does to the chunks of `kind`.
    pub const fn effect_on(self, kind: ResourceKind) -> ResourceEffect {
        // Every pair is written out: a new kind or operation does not compile until somebody
        // has decided what it does.
        match (kind, self) {
            (ResourceKind::Ram | ResourceKind::Storage, Self::Allocate | Self::Grow) => {
                ResourceEffect::Acquire
            }
            (ResourceKind::Ram | ResourceKind::Storage, Self::Release | Self::Shrink) => {
                ResourceEffect::Relinquish
            }
            (ResourceKind::Ram | ResourceKind::Storage, Self::Commit) => {
                ResourceEffect::Unsupported
            }
            (ResourceKind::FilePatch | ResourceKind::Network, Self::Commit) => {
                ResourceEffect::Enqueue
            }
            (
                ResourceKind::FilePatch | ResourceKind::Network,
                Self::Allocate | Self::Release | Self::Grow | Self::Shrink,
            ) => ResourceEffect::Unsupported,
        }
    }
}

/// A selector describing a resource command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceSelector {
    /// Resource kind.
    pub kind: ResourceKind,
    /// Chunk class.
    pub class: ChunkClass,
    /// Operation.
    pub op: ResourceOp,
    /// Software scheduling hint.
    pub hint: PortHint,
}

impl ResourceSelector {
    /// Pack this resource selector into a 4/4/8 selector word.
    pub const fn selector_word(self) -> SelectorWord {
        SelectorWord::new(self.kind as u8, self.class as u8, self.op as u8)
    }

    /// What this selector's operation does to the chunks of its kind.
    pub const fn effect(self) -> ResourceEffect {
        self.op.effect_on(self.kind)
    }
}

/// A simple pool of consumable chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePool {
    /// Available RAM chunks.
    pub ram_chunks: u32,
    /// Available storage chunks.
    pub storage_chunks: u32,
    /// Pending file patch chunks.
    pub file_patch_chunks: u32,
    /// Pending network chunks.
    pub network_chunks: u32,
}

impl ResourcePool {
    /// Create a resource pool.
    pub const fn new(ram_chunks: u32, storage_chunks: u32) -> Self {
        Self {
            ram_chunks,
            storage_chunks,
            file_patch_chunks: 0,
            network_chunks: 0,
        }
    }

    fn count(&self, kind: ResourceKind) -> u32 {
        match kind {
            ResourceKind::Ram => self.ram_chunks,
            ResourceKind::Storage => self.storage_chunks,
            ResourceKind::FilePatch => self.file_patch_chunks,
            ResourceKind::Network => self.network_chunks,
        }
    }

    fn count_mut(&mut self, kind: ResourceKind) -> &mut u32 {
        match kind {
            ResourceKind::Ram => &mut self.ram_chunks,
            ResourceKind::Storage => &mut self.storage_chunks,
            ResourceKind::FilePatch => &mut self.file_patch_chunks,
            ResourceKind::Network => &mut self.network_chunks,
        }
    }

    /// The counter of `kind` after `effect`, or why it cannot be done. Changes nothing.
    fn after(
        &self,
        kind: ResourceKind,
        effect: ResourceEffect,
        chunks: u32,
    ) -> Result<u32, ResourceRefusal> {
        let current = self.count(kind);
        match effect {
            ResourceEffect::Acquire => take(current, kind, chunks),
            ResourceEffect::Relinquish | ResourceEffect::Enqueue => put(current, kind, chunks),
            ResourceEffect::Unsupported => Ok(current),
        }
    }

    /// The counter of `kind` after taking back an `effect` of the same `chunks`.
    fn after_undoing(
        &self,
        kind: ResourceKind,
        effect: ResourceEffect,
        chunks: u32,
    ) -> Result<u32, ResourceRefusal> {
        let current = self.count(kind);
        match effect {
            ResourceEffect::Acquire => put(current, kind, chunks),
            ResourceEffect::Relinquish | ResourceEffect::Enqueue => take(current, kind, chunks),
            ResourceEffect::Unsupported => Ok(current),
        }
    }
}

/// Event produced by the scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceEvent {
    /// Selector that executed.
    pub selector: SelectorWord,
    /// Human-readable description.
    pub detail: String,
}

/// Chunk scheduler. It models the “pointer dispatches resource stuff” idea.
#[derive(Debug, Default)]
pub struct ResourceScheduler;

impl ResourceScheduler {
    /// Dispatch a resource operation.
    ///
    /// The pool is the caller's, and so is the pairing: `Release` and `Shrink` add the chunks
    /// they are told to add. An operation that means nothing for the kind is an event that says
    /// so and changes nothing. An error changes nothing either.
    ///
    /// A counter that would go past `u32::MAX` is [`NotEnough`](ResourceError::NotEnough) with
    /// the room that is left. [`try_dispatch`](Self::try_dispatch) tells the two apart.
    pub fn dispatch(
        pool: &mut ResourcePool,
        selector: ResourceSelector,
        chunks: u32,
    ) -> ResourceResult<ResourceEvent> {
        Ok(Self::try_dispatch(pool, selector, chunks)?)
    }

    /// The same as [`dispatch`](Self::dispatch), with the exact reason of a refusal.
    pub fn try_dispatch(
        pool: &mut ResourcePool,
        selector: ResourceSelector,
        chunks: u32,
    ) -> Result<ResourceEvent, ResourceRefusal> {
        let effect = selector.effect();
        *pool.count_mut(selector.kind) = pool.after(selector.kind, effect, chunks)?;
        let name = match selector.kind {
            ResourceKind::Ram => "RAM",
            ResourceKind::Storage => "storage",
            ResourceKind::FilePatch => "file patch",
            ResourceKind::Network => "network",
        };
        let detail = match (effect, selector.kind) {
            (ResourceEffect::Acquire, _) => format!(
                "allocated {chunks} {name} chunks of {} bytes",
                selector.class.bytes()
            ),
            (ResourceEffect::Relinquish, _) => format!("released {chunks} {name} chunks"),
            (ResourceEffect::Enqueue, ResourceKind::Network) => {
                format!("queued {chunks} {name} chunks")
            }
            (ResourceEffect::Enqueue, _) => format!("committed {chunks} {name} chunks"),
            (ResourceEffect::Unsupported, _) => {
                "operation accepted as no-op for this resource kind".into()
            }
        };
        Ok(event(selector, detail))
    }
}

fn take(available: u32, kind: ResourceKind, requested: u32) -> Result<u32, ResourceRefusal> {
    available
        .checked_sub(requested)
        .ok_or(ResourceRefusal::NotEnough {
            kind,
            requested,
            available,
        })
}

fn put(current: u32, kind: ResourceKind, added: u32) -> Result<u32, ResourceRefusal> {
    current
        .checked_add(added)
        .ok_or(ResourceRefusal::CounterOverflow {
            kind,
            current,
            added,
        })
}

fn event(selector: ResourceSelector, detail: String) -> ResourceEvent {
    ResourceEvent {
        selector: selector.selector_word(),
        detail,
    }
}

use core::{marker::PhantomData, num::NonZeroUsize};
use petr_core::{Key, TagError};

/// Opaque handle to a resource allocation.
///
/// It is a plain value: copies all stand for the one allocation, and the first of them to be
/// released ends it for the others. Dropping it does nothing.
///
/// `{:?}` leaves the check word out: with the other fields it gives the key of the manager.
/// [`check_word`](Self::check_word) gives it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceHandle<const LOW_BITS: usize = 4> {
    pool_id: u16,
    index: u32,
    generation: u32,
    serial: u64,
    selector: SelectorWord,
    chunks: u32,
    check: NonZeroUsize,
    _marker: PhantomData<[(); LOW_BITS]>,
}

impl<const LOW_BITS: usize> core::fmt::Debug for ResourceHandle<LOW_BITS> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ResourceHandle")
            .field("pool_id", &self.pool_id)
            .field("index", &self.index)
            .field("generation", &self.generation)
            .field("serial", &self.serial)
            .field("selector", &self.selector)
            .field("chunks", &self.chunks)
            .field("check", &format_args!("<hidden>"))
            .finish()
    }
}

impl<const LOW_BITS: usize> ResourceHandle<LOW_BITS> {
    /// Pool id encoded in this handle.
    pub const fn pool_id(self) -> u16 {
        self.pool_id
    }
    /// Slot index.
    pub const fn index(self) -> u32 {
        self.index
    }
    /// Slot generation: the low 32 bits of the number of the allocation. The manager compares
    /// the whole number, so a handle does not become good again when these come round.
    pub const fn generation(self) -> u32 {
        self.generation
    }
    /// Resource selector.
    pub const fn selector(self) -> SelectorWord {
        self.selector
    }
    /// Number of chunks represented by this handle.
    pub const fn chunks(self) -> u32 {
        self.chunks
    }
    /// Masked verification word.
    pub const fn check_word(self) -> NonZeroUsize {
        self.check
    }
    /// Test helper for forged handles. Only the generation that the handle claims is changed,
    /// so no manager accepts the result unless the generation is the one it had.
    pub const fn with_generation(self, generation: u32) -> Self {
        Self { generation, ..self }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ResourceAllocation<const LOW_BITS: usize> {
    kind: ResourceKind,
    class: ChunkClass,
    effect: ResourceEffect,
    chunks: u32,
    serial: u64,
    selector: SelectorWord,
    check: NonZeroUsize,
    committed: bool,
}

// Printed with the manager. The check word is left out, as in `ResourceHandle`.
impl<const LOW_BITS: usize> core::fmt::Debug for ResourceAllocation<LOW_BITS> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ResourceAllocation")
            .field("kind", &self.kind)
            .field("class", &self.class)
            .field("effect", &self.effect)
            .field("chunks", &self.chunks)
            .field("serial", &self.serial)
            .field("selector", &self.selector)
            .field("check", &format_args!("<hidden>"))
            .field("committed", &self.committed)
            .finish()
    }
}

/// A generation-checked, chunk-oriented resource manager.
///
/// At every moment, for RAM and storage, the available chunks and those of the live handles
/// add up to what the pool began with. For file patches and network requests the counter is
/// what the pool began with and those of the live handles.
#[derive(Debug)]
pub struct ResourceManager<const LOW_BITS: usize = 4> {
    key: Key<LOW_BITS>,
    pool_id: u16,
    pool: ResourcePool,
    allocations: Vec<Option<ResourceAllocation<LOW_BITS>>>,
    free: Vec<usize>,
    last_serial: u64,
}

impl<const LOW_BITS: usize> ResourceManager<LOW_BITS> {
    /// Create a manager with deterministic keying.
    pub fn with_key(pool_id: u16, pool: ResourcePool, key: Key<LOW_BITS>) -> Self {
        Self {
            key,
            pool_id,
            pool,
            allocations: Vec::new(),
            free: Vec::new(),
            last_serial: 0,
        }
    }

    /// Create a manager with an OS-random key when available.
    pub fn new_randomized(pool_id: u16, pool: ResourcePool) -> Self {
        Self::with_key(pool_id, pool, Key::random())
    }

    /// Available pool snapshot.
    pub fn pool(&self) -> &ResourcePool {
        &self.pool
    }

    /// Acquire chunks of a kind, and leave out the operation: `Allocate` for RAM and storage,
    /// `Commit` for file patches and network requests. There is no invalid combination.
    pub fn acquire(
        &mut self,
        kind: ResourceKind,
        class: ChunkClass,
        chunks: u32,
    ) -> ResourceResult<ResourceHandle<LOW_BITS>> {
        let op = match kind {
            ResourceKind::Ram | ResourceKind::Storage => ResourceOp::Allocate,
            ResourceKind::FilePatch | ResourceKind::Network => ResourceOp::Commit,
        };
        self.allocate(
            ResourceSelector {
                kind,
                class,
                op,
                hint: PortHint::Dispatch,
            },
            chunks,
        )
    }

    /// Allocate chunks and return a generation-checked handle.
    ///
    /// The selector's effect has to be [`Acquire`](ResourceEffect::Acquire) or
    /// [`Enqueue`](ResourceEffect::Enqueue); any other is
    /// [`InvalidHandle`](ResourceError::InvalidHandle), because no handle could stand for it.
    /// [`try_allocate`](Self::try_allocate) says which operation it was. `Grow` makes an allocation of its
    /// own with its own handle; it does not enlarge another one. A request for no chunks is
    /// granted and its handle is released like any other.
    ///
    /// An error leaves the pool and all allocations as they were.
    pub fn allocate(
        &mut self,
        selector: ResourceSelector,
        chunks: u32,
    ) -> ResourceResult<ResourceHandle<LOW_BITS>> {
        Ok(self.try_allocate(selector, chunks)?)
    }

    /// The same as [`allocate`](Self::allocate), with the exact reason of a refusal.
    pub fn try_allocate(
        &mut self,
        selector: ResourceSelector,
        chunks: u32,
    ) -> Result<ResourceHandle<LOW_BITS>, ResourceRefusal> {
        let effect = selector.effect();
        match effect {
            ResourceEffect::Acquire | ResourceEffect::Enqueue => {}
            ResourceEffect::Relinquish | ResourceEffect::Unsupported => {
                return Err(ResourceRefusal::NotAnAllocation {
                    kind: selector.kind,
                    op: selector.op,
                    effect,
                });
            }
        }

        // Everything that can fail comes before the first change.
        let counter = self.pool.after(selector.kind, effect, chunks)?;
        let index = self.free.last().copied().unwrap_or(self.allocations.len());
        let handle_index = u32::try_from(index).map_err(|_| ResourceRefusal::HandlesExhausted)?;
        let selector_word = selector.selector_word();
        let (serial, check) = self.next_check(index, selector, chunks)?;

        *self.pool.count_mut(selector.kind) = counter;
        self.last_serial = serial;
        let allocation = ResourceAllocation {
            kind: selector.kind,
            class: selector.class,
            effect,
            chunks,
            serial,
            selector: selector_word,
            check,
            committed: false,
        };
        if self.free.pop().is_some() {
            self.allocations[index] = Some(allocation);
        } else {
            self.allocations.push(Some(allocation));
        }
        Ok(ResourceHandle {
            pool_id: self.pool_id,
            index: handle_index,
            generation: serial as u32,
            serial,
            selector: selector_word,
            chunks,
            check,
            _marker: PhantomData,
        })
    }

    /// The number of the next allocation and its check word. Changes nothing.
    fn next_check(
        &self,
        index: usize,
        selector: ResourceSelector,
        chunks: u32,
    ) -> Result<(u64, NonZeroUsize), ResourceRefusal> {
        let tag = (selector.op as usize) & petr_core::LowTagLayout::<LOW_BITS>::LOW_MASK;
        let mut serial = self.last_serial;
        loop {
            serial = serial
                .checked_add(1)
                .ok_or(ResourceRefusal::HandlesExhausted)?;
            // Zero is never a generation.
            if serial as u32 == 0 {
                continue;
            }
            let addr = self.pseudo_addr(index, serial as u32, selector.selector_word(), chunks);
            match self.key.mask_addr(addr, tag) {
                Ok(check) => return Ok((serial, check)),
                // This number happens to cancel the key out. The next one does not.
                Err(TagError::NullAddress) => {}
                Err(error) => return Err(ResourceRefusal::CheckWord(error)),
            }
        }
    }

    /// Validate a handle and return its slot index.
    pub fn validate(&self, handle: ResourceHandle<LOW_BITS>) -> ResourceResult<usize> {
        if handle.pool_id != self.pool_id {
            return Err(ResourceError::WrongPool {
                expected: self.pool_id,
                found: handle.pool_id,
            });
        }
        let index = handle.index as usize;
        let Some(slot) = self.allocations.get(index) else {
            return Err(ResourceError::InvalidHandle);
        };
        let Some(allocation) = slot.as_ref() else {
            return Err(ResourceError::InvalidHandle);
        };
        if allocation.serial as u32 != handle.generation {
            return Err(ResourceError::StaleHandle {
                index: handle.index,
                handle_generation: handle.generation,
                live_generation: allocation.serial as u32,
            });
        }
        if allocation.serial != handle.serial
            || allocation.check != handle.check
            || allocation.selector != handle.selector
            || allocation.chunks != handle.chunks
        {
            return Err(ResourceError::InvalidHandle);
        }
        let expected = self.pseudo_addr(index, handle.generation, handle.selector, handle.chunks);
        let revealed = self
            .key
            .reveal_addr(handle.check)
            .map_err(|_| ResourceError::InvalidHandle)?;
        if revealed != expected {
            return Err(ResourceError::InvalidHandle);
        }
        Ok(index)
    }

    /// Mark an allocation as committed, useful for file patch / storage handoff flows.
    ///
    /// It moves no chunks and may be repeated. The handle still has to be released.
    pub fn commit(&mut self, handle: ResourceHandle<LOW_BITS>) -> ResourceResult<ResourceEvent> {
        let index = self.validate(handle)?;
        let allocation = self.allocations[index]
            .as_mut()
            .expect("validated allocation");
        allocation.committed = true;
        Ok(ResourceEvent {
            selector: allocation.selector,
            detail: format!(
                "committed {} {:?} {:?} chunks",
                allocation.chunks, allocation.kind, allocation.class
            ),
        })
    }

    /// End an allocation: chunks that were acquired become available again, work that was
    /// queued is no longer pending. Every copy of the handle is refused from then on.
    pub fn release(&mut self, handle: ResourceHandle<LOW_BITS>) -> ResourceResult<ResourceEvent> {
        let index = self.validate(handle)?;
        let slot = &mut self.allocations[index];
        let allocation = slot.as_ref().expect("validated allocation");
        // Checked before the slot is emptied. It cannot fail while the manager alone changes
        // the pool; if it did, the allocation would still be there.
        *self.pool.count_mut(allocation.kind) =
            self.pool
                .after_undoing(allocation.kind, allocation.effect, allocation.chunks)?;
        let allocation = slot.take().expect("validated allocation");
        self.free.push(index);
        Ok(ResourceEvent {
            selector: allocation.selector,
            detail: format!(
                "released {} {:?} chunks",
                allocation.chunks, allocation.kind
            ),
        })
    }

    fn pseudo_addr(
        &self,
        index: usize,
        generation: u32,
        selector: SelectorWord,
        chunks: u32,
    ) -> usize {
        let raw = ((self.pool_id as u64) << 48)
            ^ ((index as u64 + 1) << 24)
            ^ ((generation as u64) << 8)
            ^ selector.raw() as u64
            ^ ((chunks as u64) << 16);
        // Where an address has 32 bits, the upper half is folded in; the pool id is there.
        let raw = if usize::BITS < 64 {
            (raw ^ (raw >> 32)) as usize
        } else {
            raw as usize
        };
        let clean = raw & petr_core::LowTagLayout::<LOW_BITS>::CLEAN_MASK;
        if clean == 0 {
            petr_core::LowTagLayout::<LOW_BITS>::ALIGN << 10
        } else {
            clean
        }
    }
}

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(test)]
mod tests {
    use super::*;

    const RAM: ResourceSelector = ResourceSelector {
        kind: ResourceKind::Ram,
        class: ChunkClass::K4,
        op: ResourceOp::Allocate,
        hint: PortHint::Load,
    };

    fn manager() -> ResourceManager {
        ResourceManager::with_key(1, ResourcePool::new(2, 0), Key::from_seed(1))
    }

    #[test]
    fn a_handle_does_not_become_good_again_when_generations_come_round() {
        let mut m = manager();
        let old = m.allocate(RAM, 2).unwrap();
        m.release(old).unwrap();
        // As after 2^32 - 1 further allocations.
        m.last_serial = u32::MAX as u64;
        let later = m.allocate(RAM, 2).unwrap();
        // Zero was left out, so this is the same generation in the same slot.
        assert_eq!(later.generation(), old.generation());
        assert_eq!(later.index(), old.index());
        assert_eq!(m.release(old), Err(ResourceError::InvalidHandle));
        assert_eq!(m.pool().ram_chunks, 0);
        m.release(later).unwrap();
        assert_eq!(m.pool().ram_chunks, 2);
    }

    /// Every other input of the check word is printed, so the word would give the mask.
    #[test]
    fn debug_output_does_not_give_the_key_away() {
        let mut m = manager();
        let handle = m.allocate(RAM, 2).unwrap();
        let address = m.pseudo_addr(0, handle.generation(), handle.selector(), handle.chunks());
        for text in [format!("{handle:?}"), format!("{m:?}"), format!("{m:#x?}")] {
            for number in text.split(|c: char| !c.is_ascii_alphanumeric()) {
                let parsed = match number.strip_prefix("0x") {
                    Some(hex) => usize::from_str_radix(hex, 16),
                    None => number.parse(),
                };
                if let Ok(word) = parsed {
                    let clean = word & petr_core::LowTagLayout::<4>::CLEAN_MASK;
                    assert_ne!(clean ^ address, m.key.mask(), "{text}");
                    assert_ne!(clean, m.key.mask(), "{text}");
                }
            }
            assert!(text.contains("check: <hidden>"), "{text}");
        }
    }

    #[test]
    fn the_last_number_is_the_last_allocation() {
        let mut m = manager();
        m.last_serial = u64::MAX - 1;
        let last = m.allocate(RAM, 1).unwrap();
        for _ in 0..2 {
            assert_eq!(m.allocate(RAM, 1), Err(ResourceError::InvalidHandle));
            assert_eq!(
                m.try_allocate(RAM, 1),
                Err(ResourceRefusal::HandlesExhausted)
            );
            assert_eq!(m.pool().ram_chunks, 1);
        }
        m.release(last).unwrap();
        assert_eq!(m.pool().ram_chunks, 2);
    }

    /// The pool is private to the manager, so this takes a test inside the crate: a release
    /// that cannot be booked keeps the allocation.
    #[test]
    fn a_release_that_cannot_be_booked_changes_nothing() {
        let mut m = manager();
        let handle = m.allocate(RAM, 2).unwrap();
        m.pool.ram_chunks = u32::MAX;
        assert_eq!(
            m.release(handle),
            Err(ResourceError::NotEnough {
                kind: ResourceKind::Ram,
                requested: 2,
                available: 0
            })
        );
        assert_eq!(m.pool.ram_chunks, u32::MAX);
        m.pool.ram_chunks = 0;
        m.release(handle).unwrap();
        assert_eq!(m.pool.ram_chunks, 2);
    }
}
