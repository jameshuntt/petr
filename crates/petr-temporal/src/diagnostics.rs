//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTTM`.

use crate::TemporalError;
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
    "PTTM" "petr-temporal" "{}"
    TemporalError {
        1 "invalid-period" InvalidPeriod =>
            "use a period from 1 to 64, and a slot duration longer than zero",
        2 "empty-window" EmptyWindow =>
            "set at least one bit of the mask",
        3 "bits-outside-period" BitsOutsidePeriod =>
            "use only the lowest bits of the mask, as many as the period",
        4 "phase-count-too-large" PhaseCountTooLarge =>
            "use at most 256 phases, and for a task a phase below the count of the clock",
        5 "wrong-domain" WrongDomain =>
            "validate with the authority that issued it",
        6 "expired-authority" ExpiredAuthority =>
            "ask the authority to issue a new one",
        7 "phase-mismatch" PhaseMismatch { expected, found } =>
            "use it in the phase it was issued in, or issue a new one",
        8 "not-eligible" NotEligible { tick } =>
            "try again at a tick where the window is open",
        9 "missed-slots" MissedSlots { expected, observed } =>
            "nothing ran; set MissedWindowPolicy::Skip for one step to go on from here",
        10 "tag" Tag(source) =>
            "see the source: the domain has to fit in the low bits and the pointer has to be aligned for them",
    }
}
