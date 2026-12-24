# Testing

PETR uses layered validation. Everything here runs in this repository alone.

## Ordinary workspace tests

```bash
cargo test --workspace
```

These cover pointer/word invariants, collections, resources, temporal windows,
affinity, execution admission, dependency state, authority, math, and spatial
routing.

The new tests of the crates compare with a small model or go through a whole small domain; the
model is written in the test and shares no code with the crate. Random sequences have fixed seeds.

## Miri

```bash
scripts/miri_gate.sh             # default and strict-provenance passes (nightly)
```

Thirty-two bit words, without a machine that has them:

```bash
cargo +nightly miri test --target i686-unknown-linux-gnu -p petr-core
```

## Loom

```bash
RUSTFLAGS="--cfg loom" cargo test -p petr-execution --test loom_authority --release
```

Only `petr-execution` has state of its own that threads share. `AtomicTaggedWord` passes one
atomic through; its test is for Miri.

## Fuzzing

```bash
scripts/fuzz_smoke.sh            # ten seconds for each of the five targets (nightly, cargo-fuzz)
```

## Native AArch64 code

```bash
cargo test -p petr-hw --all-features                      # runs PAC if the system has it on
cargo build -p petr-hw --all-features --target aarch64-unknown-linux-gnu
```

`cargo check` is not enough here: it does not assemble anything.

## Packages

```bash
cargo package --workspace --exclude petr-py-bridge --exclude petr-examples --no-verify --registry crates-io
sh scripts/release.sh lint       # publishes nothing
```

`.github/workflows/ci.yml` runs all of this on every push. The `TEST_*.command` files that it names
belong to a larger bundle and are not in this repository.
