//! Experimental hardware-backed pointer hardening for PETR.
//!
//! This crate is deliberately outside `petr-core`. The portable PETR contract
//! remains provenance-preserving software metadata. This crate maps clean PETR
//! pointers into two optional AArch64 mechanisms:
//!
//! - pointer authentication (PAC), and
//! - memory tagging (MTE).
//!
//! PAC and MTE both use architectural pointer bits. They therefore must not be
//! treated as extra storage for [`petr_core::SplitTaggedNonNull`]'s logical top
//! byte. The compatibility helpers always recover the clean, provenance-carrying
//! pointer first and keep PETR's software phase byte separate.
//!
//! The portable PAC/MTE models are useful for testing policy on any machine.
//! Native instructions are opt-in experiments and never participate in the
//! default PETR build.

#![deny(unsafe_op_in_unsafe_fn)]

/// `Debug` for a type with a `tagged` pointer: its word and the named fields, never the value, so
/// without a bound on it.
macro_rules! debug_without_bound {
    ($($name:ident: $($field:ident),+;)+) => { $(
        impl<T, const LOW_BITS: usize> core::fmt::Debug for $name<T, LOW_BITS> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("tagged", &format_args!("{:#x}", self.tagged.word()))
                    $(.field(stringify!($field), &self.$field))+
                    .finish()
            }
        }
    )+ };
}
pub(crate) use debug_without_bound;

pub mod capability;
pub mod compatibility;
#[cfg(feature = "liaise")]
mod diagnostics;
pub mod mte;
pub mod pac;

pub use capability::*;
pub use compatibility::*;
pub use mte::*;
pub use pac::*;

pub use petr_protection::{ProtectionCapabilities, ProtectionError, ProtectionRequirement};

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
