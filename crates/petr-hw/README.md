<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-hw

Experimental hardware-backed pointer hardening for PETR.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.2 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | `unsafe` is written 30 times, in `src/mte.rs`, `src/pac.rs` |
| Dependencies | `petr-core`, `petr-protection`, `thiserror` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-hw> |

## Use

```toml
[dependencies]
petr-hw = "0.2.2"
```

## Example

`examples/hardware_model.rs`:

```rust
//! A tagged pointer signed and checked by the software models. It prints nothing.

use std::ptr::NonNull;

use petr_core::TaggedNonNull;
use petr_hw::{MteAllocation, MteTag, PacModifier, SoftwarePac, SoftwarePacKey};

#[repr(align(16))]
struct Record(u64);

fn main() {
    let mut record = Record(42);
    let tagged = TaggedNonNull::<Record, 4>::new(NonNull::from(&mut record), 3).unwrap();

    let modifier = PacModifier::from_components(3, 1, 0);
    let pac = SoftwarePac::sign(tagged, modifier, SoftwarePacKey::from_seed(7));
    let _ = SoftwarePac::authenticate(pac, modifier, SoftwarePacKey::from_seed(7)).unwrap();

    let mte = MteAllocation::new(tagged, MteTag::new(9).unwrap());
    let _ = mte.validate(mte.issue()).unwrap();

    assert_eq!(record.0, 42);
}
```

## What it refuses

`examples/wrong_modifier.rs`:

```rust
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
```

`cargo run --example wrong_modifier` prints:

```text
the same use: true
another use: pointer authentication failed
```

## Features

| Feature | Turns on |
| --- | --- |
| `aarch64-mte` |  |
| `aarch64-pac` |  |
| `liaise` | the dependency `liaise` |

## Public items

| Kind | Names |
| --- | --- |
| Modules | `capability`, `compatibility`, `mte`, `pac` |
| Structs | `MteAllocation`, `MteHandle`, `MteTag`, `NativePacToken`, `PacModifier`, `ProtectionCapabilities`, `SoftwarePac`, `SoftwarePacKey`, `SoftwarePacToken`, `SplitHardwareView` |
| Enums | `MteError`, `PacError`, `ProtectionBackend`, `ProtectionError`, `ProtectionRequirement` |
| Functions | `backend_capabilities`, `enable_mte_enforcement_sync`, `hardware_base`, `insert_random_tag`, `native_mte_compiled`, `native_pac_active`, `native_pac_compiled`, `require_backend`, `set_mem_tag`, `split_hardware_view`, `tag_range`, `tag_range_fast` |
| Constants and statics | `MTE_GRANULE_SIZE` |
| Besides these | what `debug_without_bound!` writes, which is not read |

## Errors

| Type | Variants |
| --- | --- |
| `MteError` | `InvalidTag`, `WrongAllocation`, `TagMismatch`, `ExpiredGeneration`, `NativeUnavailable`, `MisalignedRange`, `Enforcement` |
| `PacError` | `NativeUnavailable`, `AuthenticationFailed` |
| `ProtectionError` | `Unsupported` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTHW0001` | native-pac-unavailable |
| `PTHW0002` | authentication-failed |
| `PTHW0011` | invalid-tag |
| `PTHW0012` | wrong-allocation |
| `PTHW0013` | tag-mismatch |
| `PTHW0014` | expired-generation |
| `PTHW0015` | native-mte-unavailable |
| `PTHW0016` | misaligned-range |
| `PTHW0017` | enforcement |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| A software signature passes only with the key, the modifier and the tag it was made with. | `tests/models.rs::a_software_signature_passes_only_as_it_was_made` |
| A handle of the tagging model is refused after a retag, also when the tag comes back. | `tests/hardware.rs::mte_model_retagging_invalidates_stale_handles_even_when_tags_can_repeat` |

## Limitations

- It is an experiment. The native instructions are behind features and exist on AArch64 only.
- The software models are for tests of a policy: they protect no memory.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-hw

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
