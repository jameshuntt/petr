<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-resource

Chunk-oriented resource scheduler driven by selector words.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.2 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | forbidden: `#![forbid(unsafe_code)]` |
| Dependencies | `petr-core`, `thiserror` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-resource> |

## Use

```toml
[dependencies]
petr-resource = "0.2.2"
```

## Example

`examples/accounting.rs`:

```rust
//! Allocate, look at what is left, release. Then everything that is refused, with its message.
//!
//! `cargo run -p petr-resource --example accounting`

use petr_core::PortHint;
use petr_resource::{
    ChunkClass, ResourceKind, ResourceManager, ResourceOp, ResourcePool, ResourceSelector,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Four chunks of RAM and none of storage. The type is written out because of its default
    // parameter, the number of low tag bits.
    let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(4, 0));

    let first = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 3)?;
    println!("3 taken, {} left", manager.pool().ram_chunks);
    assert_eq!(manager.pool().ram_chunks, 1);

    // More than there is: nothing is taken, and less can still be had.
    let refusal = manager
        .acquire(ResourceKind::Ram, ChunkClass::K64, 2)
        .unwrap_err();
    println!("asked for 2: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 1);

    // An operation that takes nothing has no handle.
    let release = ResourceSelector {
        kind: ResourceKind::Ram,
        class: ChunkClass::K64,
        op: ResourceOp::Release,
        hint: PortHint::Dispatch,
    };
    let refusal = manager.try_allocate(release, 2).unwrap_err();
    println!("allocate with Release: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 1);

    // A handle gives back what it stands for, once.
    manager.release(first)?;
    println!("released, {} left", manager.pool().ram_chunks);
    let refusal = manager.release(first).unwrap_err();
    println!("released again: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 4);

    // The slot is used again. The old handle does not reach who has it now.
    let second = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 4)?;
    assert_eq!(second.index(), first.index());
    let refusal = manager.release(first).unwrap_err();
    println!("the old handle: {refusal}");
    assert_eq!(manager.pool().ram_chunks, 0);

    // Another manager does not take it either.
    let mut other: ResourceManager = ResourceManager::new_randomized(2, ResourcePool::new(4, 0));
    println!("elsewhere: {}", other.release(second).unwrap_err());

    manager.release(second)?;
    assert_eq!(*manager.pool(), ResourcePool::new(4, 0));
    Ok(())
}
```

`cargo run --example accounting` prints:

```text
3 taken, 1 left
asked for 2: not enough chunks for Ram: requested 2, available 1
allocate with Release: Release on Ram is not an allocation: its effect is Relinquish
released, 4 left
released again: invalid resource handle: it was released, this manager did not issue it, or the request takes nothing that a handle could stand for
the old handle: stale resource handle at index 0: handle generation 1, live generation 2
elsewhere: resource handle belongs to pool 1, expected pool 2
```

## Features

| Feature | Turns on |
| --- | --- |
| `liaise` | the dependency `liaise` |

## Public items

| Kind | Names |
| --- | --- |
| Structs | `ResourceEvent`, `ResourceHandle`, `ResourceManager`, `ResourcePool`, `ResourceScheduler`, `ResourceSelector` |
| Enums | `ChunkClass`, `ResourceEffect`, `ResourceError`, `ResourceKind`, `ResourceOp`, `ResourceRefusal` |
| Type aliases | `ResourceResult` |

## Errors

| Type | Variants |
| --- | --- |
| `ResourceError` | `NotEnough`, `InvalidHandle`, `WrongPool`, `StaleHandle` |
| `ResourceRefusal` | `NotEnough`, `NotAnAllocation`, `CounterOverflow`, `HandlesExhausted`, `CheckWord` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTRS0001` | not-enough |
| `PTRS0002` | invalid-handle |
| `PTRS0003` | wrong-pool |
| `PTRS0004` | stale-handle |
| `PTRS0011` | request-not-enough |
| `PTRS0012` | not-an-allocation |
| `PTRS0013` | counter-overflow |
| `PTRS0014` | handles-exhausted |
| `PTRS0015` | check-word |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| Every combination of operation and resource keeps the number of chunks, or is refused. | `tests/capacity_conservation.rs::every_combination_conserves_or_refuses` |
| A refused request changes nothing and says what there was. | `tests/capacity_conservation.rs::a_refused_request_changes_nothing_and_says_what_there_was` |
| A handle does not become good again when its number comes round. | `src/lib.rs::tests::a_handle_does_not_become_good_again_when_generations_come_round` |

## Limitations

- It counts: it allocates no memory and no storage.
- Dropping a handle releases nothing.
- `ResourceScheduler` keeps no account: it cannot know whether what is released was ever acquired.

## More examples

- `cargo run --example bounded_operation`
- `cargo run --example managed_or_not`

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-resource

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
