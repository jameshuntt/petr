//! What a backend offers held against what is needed.
//!
//! `cargo run --example need`

use petr_protection::{ProtectionCapabilities, ProtectionRequirement, require};

fn main() {
    let backend = ProtectionCapabilities::AUTHENTICATION;
    for need in [
        ProtectionRequirement::None,
        ProtectionRequirement::Authentication,
        ProtectionRequirement::MemoryTagging,
    ] {
        match require(backend, need) {
            Ok(()) => println!("{need:?}: there"),
            Err(refused) => println!("refused: {refused}"),
        }
    }
}
