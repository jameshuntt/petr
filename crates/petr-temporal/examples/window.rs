//! A grant that is good at some ticks, and one that has ended.
//!
//! `cargo run --example window`

use petr_temporal::{Authority, TemporalError, Tick, Window};

fn main() -> Result<(), TemporalError> {
    // Open at ticks 0 and 2 of every four.
    let window = Window::new(4, 0b0101, 0)?;
    let open: Vec<u64> = (0..8).filter(|tick| window.eligible(Tick(*tick))).collect();
    println!("open at {open:?}");

    let mut authority = Authority::new(1);
    let grant = authority.issue(window);
    println!("tick 6: {}", authority.validate(grant, Tick(6)).is_ok());
    if let Err(refused) = authority.validate(grant, Tick(7)) {
        println!("refused: {refused}");
    }
    authority.transition()?; // ends everything that was issued
    if let Err(refused) = authority.validate(grant, Tick(8)) {
        println!("refused: {refused}");
    }
    Ok(())
}
