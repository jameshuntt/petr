//! What the public types have in common with the sibling packages.

use std::num::NonZeroUsize;
use std::time::Duration;

use petr_temporal::{CyclicExecutive, PhaseId, PhaseTask};

#[test]
fn an_executive_prints_its_clock_and_its_tasks() {
    let mut executive =
        CyclicExecutive::new(Duration::from_millis(10), NonZeroUsize::new(2).unwrap()).unwrap();
    executive
        .add_task(PhaseTask::every_cycle("sample", PhaseId(1), |_| {}))
        .unwrap();
    let text = format!("{executive:?}");
    assert!(
        text.starts_with("CyclicExecutive { clock: PhaseClock {"),
        "{text}"
    );
    let task = "tasks: [PhaseTask { name: \"sample\", phase: PhaseId(1), every_cycles: 1, \
                cycle_offset: 0, last_fired_slot: None, .. }]";
    assert!(text.contains(task), "{text}");
}
