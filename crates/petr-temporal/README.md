<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-temporal

Temporal execution primitives for PETR.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.2 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | `unsafe` is not written in the source; `#![deny(unsafe_code)]` |
| Dependencies | `petr-core`, `thiserror` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-temporal> |

## Use

```toml
[dependencies]
petr-temporal = "0.2.2"
```

## Example

`examples/window.rs`:

```rust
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
```

`cargo run --example window` prints:

```text
open at [0, 2, 4, 6]
tick 6: true
refused: capability is not eligible at logical tick 7
refused: temporal authority generation has expired
```

## Features

| Feature | Turns on |
| --- | --- |
| `liaise` | the dependency `liaise` |

## Public items

| Kind | Names |
| --- | --- |
| Structs | `Authority`, `CyclicExecutive`, `PhaseClock`, `PhaseId`, `PhaseTask`, `ScheduleTick`, `StepReport`, `TemporalCapability`, `TemporalPointerAuthority`, `TemporalPointerHandle`, `Tick`, `Window` |
| Enums | `IdleStrategy`, `MissedWindowPolicy`, `TemporalError`, `TraceEventKind` |
| Type aliases | `TaskBody` |

## Errors

| Type | Variants |
| --- | --- |
| `TemporalError` | `InvalidPeriod`, `EmptyWindow`, `BitsOutsidePeriod`, `PhaseCountTooLarge`, `WrongDomain`, `ExpiredAuthority`, `PhaseMismatch`, `NotEligible`, `MissedSlots`, `Tag` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTTM0001` | invalid-period |
| `PTTM0002` | empty-window |
| `PTTM0003` | bits-outside-period |
| `PTTM0004` | phase-count-too-large |
| `PTTM0005` | wrong-domain |
| `PTTM0006` | expired-authority |
| `PTTM0007` | phase-mismatch |
| `PTTM0008` | not-eligible |
| `PTTM0009` | missed-slots |
| `PTTM0010` | tag |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| A window is open where its mask says. | `tests/limits.rs::a_window_is_open_where_the_mask_says` |
| What was issued before a transition is never accepted after it. | `tests/temporal.rs::generation_prevents_phase_revival`, `tests/temporal.rs::generation_capability_does_not_revive` |
| A task that panics does not run twice in its slot. | `tests/limits.rs::a_task_that_panics_does_not_run_twice_in_its_slot` |

## Limitations

- Tasks run on the thread that calls `step`.
- An authority does not know its clone: give each one a domain of its own.
- A pointer authority checks phase and generation; whether the value is still there it cannot know.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-temporal

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
