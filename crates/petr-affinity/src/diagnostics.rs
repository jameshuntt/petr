//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTAF`.

use crate::AffinityError;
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
    "PTAF" "petr-affinity" "{}"
    AffinityError {
        1 "empty-cpu-set" EmptyCpuSet =>
            "name at least one CPU",
        2 "discovery-unavailable" DiscoveryUnavailable =>
            "name the CPUs with CpuSet::new or CpuSet::from_count",
        3 "cpu-not-allowed" CpuNotAllowed(cpu) =>
            "require a CPU of the set, or prefer this one",
        4 "cpu-busy" CpuBusy(cpu) =>
            "wait until it is free, or prefer it instead of requiring it",
        5 "pinning-unsupported" PinningUnsupported =>
            "build with the feature core-affinity, or go on without pinning",
        6 "pinning-failed" PinningFailed(cpu) =>
            "the thread is as it was; use a CPU of CpuSet::system_visible, or go on without pinning",
    }
}
