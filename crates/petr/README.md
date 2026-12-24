<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr

`petr`: tagged pointer words and the tooling around them.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.88 |
| `no_std` | no |
| Unsafe code | forbidden: `#![forbid(unsafe_code)]` |
| Dependencies | `petr-affinity`, `petr-collections`, `petr-core`, `petr-dispatch`, `petr-execution`, `petr-math`, `petr-protection`, `petr-resource`, `petr-spatial`, `petr-temporal` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr> |

## Use

```toml
[dependencies]
petr = "0.2.1"
```

## Example

`examples/arena.rs`:

```rust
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
```

`cargo run --example arena` prints:

```text
one!
refused: arena slot 0 is vacant
two; the old handle: false
```

## Features

| Feature | Turns on |
| --- | --- |
| `core-affinity` | `petr-affinity/core-affinity`, `petr-execution/core-affinity` |
| `execution-adapters` | `petr-execution/adapters` |
| `hardware-experiments` | the dependency `petr-hw` |
| `serde` | `petr-core/serde`, `petr-collections/serde` |

## Public items

| Kind | Names |
| --- | --- |
| Modules | 45 |
| Structs | 92 |
| Enums | 30 |
| Type aliases | `TagResult`, `collections::KeyedArenaResult`, `collections::KeyedDispatchError`, `collections::KeyedDispatchHandle`, `collections::KeyedDispatchResult`, `dispatch::DenseOpFn`, `dispatch::DispatchResult`, `dispatch::OpFn`, `dispatch::TypedDenseOpFn`, `resource::ResourceResult`, `temporal::TaskBody` |
| Functions | 39 |
| Constants and statics | `hw::MTE_GRANULE_SIZE` (feature `hardware-experiments`) |
| Besides these | what `debug_without_bound!`, `handle_traits!` writes, which is not read |

## Errors

| Type | Variants |
| --- | --- |
| `TagError` | `LowBitsTooLarge`, `TagTooLarge`, `NullAddress`, `Misaligned`, `KeyRevealFailed`, `ZeroModulus`, `BadResidue` |
| `affinity::AffinityError` | `EmptyCpuSet`, `DiscoveryUnavailable`, `CpuNotAllowed`, `CpuBusy`, `PinningUnsupported`, `PinningFailed` |
| `collections::KeyedArenaError` | `BadIndex`, `Vacant`, `StaleGeneration`, `CheckMismatch`, `SelectorMismatch`, `ProphecyMismatch`, `RevealMismatch`, `CapacityExceeded`, `Tag` |
| `dispatch::DispatchError` | `OperationNotFound`, `InvalidInput`, `UnknownOperationType`, `MissingParam`, `InvalidContinuation` |
| `execution::ExecutionError` | `DuplicateHandler`, `UnknownHandler`, `UnknownDependency`, `SelfDependency`, `DependencyCycle`, `NoCpu`, `Affinity`, `Resource`, `ProtectionUnavailable`, `AuthorityTerminal` |
| `execution::observable_bridge::ObservableBridgeError` | `Encode` |
| `hw::MteError` | `InvalidTag`, `WrongAllocation`, `TagMismatch`, `ExpiredGeneration`, `NativeUnavailable`, `MisalignedRange`, `Enforcement` |
| `hw::PacError` | `NativeUnavailable`, `AuthenticationFailed` |
| `hw::ProtectionError` | `Unsupported` |
| `resource::ResourceError` | `NotEnough`, `InvalidHandle`, `WrongPool`, `StaleHandle` |
| `resource::ResourceRefusal` | `NotEnough`, `NotAnAllocation`, `CounterOverflow`, `HandlesExhausted`, `CheckWord` |
| `temporal::TemporalError` | `InvalidPeriod`, `EmptyWindow`, `BitsOutsidePeriod`, `PhaseCountTooLarge`, `WrongDomain`, `ExpiredAuthority`, `PhaseMismatch`, `NotEligible`, `MissedSlots`, `Tag` |

## Limitations

- It re-exports the crates of the family and has no behaviour of its own: each crate's README has its guarantees.
- Reading through a pointer made from a word is undefined behavior.

## Documents

- [CHANGELOG.md](CHANGELOG.md)

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
