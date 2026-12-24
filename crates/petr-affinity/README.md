# petr-affinity

Choose a CPU by a fixed rule, and pin the current thread to it where the system can.

```toml
[dependencies]
petr-affinity = "0.2" # features = ["core-affinity"] to pin threads
```

## Smallest use

```rust
use petr_affinity::{CpuId, CpuSet, Placement};

let allowed = CpuSet::from_count(4)?;
let occupied = [CpuId(0), CpuId(2)];
assert_eq!(Placement::Any.resolve(&allowed, &occupied)?, Some(CpuId(1)));
assert_eq!(Placement::Prefer(CpuId(3)).resolve(&allowed, &occupied)?, Some(CpuId(3)));
// Taken, so the lowest one that is free.
assert_eq!(Placement::Prefer(CpuId(2)).resolve(&allowed, &occupied)?, Some(CpuId(1)));
# Ok::<(), petr_affinity::AffinityError>(())
```

## When something is wrong

```rust
use petr_affinity::{CpuId, CpuSet, Placement, pin_current};

let allowed = CpuSet::from_count(4)?;
let refused = Placement::Require(CpuId(2)).resolve(&allowed, &[CpuId(2)]).unwrap_err();
assert_eq!(refused.to_string(), "CPU 2 is already occupied");

// Placement works everywhere, pinning does not. Go on without it.
if let Err(error) = pin_current(CpuId(0)) {
    eprintln!("{error}");
}
# Ok::<(), petr_affinity::AffinityError>(())
```

All CPUs being occupied is no error: `Any` and `Prefer` give `None`.

## Limits

- `resolve` reserves nothing. Add the CPU to `occupied` yourself.
- `pin_current` is an error without the feature `core-affinity`, and on macOS with it: the system
  does not pin threads.

## Features

`core-affinity`: `pin_current`, and `CpuSet::system_visible` with the real numbers. `liaise`:
diagnostic codes `PTAF0001` to `PTAF0006` for `AffinityError`.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
