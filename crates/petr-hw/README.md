# petr-hw

Pointer authentication (PAC) and memory tagging (MTE) for petr pointers: software models that run
anywhere, and experimental native instructions for AArch64.

```toml
[dependencies]
petr-hw = "0.2"
petr-core = "0.2"
```

## Smallest use

```rust
use petr_core::TaggedNonNull;
use petr_hw::{PacModifier, SoftwarePac, SoftwarePacKey};

#[repr(align(16))]
struct Record(u64);

let mut record = Record(42);
let pointer = TaggedNonNull::<Record, 4>::from_mut(&mut record, 3)?;
let key = SoftwarePacKey::from_seed(7);
let token = SoftwarePac::sign(pointer, PacModifier::new(1), key);
assert_eq!(SoftwarePac::authenticate(token, PacModifier::new(1), key)?, pointer.clean());
# Ok::<(), Box<dyn std::error::Error>>(())
```

## When something is wrong

```rust
# use petr_core::TaggedNonNull;
# use petr_hw::{MteAllocation, MteTag, PacModifier, SoftwarePac, SoftwarePacKey};
# #[repr(align(16))]
# struct Record(u64);
# let mut record = Record(42);
# let pointer = TaggedNonNull::<Record, 4>::from_mut(&mut record, 3)?;
# let key = SoftwarePacKey::from_seed(7);
let token = SoftwarePac::sign(pointer, PacModifier::new(1), key);
let refused = SoftwarePac::authenticate(token, PacModifier::new(2), key).unwrap_err();
assert_eq!(refused.to_string(), "pointer authentication failed");

let mut allocation = MteAllocation::new(pointer, MteTag::new(9)?);
let handle = allocation.issue();
allocation.retag(MteTag::new(4)?)?;
assert_eq!(
    allocation.validate(handle).unwrap_err().to_string(),
    "MTE model handle belongs to an expired allocation generation",
);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## The native side

| Feature | Target | Has been |
| --- | --- | --- |
| `aarch64-pac` | AArch64 | compiled for Linux and macOS; run on macOS, where the system leaves the key off |
| `aarch64-mte` | Linux on AArch64 | compiled only |

Being compiled in says nothing about the machine. `native_pac_active()` signs something and looks
whether it changed; `NativePacToken::sign` is `NativeUnavailable` where it did not. For MTE the
caller answers for the processor, the kernel and the mapping: those functions are `unsafe`.

## Limits

- The software models are for policies and tests. They are not cryptography.
- A model does not follow memory: free it, and a new allocation at the same address starts again
  at generation 1.

## Features

`aarch64-pac` and `aarch64-mte` as above. `liaise`: diagnostic codes `PTHW0001` to `PTHW0017` for
`PacError` and `MteError`.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
