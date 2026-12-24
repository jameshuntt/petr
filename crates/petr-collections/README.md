# petr-collections

Arenas whose handles are checked. A handle is a small copyable value with an index, a generation
and a masked check word. The arena compares all of it before it gives a reference, so a handle to
a removed value is an error and never another value.

```toml
[dependencies]
petr-collections = "0.2"
petr-core = "0.2"
```

## Smallest use

```rust
use petr_collections::{KeyedArena, KeyedArenaError};
use petr_core::{ProphecyBits, SelectorWord};

// No tag bits, so any type will do. The selector and the prophecy bits are metadata that the
// handle carries; here they are empty.
let mut arena = KeyedArena::<String, 0>::new_randomized();
let (selector, prophecy) = (SelectorWord::new(0, 0, 0), ProphecyBits::unpack(0));

let first = arena.insert("one".into(), 0, selector, prophecy)?;
arena.get_mut(first)?.push('!');
assert_eq!(arena.remove(first)?, "one!");
# Ok::<(), Box<dyn std::error::Error>>(())
```

## When something is wrong

```rust
# use petr_collections::{KeyedArena, KeyedArenaError};
# use petr_core::{ProphecyBits, SelectorWord};
# let mut arena = KeyedArena::<String, 0>::new_randomized();
# let (selector, prophecy) = (SelectorWord::new(0, 0, 0), ProphecyBits::unpack(0));
let first = arena.insert("one".into(), 0, selector, prophecy)?;
arena.remove(first)?;
assert_eq!(arena.get(first).unwrap_err().to_string(), "arena slot 0 is vacant");

// The slot is used again. The old handle still does not reach it.
let second = arena.insert("two".into(), 0, selector, prophecy)?;
assert_eq!(
    arena.get(first).unwrap_err().to_string(),
    "stale arena handle at index 0: handle generation 1, live generation 2",
);
assert_eq!(arena.get(second)?, "two");
# Ok::<(), Box<dyn std::error::Error>>(())
```

An error changes nothing, and the arena can be used on.

## What is in it

| Type | For |
| --- | --- |
| `KeyedArena` | one allocation for each value |
| `PagedKeyedArena` | pages of values, which a reset can keep |
| `ArenaEngine`, `KeyedDispatchVec`, `DispatchVec` | an arena or vector whose entries name an operation of a `petr_dispatch::OperationTable` |
| `EncodedArenaHandle` | a handle as plain numbers, for a log or a session |
| `TaggedVec`, `KeyedTaggedVec`, `TaggedSlab` | boxed values with tagged pointers |

## Guarantees

- No pair of index and generation is issued twice in the life of an arena, also after 2^32
  insertions and after `clear`.
- A failed operation leaves the arena as it was. The value of a failed insertion is dropped.
- If the destructor of a value panics during `clear` or `reset_retain_pages`, the arena is empty
  and usable afterwards.

## Limits

- Tag bits need alignment: for `LOW_BITS = 4` the type has to be `#[repr(align(16))]` or more, or
  insertion fails with `Misaligned`, for some values and not for others.
- A new page of a `PagedKeyedArena` is built on the stack first. With pages of 2 MiB, a thread with the
  usual stack overflows.
- The check word is no authentication. Two arenas with the same key can accept each other's handles
  if the memory of the one went to the other.
- Setting a tag, selector or prophecy ends the old handle until the old value is set again.
  `refresh_generation` ends it for good.

## Features

`serde`: `EncodedArenaHandle` can be serialized. `liaise`: diagnostic codes `PTCO0001` to
`PTCO0009` for `KeyedArenaError`.

## Rust version

1.88.

## License

MIT or Apache-2.0, at your option.
