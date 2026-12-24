# petr-resource

Account for chunks of RAM, storage and queued work: who holds how many, and how many are left. It
counts; it does not allocate memory.

```toml
[dependencies]
petr-resource = "0.2"
```

## Smallest use

```rust
use petr_resource::{ChunkClass, ResourceKind, ResourceManager, ResourcePool};

// Write the type out: it has a default parameter, which `let` alone does not use.
let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(4, 0));
let handle = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 3)?;
assert_eq!(manager.pool().ram_chunks, 1);
manager.release(handle)?;
assert_eq!(manager.pool().ram_chunks, 4);
# Ok::<(), petr_resource::ResourceError>(())
```

## When something is wrong

An error has changed no counter and no allocation. The next request that fits succeeds.

```rust
use petr_resource::{ChunkClass, ResourceKind, ResourceManager, ResourcePool};

let mut manager: ResourceManager = ResourceManager::new_randomized(1, ResourcePool::new(4, 0));
let refused = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 5).unwrap_err();
assert_eq!(refused.to_string(), "not enough chunks for Ram: requested 5, available 4");

let handle = manager.acquire(ResourceKind::Ram, ChunkClass::K64, 4)?;
manager.release(handle)?;
assert!(manager.release(handle).is_err()); // once is enough
assert_eq!(manager.pool().ram_chunks, 4);
# Ok::<(), petr_resource::ResourceError>(())
```

## Manager or scheduler

| | `ResourceManager` | `ResourceScheduler` |
| --- | --- | --- |
| Whose pool | its own, `pool()` only shows it | yours, passed in each time |
| Who keeps account | the manager, by handles | you |
| Released twice | refused | added twice |
| Use it | to share something limited | to apply operations whose pairing you know: a simulation, a replay, a ledger of your own |

If you are not sure, use `ResourceManager`. `examples/managed_or_not.rs` makes the same mistake
with both.

## Limits

- Dropping a handle releases nothing. `examples/bounded_operation.rs` has a guard that does.
- Everything takes `&mut self`. Share a manager behind a lock.
- A chunk counts as one, whatever its `ChunkClass`. Keep to one class for each counter if bytes
  matter.
- Two managers with the same pool id and the same key accept each other's handles. Give them
  different ids, or use `new_randomized`.

## Examples

`cargo run -p petr-resource --example accounting`, `managed_or_not`, `bounded_operation`.

## Features

`liaise`: diagnostic codes `PTRS0001` to `PTRS0015` for `ResourceError` and `ResourceRefusal`.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
