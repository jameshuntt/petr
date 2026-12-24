//! Every short sequence of operations on the generation counter, across the end of the 32-bit
//! counter, against the two things an arena needs from it.
//!
//! The counter is a private module. It is taken in by its path: it has no dependencies.

#[allow(dead_code)]
#[path = "../src/generations.rs"]
mod generations;

use generations::Generations;

const SLOTS: usize = 3;

#[derive(Clone, Copy, Debug)]
enum Op {
    Issue(usize),
    Skip,
}

/// What must hold: a slot never gets a number that it had, never zero, its numbers go up, `next`
/// says what `issue` gives, and a slot that got `None` once gets `None` for ever (retired).
fn run(left: u32, ops: &[Op]) {
    let mut g = Generations::new();
    let mut last = [0u32; SLOTS];
    let mut retired = [false; SLOTS];
    for (slot, last) in last.iter_mut().enumerate() {
        *last = g.issue(slot).unwrap();
    }
    g.wind(left);
    for op in ops {
        match *op {
            Op::Skip => g.skip(),
            Op::Issue(slot) => {
                let told = g.next(slot);
                let got = g.issue(slot);
                assert_eq!(told, got, "left {left} {ops:?}");
                match got {
                    Some(number) => {
                        assert!(!retired[slot], "left {left} {ops:?}: retired slot used");
                        assert!(number > last[slot], "left {left} {ops:?}: {number} again");
                        last[slot] = number;
                    }
                    None => {
                        // Only a slot that has had the largest number has none left.
                        assert_eq!(last[slot], u32::MAX, "left {left} {ops:?}");
                        retired[slot] = true;
                    }
                }
            }
        }
    }
}

#[test]
fn every_sequence_of_eight_operations_across_the_end() {
    let ops = [Op::Issue(0), Op::Issue(1), Op::Issue(2), Op::Skip];
    let depth = if cfg!(miri) { 4 } else { 8 };
    let mut sequence = vec![ops[0]; depth];
    for left in 0..=5 {
        for code in 0..(ops.len() as u64).pow(depth as u32) {
            let mut rest = code;
            for place in sequence.iter_mut() {
                *place = ops[(rest % ops.len() as u64) as usize];
                rest /= ops.len() as u64;
            }
            run(left, &sequence);
        }
    }
}

/// A slot that was never used begins at one after the end, and has all its numbers.
#[test]
fn a_new_slot_after_the_end_begins_at_one() {
    let mut g = Generations::new();
    g.wind(0);
    assert!(g.may_have_retired());
    assert_eq!(g.issue(40), Some(1));
    assert_eq!(g.issue(40), Some(2));
    assert_eq!(g.next(41), Some(1));
}
