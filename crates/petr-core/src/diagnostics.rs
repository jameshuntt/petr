//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTCR`.

use crate::TagError;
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
    "PTCR" "petr-core" "{}"
    TagError {
        1 "low-bits-too-large" LowBitsTooLarge { bits, max } =>
            "use at most 12 low bits",
        2 "tag-too-large" TagTooLarge { tag, mask } =>
            "use a tag within the mask, or a layout with more low bits",
        3 "null-address" NullAddress =>
            "use the address of a value; for an address that equals the mask of the key, a tag other than zero",
        4 "misaligned" Misaligned { addr, align } =>
            "give the type an alignment of 2^LOW_BITS, as with #[repr(align(16))] for four bits, or use fewer low bits",
        5 "key-reveal-failed" KeyRevealFailed =>
            "reveal with the key that the pointer was made with",
        6 "zero-modulus" ZeroModulus =>
            "use a modulus of at least 1",
        7 "bad-residue" BadResidue { modulus, residue } =>
            "use a residue below the modulus",
    }
}
