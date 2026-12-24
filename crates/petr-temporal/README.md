# petr-temporal

When may something run? Windows over logical ticks, a clock that divides time into slots and
phases, a loop that runs tasks by it, and authorities whose grants end all at once.

```toml
[dependencies]
petr-temporal = "0.2"
```

## Smallest use

```rust
use petr_temporal::{Authority, Tick, Window};

// Open at ticks 0 and 2 of every four.
let window = Window::new(4, 0b0101, 0)?;
assert!(window.eligible(Tick(6)));
assert!(!window.eligible(Tick(7)));

let mut authority = Authority::new(1);
let capability = authority.issue(window);
authority.validate(capability, Tick(6))?;
# Ok::<(), petr_temporal::TemporalError>(())
```

## When something is wrong

```rust
# use petr_temporal::{Authority, Tick, Window};
# let window = Window::new(4, 0b0101, 0)?;
# let mut authority = Authority::new(1);
# let capability = authority.issue(window);
let early = authority.validate(capability, Tick(7)).unwrap_err();
assert_eq!(early.to_string(), "capability is not eligible at logical tick 7");

authority.transition()?; // ends everything that was issued
let ended = authority.validate(capability, Tick(8)).unwrap_err();
assert_eq!(ended.to_string(), "temporal authority generation has expired");
# Ok::<(), petr_temporal::TemporalError>(())
```

## A loop by the clock, and slots that went by

```rust
use petr_temporal::{CyclicExecutive, MissedWindowPolicy, PhaseId, PhaseTask};
use std::{num::NonZeroUsize, time::Duration};

let slot = Duration::from_millis(10);
let mut executive = CyclicExecutive::new(slot, NonZeroUsize::new(2).unwrap())?;
executive.add_task(PhaseTask::every_cycle("sample", PhaseId(0), |tick| {
    println!("slot {}", tick.slot_index);
}))?;
executive.set_missed_window_policy(MissedWindowPolicy::Error);

// `step` looks at the real clock; `step_at_elapsed` is for tests and simulations.
executive.step_at_elapsed(slot * 0)?;
let missed = executive.step_at_elapsed(slot * 4).unwrap_err();
assert_eq!(
    missed.to_string(),
    "missed cyclic slots: expected next slot 1, observed 4",
);

// It stays refused until the policy lets one step pass.
executive.set_missed_window_policy(MissedWindowPolicy::Skip);
assert_eq!(executive.step_at_elapsed(slot * 4)?.missed_slots, 3);
executive.set_missed_window_policy(MissedWindowPolicy::Error);
# Ok::<(), petr_temporal::TemporalError>(())
```

## Limits

- An authority knows its own by domain and generation. Give each one a domain of its own; a clone
  is a second one of the same domain.
- A `TemporalPointerAuthority` checks the phase and the generation. Whether the value is still
  there it cannot know.
- Tasks run on the thread that steps, one after the other. This is no real-time scheduler.

## Features

`liaise`: diagnostic codes `PTTM0001` to `PTTM0010` for `TemporalError`.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
