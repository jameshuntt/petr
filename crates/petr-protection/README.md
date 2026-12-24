<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-protection

Portable protection policy shared by PETR execution, hardware experiments,
and memory bridges.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | `unsafe` is not written in the source; `#![deny(unsafe_code)]` |
| Dependencies | `thiserror` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-protection> |

## Use

```toml
[dependencies]
petr-protection = "0.2.1"
```

## Example

`examples/need.rs`:

```rust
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
```

`cargo run --example need` prints:

```text
None: there
Authentication: there
refused: the protection needed (memory tagging) is not supported: the backend has authentication only
```

## Features

| Feature | Turns on |
| --- | --- |
| `liaise` | the dependency `liaise` |

## Public items

| Kind | Names |
| --- | --- |
| Structs | `ProtectionCapabilities` |
| Enums | `ProtectionError`, `ProtectionRequirement` |
| Functions | `require` |

## Errors

| Type | Variants |
| --- | --- |
| `ProtectionError` | `Unsupported` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTPR0001` | unsupported |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| A requirement is met by exactly the sets that contain it. | `tests/every_pair.rs::a_requirement_is_met_by_the_sets_that_contain_it` |
| A refusal names what was needed and what there was. | `tests/every_pair.rs::a_refusal_names_what_was_needed_and_what_there_is` |

## Limitations

- It protects nothing and asks no processor: a backend says itself what it can do.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-protection

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
