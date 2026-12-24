# petr-core

Metadata in the low bits of a pointer. An allocation that is aligned to `2^N` has an address whose
lowest `N` bits are zero, so they can hold a tag. This crate has the words, checked in both
directions, and some small encodings that go with them. It is the base of the other
[petr](https://github.com/jameshuntt/petr) crates.

```toml
[dependencies]
petr-core = "0.2"
```

## Smallest use

```rust
use petr_core::TaggedNonNull;

#[repr(align(8))] // three low bits are free
struct Node(u32);

let mut node = Node(7);
let tagged = TaggedNonNull::<Node, 3>::from_mut(&mut node, 0b101)?;
assert_eq!(tagged.tag(), 0b101);
assert_eq!(tagged.word(), tagged.clean_addr() + 0b101);

// The pointer inside was never changed; only `word` has the tag.
// SAFETY: `node` is alive and not borrowed otherwise.
assert_eq!(unsafe { tagged.as_ref() }.0, 7);
# Ok::<(), petr_core::TagError>(())
```

## When something is wrong

Every constructor that can fail gives a `TagError`, and nothing has happened.

```rust
use petr_core::{TagError, TaggedNonNull};

let mut byte = 0u8; // a `u8` may be at any address
let refused = TaggedNonNull::<u8, 3>::from_mut(&mut byte, 8).unwrap_err();
assert_eq!(refused, TagError::TagTooLarge { tag: 8, mask: 7 });
assert_eq!(refused.to_string(), "tag 0x8 does not fit in low mask 0x7");
```

`Misaligned` means that the type is not aligned enough for the number of low bits. Do not rely on
an allocator that happens to align better: write `#[repr(align(..))]`.

## What is in it

| Type | For |
| --- | --- |
| `TaggedNonNull` | a pointer and a tag of up to 12 bits |
| `SplitTaggedNonNull` | the same and a byte at the top of the word |
| `Key`, `KeyedTaggedNonNull` | a word with the address masked by a key, to check handles with |
| `SelectorWord` | 16 bits: trait, implementation, function |
| `ProphecyBits`, `ValueWord`, `ResidualRouter`, `AtomicTaggedWord` | small encodings |

## Limits

- A pointer made from a word (`from_word`, `from_stored_word`) has an address and nothing else.
  Reading through it is undefined behavior.
- `SplitTaggedNonNull::word` needs an address whose top byte is zero. On 32-bit targets most are
  not. `checked_word` tells.
- A `Key` hides an address from a casual look. It authenticates nothing, and whoever has a word
  and its address has the key.
- The crate needs `std`, for the entropy fallback of `Key::random`. For `wasm32-unknown-unknown` the
  application has to turn on the feature `js` of `getrandom` 0.2.

## Features

`liaise`: diagnostic codes `PTCR0001` to `PTCR0007` for `TagError`. `serde`: reserved, it adds
nothing yet.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
