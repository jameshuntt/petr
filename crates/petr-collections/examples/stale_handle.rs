//! A handle after its value was removed, and after its place was used again.
//!
//! `cargo run --example stale_handle`

use petr_collections::KeyedArena;
use petr_core::{ProphecyBits, SelectorWord};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Metadata that a handle carries; here it is empty.
    let (selector, prophecy) = (SelectorWord::new(0, 0, 0), ProphecyBits::unpack(0));
    let mut arena = KeyedArena::<String, 0>::new_randomized();

    let first = arena.insert("one".into(), 0, selector, prophecy)?;
    println!("{}", arena.get(first)?);
    arena.remove(first)?;
    if let Err(refused) = arena.get(first) {
        println!("refused: {refused}");
    }

    let second = arena.insert("two".into(), 0, selector, prophecy)?;
    println!("{}", arena.get(second)?);
    if let Err(refused) = arena.get(first) {
        println!("refused: {refused}");
    }
    Ok(())
}
