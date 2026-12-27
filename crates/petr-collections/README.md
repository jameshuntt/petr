<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-collections

Collections that store tagged/keyed/selector-bearing handles.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.2 |
| Minimum Rust | 1.88 |
| `no_std` | no |
| Unsafe code | forbidden: `#![forbid(unsafe_code)]` |
| Dependencies | `petr-core`, `petr-dispatch`, `thiserror` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-collections> |

## Use

```toml
[dependencies]
petr-collections = "0.2.2"
```

## Example

`examples/stale_handle.rs`:

```rust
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
```

`cargo run --example stale_handle` prints:

```text
one
refused: arena slot 0 is vacant
two
refused: stale arena handle at index 0: handle generation 1, live generation 2
```

## Features

| Feature | Turns on |
| --- | --- |
| `liaise` | the dependency `liaise` |
| `serde` | the dependency `serde` |

## Public items

| Kind | Names |
| --- | --- |
| Modules | `dispatch_vec`, `encoded_handle`, `engine`, `keyed_arena`, `keyed_dispatch_vec`, `keyed_vec`, `paged_keyed_arena`, `slab`, `tagged_vec` |
| Structs | `ArenaEngine`, `DispatchHandle`, `DispatchVec`, `EncodedArenaHandle`, `KeyedArena`, `KeyedArenaHandle`, `KeyedDispatchVec`, `KeyedTaggedVec`, `PagedKeyedArena`, `PagedKeyedArenaHandle`, `PagedKeyedArenaPageHandle`, `SlabHandle`, `TaggedSlab`, `TaggedVec` |
| Enums | `KeyedArenaError`, `PagedEntryAction` |
| Type aliases | `KeyedArenaResult`, `KeyedDispatchError`, `KeyedDispatchHandle`, `KeyedDispatchResult` |
| Besides these | what `handle_traits!` writes, which is not read |

## Errors

| Type | Variants |
| --- | --- |
| `KeyedArenaError` | `BadIndex`, `Vacant`, `StaleGeneration`, `CheckMismatch`, `SelectorMismatch`, `ProphecyMismatch`, `RevealMismatch`, `CapacityExceeded`, `Tag` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTCO0001` | bad-index |
| `PTCO0002` | vacant |
| `PTCO0003` | stale-generation |
| `PTCO0004` | check-mismatch |
| `PTCO0005` | selector-mismatch |
| `PTCO0006` | prophecy-mismatch |
| `PTCO0007` | reveal-mismatch |
| `PTCO0008` | capacity-exceeded |
| `PTCO0009` | tag |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| A handle of a value that is gone is refused, also when its place is used again. | `tests/arena_model.rs::arenas_agree_with_the_list`, `src/keyed_arena.rs::tests::an_old_handle_does_not_become_good_again` |
| No handle is given out twice, also at the end of the counter. | `src/keyed_arena.rs::tests::no_handle_is_issued_twice_across_the_end` |
| Every value is dropped once. | `tests/paged_arena_invariants.rs::reset_and_clear_drop_each_initialized_value_exactly_once` |

## Limitations

- The check word of a handle is no authentication: who can make handles can guess one.
- Two arenas with one key can take each other's handles when memory is given from one to the other: use `new_randomized`.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-collections

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
