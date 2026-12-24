//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTHW`.

use crate::{MteError, PacError};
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
    "PTHW" "petr-hw" "{}"
    PacError {
        1 "native-pac-unavailable" NativeUnavailable =>
            "use SoftwarePac; native_pac_active says whether the native one works here",
        2 "authentication-failed" AuthenticationFailed =>
            "do not use the pointer: the modifier, the tag or the key is not that of the signature",
    }
    MteError {
        11 "invalid-tag" InvalidTag =>
            "use a tag from 0 to 15",
        12 "wrong-allocation" WrongAllocation =>
            "validate the handle with the allocation that issued it",
        13 "tag-mismatch" TagMismatch =>
            "issue a new handle",
        14 "expired-generation" ExpiredGeneration =>
            "the allocation was tagged again; issue a new handle",
        15 "native-mte-unavailable" NativeUnavailable =>
            "build for Linux on AArch64 with the feature aarch64-mte, or use the model MteAllocation",
        16 "misaligned-range" MisalignedRange =>
            "use an address and a size that are multiples of 16",
        17 "enforcement" Enforcement(errno) =>
            "the kernel or the processor has no MTE; use the model MteAllocation",
    }
}
