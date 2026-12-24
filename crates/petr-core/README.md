<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-core

Core pointer-word primitives for the tagged pointer workspace.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | `unsafe` is written 4 times, in `src/tagged.rs` |
| Dependencies | `getrandom`, `thiserror`, `zeroize` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-core> |

## Use

```toml
[dependencies]
petr-core = "0.2.1"
```

## Example

`examples/tagged.rs`:

```rust
//! A tag in the free low bits of a pointer, and a tag that does not fit.

use petr_core::{TagError, TaggedNonNull};

#[repr(align(8))] // three low bits are free
struct Node(u32);

fn main() -> Result<(), TagError> {
    let mut node = Node(7);
    let tagged = TaggedNonNull::<Node, 3>::from_mut(&mut node, 0b101)?;
    println!("tag {:#05b}", tagged.tag());
    println!(
        "the word is the address and {}",
        tagged.word() - tagged.clean_addr()
    );
    // SAFETY: `node` is alive and not borrowed otherwise.
    println!("the node holds {}", unsafe { tagged.as_ref() }.0);

    let refused = TaggedNonNull::<Node, 3>::from_mut(&mut node, 8).unwrap_err();
    println!("refused: {refused}");
    Ok(())
}
```

`cargo run --example tagged` prints:

```text
tag 0b101
the word is the address and 5
the node holds 7
refused: tag 0x8 does not fit in low mask 0x7
```

## Features

| Feature | Turns on |
| --- | --- |
| `liaise` | the dependency `liaise` |
| `serde` | the dependency `serde` |

## Public items

| Kind | Names |
| --- | --- |
| Modules | `atomic_word`, `error`, `header`, `immediate`, `keyed`, `layout`, `prophecy`, `residual`, `split`, `tagged` |
| Structs | `AtomicTaggedWord`, `Key`, `KeyMaterial`, `KeyedTaggedNonNull`, `LowTagLayout`, `ProphecyBits`, `ProphecyHeader`, `ResidualClass`, `ResidualRouter`, `SelectorWord`, `SplitTaggedNonNull`, `TaggedNonNull`, `ValueWord` |
| Enums | `PortHint`, `TagError` |
| Type aliases | `TagResult` |

## Errors

| Type | Variants |
| --- | --- |
| `TagError` | `LowBitsTooLarge`, `TagTooLarge`, `NullAddress`, `Misaligned`, `KeyRevealFailed`, `ZeroModulus`, `BadResidue` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTCR0001` | low-bits-too-large |
| `PTCR0002` | tag-too-large |
| `PTCR0003` | null-address |
| `PTCR0004` | misaligned |
| `PTCR0005` | key-reveal-failed |
| `PTCR0006` | zero-modulus |
| `PTCR0007` | bad-residue |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| A tag never changes the address it is stored with. | `tests/core_invariants.rs::with_tag_preserves_address_and_only_changes_low_bits` |
| A width over 12 bits is an error and not a panic. | `tests/word_edges.rs::a_width_over_twelve_is_an_error_and_not_a_panic` |
| The bits of a `KeyMaterial` are 0 after it is dropped. | `tests/word_edges.rs::key_material_is_wiped_when_it_is_dropped` |

## Limitations

- Reading through a pointer made from a word is undefined behavior.
- A `Key` authenticates nothing.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): petr-core

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
