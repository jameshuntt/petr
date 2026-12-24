//! Collections that store tagged/keyed/selector-bearing handles.
//!
//! # Stale handles
//!
//! [`KeyedArena`], [`PagedKeyedArena`] and [`TaggedSlab`] give every occupant of a slot a 32-bit
//! generation. **A handle is good for the entry it was issued for and for no later one,
//! however many entries come after it.** A slot that has used its last generation is retired:
//! it stays vacant and another slot is taken. The same holds for the page handles of
//! [`PagedKeyedArena`].
//!
//! That is a promise about one collection. What it does not cover:
//!
//! * Handles of another collection. The arenas refuse them by the key and the address, so they
//!   may be accepted if both arenas have the same key *and* the memory of the one was given to
//!   the other: use [`KeyedArena::new_randomized`]. [`TaggedSlab`] has no key and compares only
//!   index and generation.
//! * Forged handles. The check word is not a cryptographic authentication.
#![forbid(unsafe_code)]

#[cfg(feature = "liaise")]
mod diagnostics;
pub mod dispatch_vec;
pub mod encoded_handle;
pub mod engine;
mod generations;
mod handle_traits;
pub mod keyed_arena;
pub mod keyed_dispatch_vec;
pub mod keyed_vec;
pub mod paged_keyed_arena;
pub mod slab;
pub mod tagged_vec;

pub use dispatch_vec::*;
pub use encoded_handle::*;
pub use engine::*;
pub use keyed_arena::*;
pub use keyed_dispatch_vec::*;
pub use keyed_vec::*;
pub use paged_keyed_arena::*;
pub use slab::*;
pub use tagged_vec::*;

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
