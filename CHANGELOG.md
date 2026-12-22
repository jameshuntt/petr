# Changelog

## 0.2.1 (unreleased)

### Fixed

- `petr-resource`: `ResourceManager::allocate` accepted a selector for any operation. With
  `Release` or `Shrink` it added chunks to the pool and issued a handle whose release added them
  again: a pool of 2 ended at 6. With `Commit` on RAM or storage it ended at 4. With an operation
  that means nothing for file patches or network requests, the release took away work that others
  had queued. Such a selector is now refused with `ResourceError::InvalidHandle`, because no
  handle could stand for it, and the pool stays as it was. `Allocate` and `Grow` on RAM and
  storage, and `Commit` on file patches and network requests, work as before.
  Proof: `capacity_conservation.rs` (13 of its 25 tests fail on 0.2.0), `reference_model.rs`.
- `petr-resource`: when the check word could not be made (more than 12 low bits, or a key that
  cancels it out), the chunks had already been taken and were lost.
- `petr-resource`: counters saturated at `u32::MAX` and lost chunks without an error. Now
  `ResourceError::NotEnough` with the room that is left as `available`, from the manager and from
  `ResourceScheduler::dispatch`.
- `petr-resource`: after 2^32 allocations a stale handle could match a later allocation in its
  slot. Handles are now compared by a 64-bit number, of which `generation()` is the low half.
- `petr-resource`: with a 32-bit `usize` a shift by 48 bits stopped the build of the crate itself,
  and as a dependency it made every allocation panic in a debug build.
- `petr-collections`: after 2^32 insertions a stale handle of a `KeyedArena` or `PagedKeyedArena`
  could match a later entry, and so could a stale page handle after 2^32 page resets and a
  `SlabHandle` after 2^32 uses of its slot. A slot or page that has used its last generation is
  now retired and another is taken. Insertion goes on. `refresh_generation` of a slot without a
  generation left is `KeyedArenaError::CapacityExceeded`, and the handle stays good.
  Proof: the unit tests `an_old_handle_does_not_become_good_again` and
  `no_handle_is_issued_twice_across_the_end` (8 tests fail on 0.2.0).
- `petr-collections`: `KeyedArena::insert` cut a slot index of 2^32 or more short. It panics now;
  `try_insert` returns `CapacityExceeded`.
- `petr-execution` (not published): an opportunistic handler whose resource need is no allocation
  fails the admission. It was left out without a word. Not having enough still leaves it out.
- `petr-core` builds with Rust 1.85; it needed 1.88 for one expression.

### Added

- `petr-resource`: `ResourceManager::try_allocate` and `ResourceScheduler::try_dispatch`. They do
  what `allocate` and `dispatch` do, and give the exact reason of a refusal as the new
  `ResourceRefusal`. `ResourceError` has the same four variants as before and is still exhaustive.
- `petr-resource`: `ResourceEffect`, `ResourceOp::effect_on`, `ResourceSelector::effect`: what an
  operation does to the chunks of a kind.
- `petr-resource`: `ResourceManager::acquire`, which takes a kind and no operation.
- `petr-collections`: `KeyedArena::try_insert`.
- `rust-version` in every manifest: 1.85, and 1.88 for `petr-collections` and `petr`.

## 0.2.0 (2026-10-16)

The V13.1 source. Every PETR crate shares the workspace version, so every manifest says 0.2.0.

- Published from tag `v0.2.0`: `petr-core`, `petr-dispatch`, `petr-collections`, `petr-resource`,
  `petr-math` and `petr-spatial` (0.1.0 before), and the first releases of `petr-protection`,
  `petr-temporal`, `petr-affinity` and `petr-hw`.
- Not published in 0.2.0: `petr-execution` and the `petr` facade are held (the facade depends on
  `petr-execution`, so crates.io keeps `petr` 0.1.0). `petr-py-bridge` and `petr-examples` stay
  `publish = false`.
- CI: `.github/workflows/ci.yml` runs the V13.1 gates (tests, hardening, all-target/all-feature
  checks, rustfmt, the boundary check, package build, Loom, Miri, fuzz) and publishes on a `v*` tag.

### Added

- `petr-temporal` for logical ticks, windows, cyclic execution, skipped-slot
  policy, generation expiry, and temporal pointer authority.
- `petr-affinity` for deterministic CPU placement and optional OS thread pinning.
- `petr-execution` as an optional composition layer over temporal eligibility,
  affinity, resource admission, dependencies, profile transitions, and `scope`.
- Optional execution adapters for PETR dispatch, `waker_protocol`, and
  `ob-serve-a-bowl`.
- Execution hardening for rollback, cancellation/panic reclamation, dependency
  fan-in, deterministic replay, priority preservation, and CPU collision stress.
- Architecture and release documentation for the expanded crate graph.
- Per-handler `ExecutionAuthority` lifecycle tokens for opt-in downstream capabilities, with explicit completion/cancellation and plan-drop revocation.
- V11 boundary stabilization: per-admission `AdmissionEpoch` semantics, opaque stable `EffectIdentity` metadata, and explicit `revoke_handler` distinct from completion/cancellation.

### Preserved

- Existing `petr-dispatch` remains usable without temporal scheduling.
- Existing core/collection pointer provenance and handle-validation contracts are
  unchanged by the execution additions.
- Affinity, execution adapters, and serialization remain opt-in features.
