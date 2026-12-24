//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTRS`.

use crate::{ResourceError, ResourceRefusal};
use liaise::{ErrorRegistry, Liaise, LiaiseEvidence};

/// One table for each error: code, slug, variant and what to do about it. The match arms have no
/// wildcard, so a new variant does not compile until it has a code.
macro_rules! codes {
    ($prefix:literal $domain:literal $value:literal $($error:ident {
        $($code:literal $slug:literal $variant:ident
            $({ $($field:ident),+ })? $(($inner:ident))? => $help:literal,)+
    })+) => { $(
        impl ErrorRegistry for $error {
            const PREFIX: &'static str = $prefix;
            const ALL_CODES: &'static [u16] = &[$($code),+];
        }
        // Naming it runs the check that no code is there twice.
        const _: () = <$error as ErrorRegistry>::VALIDATE;

        impl Liaise for $error {
            fn code_id(&self) -> u16 {
                match self { $(Self::$variant { .. } => $code,)+ }
            }
            fn domain(&self) -> &'static str {
                $domain
            }
            fn slug(&self) -> &'static str {
                match self { $(Self::$variant { .. } => $slug,)+ }
            }
            fn message(&self) -> String {
                self.to_string()
            }
            fn help(&self) -> Option<&'static str> {
                Some(match self { $(Self::$variant { .. } => $help,)+ })
            }
            fn evidence(&self) -> Vec<LiaiseEvidence> {
                match self { $(Self::$variant $({ $($field),+ })? $(($inner))? => vec![
                    $($(LiaiseEvidence::new(stringify!($field), format!($value, $field)),)+)?
                    $(LiaiseEvidence::new(stringify!($inner), format!($value, $inner)),)?
                ],)+ }
            }
        }
    )+ };
}

codes! {
    "PTRS" "petr-resource" "{:?}"
    ResourceError {
        1 "not-enough" NotEnough { kind, requested, available } =>
            "nothing was taken; ask for less, or release something first",
        2 "invalid-handle" InvalidHandle =>
            "release a handle once and where it was issued; for a refused request, try_allocate gives the reason",
        3 "wrong-pool" WrongPool { expected, found } =>
            "give the handle to the manager with the pool id that was found",
        4 "stale-handle" StaleHandle { index, handle_generation, live_generation } =>
            "the allocation was released before and its slot belongs to another one",
    }
    ResourceRefusal {
        11 "request-not-enough" NotEnough { kind, requested, available } =>
            "nothing was taken; ask for less, or release something first",
        12 "not-an-allocation" NotAnAllocation { kind, op, effect } =>
            "allocate or grow RAM and storage, commit file patches and network requests; acquire picks the operation",
        13 "counter-overflow" CounterOverflow { kind, current, added } =>
            "nothing was added; release something first",
        14 "handles-exhausted" HandlesExhausted =>
            "make a new manager",
        15 "check-word" CheckWord(source) =>
            "use at most 12 low bits",
    }
}
