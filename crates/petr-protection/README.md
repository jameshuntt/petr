# petr-protection

Two words for one question: what protection does something need, and what can a backend give?

```toml
[dependencies]
petr-protection = "0.2"
```

## Smallest use

```rust
use petr_protection::{ProtectionCapabilities, ProtectionRequirement, require};

let backend = ProtectionCapabilities::AUTHENTICATION;
assert!(backend.supports(ProtectionRequirement::Authentication));
require(backend, ProtectionRequirement::None)?;
# Ok::<(), petr_protection::ProtectionError>(())
```

## When something is wrong

```rust
use petr_protection::{ProtectionCapabilities, ProtectionRequirement, require};

let refused = require(
    ProtectionCapabilities::AUTHENTICATION,
    ProtectionRequirement::MemoryTagging,
)
.unwrap_err();
assert_eq!(
    refused.to_string(),
    "protection requirement MemoryTagging is not supported by capabilities \
     ProtectionCapabilities { authentication: true, memory_tagging: false }",
);
```

## Limits

The crate protects nothing and asks no processor. A backend says itself what it can do; for the
software models and the AArch64 instructions that is `petr-hw`.

## Features

`liaise`: diagnostic code `PTPR0001` for `ProtectionError`.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
