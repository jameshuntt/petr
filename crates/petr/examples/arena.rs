//! A checked handle through the facade, and the same handle after its value is gone.
//!
//! `cargo run --example arena`

use petr::collections::KeyedArena;
use petr::core::{ProphecyBits, SelectorWord};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The selector and the prophecy bits are metadata that a handle carries; here they are empty.
    let (selector, prophecy) = (SelectorWord::new(0, 0, 0), ProphecyBits::unpack(0));
    let mut arena = KeyedArena::<String, 0>::new_randomized();

    let first = arena.insert("one".into(), 0, selector, prophecy)?;
    arena.get_mut(first)?.push('!');
    println!("{}", arena.get(first)?);

    arena.remove(first)?;
    if let Err(refused) = arena.get(first) {
        println!("refused: {refused}");
    }
    // The place is used again, and the old handle still does not reach it.
    let second = arena.insert("two".into(), 0, selector, prophecy)?;
    println!(
        "{}; the old handle: {}",
        arena.get(second)?,
        arena.get(first).is_ok()
    );
    Ok(())
}
