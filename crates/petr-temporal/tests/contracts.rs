//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use std::num::NonZeroUsize;
use std::time::Duration;

use petr_core::TagError;
use petr_temporal::{PhaseClock, TemporalError, Tick, Window};
use test_spec_contract::contract_tests;
use test_spec_contract::error_system::ErrorSystem;
use test_spec_contract::total_function::TotalFunction;

struct Errors;

impl ErrorSystem for Errors {
    type Error = TemporalError;
    const VARIANTS: Option<usize> = Some(10);

    fn samples() -> Vec<TemporalError> {
        use TemporalError::*;
        vec![
            InvalidPeriod,
            EmptyWindow,
            BitsOutsidePeriod,
            PhaseCountTooLarge,
            WrongDomain,
            ExpiredAuthority,
            PhaseMismatch {
                expected: 3,
                found: 4,
            },
            NotEligible { tick: 9 },
            MissedSlots {
                expected: 5,
                observed: 8,
            },
        ]
    }
    fn wrapping() -> Vec<TemporalError> {
        vec![TagError::NullAddress.into()]
    }
    fn about() -> Vec<(TemporalError, Vec<&'static str>)> {
        Self::samples()
            .into_iter()
            .skip(6)
            .zip([vec!["3", "4"], vec!["9"], vec!["5", "8"]])
            .collect()
    }
}

contract_tests!(error_system: errors = Errors);

/// Whether a window is open at a tick: bit `(tick + offset) mod period` of the mask.
struct Eligible;

impl TotalFunction for Eligible {
    const ARGS: &'static [&'static str] = &["period", "phase_offset", "tick"];

    fn call(args: &[u64]) -> Result<String, String> {
        let (period, offset) = (args[0] as u8, args[1] as u8);
        // every third bit of the period, and the last one
        let open = (0..u32::from(period.min(64)))
            .filter(|bit| bit % 3 == 0 || *bit + 1 == u32::from(period))
            .fold(0u64, |mask, bit| mask | 1 << bit);
        let window = Window::new(period, open, offset).map_err(|error| error.to_string())?;
        Ok(window.eligible(Tick(args[2])).to_string())
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let (period, offset) = (u128::from(args[0] % 256), u128::from(args[1] % 256));
        if period == 0 || period > 64 {
            return Some(Err(()));
        }
        let phase = (u128::from(args[2]) + offset) % period;
        Some(Ok((phase % 3 == 0 || phase + 1 == period).to_string()))
    }
}

contract_tests!(total_function: eligible = Eligible);

/// What a clock shows after any time, with slots of any length.
struct Shown;

impl TotalFunction for Shown {
    const ARGS: &'static [&'static str] = &["elapsed_secs", "slot_nanos", "phases"];

    fn call(args: &[u64]) -> Result<String, String> {
        let phases = NonZeroUsize::new(args[2] as usize).ok_or("no phases")?;
        let clock = PhaseClock::new(Duration::from_nanos(args[1]), phases)
            .map_err(|error| error.to_string())?;
        let elapsed = Duration::new(args[0], 999_999_999);
        let tick = clock.tick_at_elapsed(elapsed);
        assert_eq!(clock.phase_at_elapsed(elapsed), tick.phase);
        Ok(format!(
            "{} {} {}",
            tick.slot_index, tick.cycle_index, tick.phase.0
        ))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let [secs, slot, phases] = [args[0], args[1], args[2]].map(u128::from);
        if slot == 0 || phases == 0 || phases > 256 {
            return Some(Err(()));
        }
        let index = (secs * 1_000_000_000 + 999_999_999) / slot;
        Some(Ok(format!("{index} {} {}", index / phases, index % phases)))
    }
}

contract_tests!(total_function: shown = Shown);
