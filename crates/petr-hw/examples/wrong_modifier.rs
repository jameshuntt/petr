//! A pointer signed for one use and presented for another.
//!
//! `cargo run --example wrong_modifier`

use petr_core::TaggedNonNull;
use petr_hw::{PacModifier, SoftwarePac, SoftwarePacKey};

#[repr(align(16))]
struct Record(#[allow(dead_code)] u64);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut record = Record(42);
    let pointer = TaggedNonNull::<Record, 4>::from_mut(&mut record, 3)?;
    let key = SoftwarePacKey::from_seed(7);

    let token = SoftwarePac::sign(pointer, PacModifier::new(1), key);
    let same = SoftwarePac::authenticate(token, PacModifier::new(1), key)?;
    println!("the same use: {}", same == pointer.clean());
    if let Err(refused) = SoftwarePac::authenticate(token, PacModifier::new(2), key) {
        println!("another use: {refused}");
    }
    Ok(())
}
