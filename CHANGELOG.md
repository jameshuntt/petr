# Changelog

## 0.1.2 (2026-12-27)

`petr-core`, `petr-collections`, `petr-dispatch`, `petr-resource` and `petr-spatial`: the corrections of 0.2.2 that apply to
this line. `petr` 0.1.0 and `ob-serve-a-bowl` take them with the next `cargo update`.

### Fixed

- `petr-collections`: a destructor that panics during `KeyedArena::clear`, `PagedKeyedArena::clear`
  or `reset_retain_pages` left the arena with wrong counts, and later insertions panicked. It is
  empty and usable now, and the values after the one that panicked are dropped too.
- `petr-collections`: the pointers in the handles of `TaggedVec`, `KeyedTaggedVec`, `DispatchVec` and
  `TaggedSlab` were made before the box was moved to its place, so that reading through them, which
  their documentation allows, was undefined behavior (Miri, Stacked Borrows).
- `petr-collections`: `PagedKeyedArena::reserve_entries` panicked, or allocated without end, for more
  entries than there can be. It is `CapacityExceeded` now.
- `petr-collections`: `ArenaEngine::decode_handle` accepted some damaged `prophecy` bytes.
- `petr-collections`: `PagedKeyedArena::insert` stopped for good at the first new slot that is not
  aligned for the low bits, although the slots after it were. It passes over such a slot when one of
  the next `PAGE_SIZE` new slots takes the value.
- `petr-core`: `KeyedTaggedNonNull::reveal` with a wrong key gave a pointer to a wrong address where it
  knew the right one. It is `TagError::KeyRevealFailed` now, which nothing returned before.
- `petr-core`: `Key::mask_addr` accepted address zero and made a word that cannot be revealed.
- `petr-core`: `{:?}` of `Key`, `KeyMaterial` and everything that has a key printed the mask, and that of
  `KeyedTaggedNonNull` the masked word and the address, which together give it.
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
- `petr-resource`: `{:?}` of a `ResourceHandle` and of a `ResourceManager` printed the check word beside
  everything that it is made of, which gives the mask of the key. The word is left out now.

## 0.1.1 (2026-12-23)

`petr-resource` and `petr-collections` only. The other crates of the 0.1 line stay at 0.1.0, and
`petr` 0.1.0 takes both corrections with the next `cargo update`.

### Fixed

- `petr-resource`: `ResourceManager::allocate` accepted a selector for any operation. With
  `Release` or `Shrink` it added chunks to the pool and issued a handle whose release added them
  again: a pool of 2 ended at 6. With `Commit` on RAM or storage it ended at 4. With an operation
  that means nothing for file patches or network requests, the release took away work that others
  had queued. Such a selector is now refused with `ResourceError::InvalidHandle`, because no
  handle could stand for it, and the pool stays as it was. `Allocate` and `Grow` on RAM and
  storage, and `Commit` on file patches and network requests, work as before.
  Proof: `capacity_conservation.rs` (13 of its 25 tests fail on 0.1.0), `reference_model.rs`.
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
  `no_handle_is_issued_twice_across_the_end` (8 tests fail on 0.1.0).
- `petr-collections`: `KeyedArena::insert` cut a slot index of 2^32 or more short. It panics now;
  `try_insert` returns `CapacityExceeded`.

### Added

- `petr-resource`: `ResourceManager::try_allocate` and `ResourceScheduler::try_dispatch`. They do
  what `allocate` and `dispatch` do, and give the exact reason of a refusal as the new
  `ResourceRefusal`. `ResourceError` has the same four variants as before and is still exhaustive.
- `petr-resource`: `ResourceEffect`, `ResourceOp::effect_on`, `ResourceSelector::effect`: what an
  operation does to the chunks of a kind.
- `petr-resource`: `ResourceManager::acquire`, which takes a kind and no operation.
- `petr-collections`: `KeyedArena::try_insert`.
