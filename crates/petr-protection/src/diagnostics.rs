//! Diagnostic codes for the errors (feature `liaise`). The errors and their text are the same with
//! and without it. The codes begin with `PTPR`.

use crate::ProtectionError;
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
    "PTPR" "petr-protection" "{:?}"
    ProtectionError {
        1 "unsupported" Unsupported { requirement, capabilities } =>
            "use a backend with the capability that is missing, or require less",
    }
}
