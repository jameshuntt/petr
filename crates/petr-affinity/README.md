<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-affinity

CPU placement policy for PETR.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | `unsafe` is not written in the source; `#![deny(unsafe_code)]` |
| Dependencies | `thiserror` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-affinity> |

## Use

```toml
[dependencies]
petr-affinity = "0.2.1"
```

## Example

`examples/placement.rs`:

```rust
//! A CPU chosen by a fixed rule, and one that is required and taken.
//!
//! `cargo run --example placement`

use petr_affinity::{AffinityError, CpuId, CpuSet, Placement};

fn main() -> Result<(), AffinityError> {
    let allowed = CpuSet::from_count(4)?;
    let occupied = [CpuId(0), CpuId(2)];
    for placement in [
        Placement::Any,
        Placement::Prefer(CpuId(3)),
        Placement::Prefer(CpuId(2)), // taken: the lowest free one
        Placement::Require(CpuId(2)),
    ] {
        match placement.resolve(&allowed, &occupied) {
            Ok(cpu) => println!("{placement:?}: {cpu:?}"),
            Err(refused) => println!("{placement:?}: refused, {refused}"),
        }
    }
    Ok(())
}
```

`cargo run --example placement` prints:

```text
Any: Some(CpuId(1))
Prefer(CpuId(3)): Some(CpuId(3))
Prefer(CpuId(2)): Some(CpuId(1))
Require(CpuId(2)): refused, CPU 2 is already occupied
```

## Features

| Feature | Turns on |
| --- | --- |
| `core-affinity` | the dependency `core_affinity` |
| `liaise` | the dependency `liaise` |

## Public items

| Kind | Names |
| --- | --- |
| Structs | `CpuId`, `CpuSet` |
| Enums | `AffinityError`, `Placement` |
| Functions | `pin_current` |

## Errors

| Type | Variants |
| --- | --- |
| `AffinityError` | `EmptyCpuSet`, `DiscoveryUnavailable`, `CpuNotAllowed`, `CpuBusy`, `PinningUnsupported`, `PinningFailed` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTAF0001` | empty-cpu-set |
| `PTAF0002` | discovery-unavailable |
| `PTAF0003` | cpu-not-allowed |
| `PTAF0004` | cpu-busy |
| `PTAF0005` | pinning-unsupported |
| `PTAF0006` | pinning-failed |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| For every small set of CPUs the choice is the one the written rule gives. | `tests/refusals.rs::every_small_placement_is_as_the_rule_says` |
| A CPU that is taken is never chosen. | `tests/hardening.rs::deterministic_fallback_never_selects_an_occupied_cpu` |
| Pinning works or says that it does not. | `tests/refusals.rs::pinning_works_or_says_that_it_does_not` |

## Limitations

- `resolve` reserves nothing: the caller keeps the list of the CPUs that are taken.
- Pinning needs the feature `core-affinity`, and macOS does not pin.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-affinity

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
