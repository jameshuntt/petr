# Changelog

## 0.2.2 (2026-12-27)

### Fixed

- `petr-hw`: the native code did nothing useful in 0.2.1.
  - With `aarch64-mte` the crate did not compile for Linux on AArch64, the only target where the
    feature does something, and with `aarch64-pac` a program that uses it did not. `cargo check`,
    which CI ran, does not notice. The functions now name the processor features they need.
  - On macOS, `NativePacToken::authenticate` accepted every modifier: the system leaves the key off
    and signing returns the address as it was. `sign` is now `PacError::NativeUnavailable` there.
    `native_pac_active` is new and tells beforehand.
  - A failed authentication ended the process on processors with FEAT_FPAC. It is
    `AuthenticationFailed` now, as documented.
  - `MteError::Enforcement` has the error number of the system. It was always -1.
- `petr-affinity`: `pin_current` with a number past the CPU set of the system ended the process on
  Linux (1024 and more) and could pin to another CPU on Windows (64 and more). It is
  `PinningFailed` now.
- `petr-collections`: a destructor that panics during `KeyedArena::clear`, `PagedKeyedArena::clear`
  or `reset_retain_pages` left the arena with wrong counts, and later insertions panicked. It is
  empty and usable now, and the values after the one that panicked are dropped too.
- `petr-collections`: the pointers in the handles of `TaggedVec`, `KeyedTaggedVec`, `DispatchVec` and
  `TaggedSlab` were made before the box was moved to its place, so that reading through them, which
  their documentation allows, was undefined behavior (Miri, Stacked Borrows).
- `petr-collections`: `PagedKeyedArena::reserve_entries` panicked, or allocated without end, for more
  entries than there can be. It is `CapacityExceeded` now.
- `petr-collections`: `ArenaEngine::decode_handle` accepted some damaged `prophecy` bytes.
- `petr-dispatch`: adding to and multiplying the accumulator panicked on overflow in a debug build and
  wrapped around in a release build. It is `InvalidInput` now, also in the dense table.
- `petr-dispatch`: a number of an octal or octet operation that is negative or over 32 bits was cut to
  32 bits: adding -1 added 4294967295. It is `InvalidInput` now, when a configuration is loaded and
  when the operation runs.
- `petr-dispatch`: of two names for one selector in a configuration (`"0x10"` and `"16"`) sometimes the
  one and sometimes the other was kept. That is `InvalidInput` now. Of several mistakes the same one
  is reported every time.
- `petr-spatial`: `BranchlessQuadtree::route` with a depth over 32 panicked in a debug build and gave
  wrong quadrants in a release build. The levels above the 32 bits of a coordinate are 0 now.
- `petr-temporal`: with `MissedWindowPolicy::Replay` a gap of 2^64 slots or more (2^32 where `usize` has
  32 bits: 72 minutes of microseconds) passed `max_slots` and was replayed slot by slot. Slots that
  begin more than 584 years after the start were replayed as the slot there. The gap is compared
  whole, also with `max_slots` at `usize::MAX`.
- `petr-execution`: `add_dependency` followed a chain by recursion, and one of some thousand handlers
  overflowed the stack, which ends the process.
- `petr-execution`: `AdmittedPlan::run_scoped` and `pin_current` accepted a handler that was completed,
  cancelled or revoked, whose resource had gone back to the pool. It is `AuthorityTerminal` now.
  So are `pin_current` and `run_bound_scoped` of its lease. `HandlerLease::run_scoped` returns a
  report and cannot refuse: `AdmittedPlan::active_lease` and `HandlerLease::is_active` are new.
- `petr-execution`: `AdmittedPlan` says what its destructor gives back, and that a plan that is never
  dropped gives nothing back.
- `petr-collections`: `PagedKeyedArena::insert` stopped for good at the first new slot that is not
  aligned for the low bits, although the slots after it were. It passes over such a slot when one of
  the next `PAGE_SIZE` new slots takes the value.
- `petr-hw`: the MTE loops step through a tagged address with `wrapping_add`. `add` promises a
  place inside an allocation, and an address with a tag in it is none (Miri).
- `petr-core`: `KeyedTaggedNonNull::reveal` with a wrong key gave a pointer to a wrong address where it
  knew the right one. It is `TagError::KeyRevealFailed` now, which nothing returned before.
- `petr-core`: `Key::mask_addr` accepted address zero and made a word that cannot be revealed.
- `petr-core`: `{:?}` of `Key`, `KeyMaterial` and everything that has a key printed the mask. That of
  `KeyedTaggedNonNull`, and so of `KeyedTaggedVec`, printed the masked word and the address, which
  together give the mask.
- `petr-resource`: `{:?}` of a `ResourceHandle` and of a `ResourceManager` printed the check word beside
  everything that it is made of, which gives the mask of the key. The word is left out now.
- `petr-hw`: `{:?}` of `SoftwarePacKey` printed the key.
- `petr-protection`: the message of `ProtectionError` is in words, and `ProtectionRequirement` has `Display`. It printed
  both values in their Debug form.

### Added

- `petr-hw`: `PacModifier::try_from_components` and `PacModifier::COMPONENT_LIMIT`. `from_components` gives one
  modifier for two different contexts when a component is 2^21 or more (generation 1 of domain 0 and generation 0
  of domain 2^21), and still does. The checked form returns `None` for such a component, so a counter that
  reaches the limit is refused where it would be taken for another context. Test:
  `the_checked_form_refuses_a_component_that_would_be_taken_for_another`.
- A README for each crate, with its smallest use, a refusal and its limits. The code in it is tested.
- `petr-resource`: the examples `accounting`, `managed_or_not` and `bounded_operation`.
- Feature `liaise`, off by default, in the eight crates with an error type: a diagnostic code, a hint
  and the facts of each error. Errors and text are the same with and without it.
- `petr-core`: `SelectorWord::from_raw` and `SelectorWord::try_new`, `SplitTaggedNonNull::checked_word`.
- `petr-spatial`: `Morton2::decode`; `Morton2` is ordered, and it and `Point2` can be hashed.
- `petr-collections`: `KeyedArena`, `KeyedDispatchVec` and `ArenaEngine` are `Send` and `Sync` if the value
  is. The handles can be printed, compared and hashed whatever the value is.
- `petr-core`, `petr-temporal`: tagged pointers and temporal handles can be printed whatever the value is.
- `petr-resource`: handles, kinds, classes, operations and effects can be hashed.
- `petr-affinity`: `CpuId` has `Display`.
- The published packages carry this changelog: `CHANGELOG.md` in each package folder is a link to
  this file, and cargo packs its text.
- `petr-collections`: `#![forbid(unsafe_code)]`: the package has no `unsafe` code, and now says so.
- `petr-dispatch`: `#![forbid(unsafe_code)]`: the package has no `unsafe` code, and now says so.
- `petr-math`: `#![forbid(unsafe_code)]`: the package has no `unsafe` code, and now says so.
- `petr-resource`: `#![forbid(unsafe_code)]`: the package has no `unsafe` code, and now says so.
- `petr-spatial`: `#![forbid(unsafe_code)]`: the package has no `unsafe` code, and now says so.
- `petr`: `#![forbid(unsafe_code)]`: the package has no `unsafe` code, and now says so.
- `petr-hw`: `SoftwarePac` has `Debug`.
- `petr-temporal`: `PhaseTask` and `CyclicExecutive` have `Debug`: everything but the closures.
- `petr`: A test of the facade: every crate is under its module, and the core at the root is the
  same.

### Changed

- Messages do not repeat long input: a line of 1 MB in a configuration made a message of 2 MB.
- Messages of `petr-dispatch` show control characters and those that turn the direction of text by their
  number, as `\u{202e}`. They were copied from the configuration.
- Messages that name what was expected: `DispatchError` for text, selectors and operation types,
  `ResourceError::InvalidHandle`, `TemporalError::InvalidPeriod` and `PhaseCountTooLarge`, and
  `AffinityError`, which prints `CPU 3` in place of `CPU CpuId(3)`.
- Documentation: the README no longer promises what `petr` 0.1.0 on crates.io does not have, and
  `TESTING.md` names only files that are in this repository. The public items of `petr-temporal` and
  `petr-affinity` are documented.

## 0.2.1 (2026-12-23)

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
