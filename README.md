# petr

Tagged pointer words for Rust, and the independently usable systems primitives that grow around them.

The portable core is low-bit tagging: when an allocation is aligned to `2^N`,
the lowest `N` address bits are known to be zero and can carry metadata while
the pointer is stored as a plain word. Everything in this repository follows
one rule: a tagged or keyed word is never dereferenced directly. It is cleaned,
checked and resolved through the owning container first.

Miri clean, including `-Zmiri-strict-provenance`. See `docs/MIRI_GATE_RESULTS.md`.

## Crates

| crate | what it is |
|---|---|
| `petr` | facade re-exporting the crates below as `petr::core`, `petr::dispatch`, ...; published only as 0.1.0, see below |
| `petr-core` | low-bit tag layouts, keyed check words, selector words, residual routing, immediate values |
| `petr-dispatch` | selector-driven operation dispatch, TOML configuration, shuffled bytecode maps, continuation-style programs |
| `petr-collections` | keyed arenas, paged keyed arenas, encoded generation-checked handles |
| `petr-resource` | chunk-oriented resource scheduler driven by selector words |
| `petr-protection` | portable protection requirements/capabilities shared by execution, hardware and memory bridges |
| `petr-temporal` | temporal windows, monotonic phase clocks, cyclic execution and temporal pointer authority |
| `petr-affinity` | deterministic CPU-set placement with optional OS thread pinning |
| `petr-execution` | optional composition layer: lifetime-bound handlers, dependencies, profile transitions, temporal/affinity/resource admission and `scope` (not published) |
| `petr-hw` | experimental PAC/MTE adapters plus backend capability discovery; never part of the default pointer representation |
| `petr-math` | matrix and math demos using selector-style active/nop dispatch |
| `petr-spatial` | spatial routing: arithmetic quadrant routing and Morton codes |
| `petr-examples` | runnable examples, one binary per idea (not published) |
| `petr-py-bridge` | optional PyO3 skeleton over `petr-dispatch` (not published) |

Depend on the crates you use. Each has a README with its smallest use, what a refusal looks like
and what it does not promise:

```toml
[dependencies]
petr-core = "0.2"
petr-collections = "0.2"
petr-resource = "0.2"
```

The facade on crates.io is `petr` 0.1.0. It brings the 0.1 line of `petr-core`, `petr-dispatch`,
`petr-collections`, `petr-resource`, `petr-math` and `petr-spatial` and nothing else: no
`petr::temporal`, `petr::affinity`, `petr::protection`, `petr::execution` or `petr::hw`, and of the
features below only `serde`. The facade in this repository has them all. It is held until
`petr-execution` is published. The types of the 0.1 line are not those of the 0.2 line, so do not mix
the two.

## Minimum Rust version

| crates | Rust |
|---|---|
| `petr-core`, `petr-protection`, `petr-dispatch`, `petr-resource`, `petr-temporal`, `petr-affinity`, `petr-math`, `petr-spatial`, `petr-hw`, `petr-execution` | 1.85, the first with the 2024 edition |
| `petr-collections`, and `petr` through it | 1.88 |

The `observable` feature of `petr-execution`, and `adapters` which includes it, need 1.88 because
`ob-serve-a-bowl` does. The tests need a newer Rust than the crates, because `proptest` does.

## Execution composition

`petr-execution` is not on crates.io. To use it, depend on this repository.

`petr-execution` is deliberately optional. `petr-dispatch`, `petr-temporal`,
`petr-affinity`, `petr-resource` and `scope` remain independently usable. The
execution crate adds multi-part dependencies, logical-tick profile transitions
and lifetime-bound handler leases. Optional features bridge to existing systems
without taking them over:

- `dispatch`: gate an existing PETR dispatch by a temporal window.
- `waker-protocol`: translate handler QoS into `waker_protocol::TaskPolicy`.
- `observable`: encode execution eligibility/profile events as `ob-serve-a-bowl` wake keys.
- `core-affinity`: enable actual current-thread pinning through `petr-affinity`.
- capability-aware admission can require `petr-protection` authentication and/or memory-tagging semantics without forcing a concrete hardware backend.

The execution contract is logical time. Wall-clock phase clocks may produce
logical ticks, but plan dependencies and transitions are expressed in ticks so
the same plan can be simulated and replayed deterministically.

The ownership and dependency rules are spelled out in [`ARCHITECTURE.md`](ARCHITECTURE.md).
The important rule is that composition stays optional: dispatch remains dispatch,
affinity remains affinity, temporal policy remains temporal policy, and
`petr-execution` is the layer that chooses to combine them.

### Feature matrix

Of the facade in this repository:

| Feature | Enables |
|---|---|
| `serde` | serialization of `EncodedArenaHandle` in `petr-collections` |
| `core-affinity` | OS current-thread pinning through `petr-affinity` |
| `execution-adapters` | dispatch, waker-protocol, and observable bridges |
| `hardware-experiments` | re-export `petr-hw` PAC/MTE experiments from the facade |

For direct `petr-execution` use, the adapter features can also be enabled
individually as `dispatch`, `waker-protocol`, or `observable`.

The eight crates with an error type have a feature `liaise`: a stable diagnostic code, a hint and the
facts of each error through the traits of [`liaise`](https://crates.io/crates/liaise). The errors and
their text are the same with and without it, and without it there is no further dependency.

## Protected memory bridge

There is a standalone `petr-allot` bridge, which is not in this repository and not published. It is
not required by PETR or by `allot`: applications opt into it when a tracked
`allot` allocation should carry the same protection contract as an execution
profile. The bridge provides RAII reclamation, generation rotation, software
PAC/MTE validation on portable hosts, and an explicit refusal to treat ordinary
heap memory as a native MTE mapping.

## Safety posture

Read `SAFETY.md` and `HARDENING.md`. In short: handles are opaque and carry a
slot index, a generation, a masked check word, a selector and prophecy bits;
the collection validates all of them before returning a reference. References come from the
value the container owns, never from a word. Keys come from OS entropy. A `Key` is a plain copyable
value; `KeyMaterial` is the one that wipes its mask on drop. Top-byte tagging is experimental and not part of the
portable core. `petr-hw` keeps software top-byte metadata separate from PAC/MTE-owned
architectural bits and returns preserved clean-pointer provenance only after checks.

## Testing

```bash
cargo test --workspace          # unit and invariant tests
```

`TESTING.md` has the rest: Miri, Loom, fuzzing and the packages. CI runs all of it.

## License

MIT or Apache-2.0, at your option.
