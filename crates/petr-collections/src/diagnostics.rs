//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTCO`.

use crate::KeyedArenaError;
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
    "PTCO" "petr-collections" "{}"
    KeyedArenaError {
        1 "bad-index" BadIndex { index } =>
            "the arena has no such slot: the handle is of another arena, or from before it was cleared",
        2 "vacant" Vacant { index } =>
            "the value was removed; the handle does not become good again",
        3 "stale-generation" StaleGeneration { index, handle_generation, live_generation } =>
            "the slot has another value now; use the handle that its insertion returned",
        4 "check-mismatch" CheckMismatch { index } =>
            "use the handle that the last change of the tag returned, in the arena that issued it",
        5 "selector-mismatch" SelectorMismatch { index } =>
            "use the handle that the last change of the selector returned",
        6 "prophecy-mismatch" ProphecyMismatch { index } =>
            "use the handle that the last change of the prophecy bits returned",
        7 "reveal-mismatch" RevealMismatch { index } =>
            "the handle belongs to an arena with another key",
        8 "capacity-exceeded" CapacityExceeded =>
            "an arena has 2^32 slots; use another one, or insert the value again to end its handles",
        9 "tag" Tag(source) =>
            "see the code of the source; nothing was inserted or changed",
    }
}
