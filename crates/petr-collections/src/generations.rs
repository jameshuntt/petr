//! The numbers that tell the successive occupants of one slot apart.

/// Hands out a generation for a slot, and never the same one twice for the same slot.
///
/// There is one counter for all slots, so a new number is larger than every earlier one. Once
/// the counter has reached `u32::MAX`, each slot goes on by itself from the last number it had.
/// A slot whose last number was `u32::MAX` has none left: it is retired and must stay vacant.
/// So the counter running out stops nothing; it costs, from then on, one slot for every
/// 2^32 uses.
///
/// This outlives the entries: `clear` and `reset` of an arena must not forget it.
#[derive(Debug)]
pub(crate) struct Generations {
    counter: u32,
    /// The last number of each slot; zero, which is never handed out, for none.
    last: Vec<u32>,
}

impl Generations {
    pub(crate) const fn new() -> Self {
        Self {
            counter: 0,
            last: Vec::new(),
        }
    }

    /// The number the next occupant of `slot` would get. `None` if the slot is retired.
    pub(crate) fn next(&self, slot: usize) -> Option<u32> {
        match self.counter.checked_add(1) {
            Some(next) => Some(next),
            None => self.last.get(slot).copied().unwrap_or(0).checked_add(1),
        }
    }

    /// Hand out [`next`](Self::next).
    pub(crate) fn issue(&mut self, slot: usize) -> Option<u32> {
        let generation = self.next(slot)?;
        self.counter = self.counter.saturating_add(1);
        if self.last.len() <= slot {
            self.last.resize(slot + 1, 0);
        }
        self.last[slot] = generation;
        Some(generation)
    }

    /// Leave one number out, as long as the counter has any.
    pub(crate) fn skip(&mut self) {
        self.counter = self.counter.saturating_add(1);
    }

    /// Whether there can be retired slots at all.
    pub(crate) const fn may_have_retired(&self) -> bool {
        self.counter == u32::MAX
    }

    /// Wind the counter forward until `left` numbers remain.
    #[cfg(test)]
    pub(crate) fn wind(&mut self, left: u32) {
        self.counter = u32::MAX - left;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_slot_goes_on_by_itself_when_the_counter_has_run_out() {
        let mut g = Generations::new();
        assert_eq!(
            [g.issue(0), g.issue(1), g.issue(2)],
            [Some(1), Some(2), Some(3)]
        );
        g.wind(1);
        assert!(!g.may_have_retired());
        assert_eq!(g.issue(0), Some(u32::MAX));
        assert!(g.may_have_retired());
        // Slot 0 is retired; the others and a new one are not.
        for _ in 0..2 {
            assert_eq!((g.next(0), g.issue(0)), (None, None));
        }
        assert_eq!(
            [g.issue(1), g.issue(1), g.issue(2)],
            [Some(3), Some(4), Some(4)]
        );
        assert_eq!(
            [g.issue(7), g.issue(7), g.issue(5)],
            [Some(1), Some(2), Some(1)]
        );
    }

    #[test]
    fn a_slot_retires_at_its_own_last_number() {
        let mut g = Generations::new();
        g.wind(0);
        assert_eq!(g.issue(3), Some(1));
        g.last[3] = u32::MAX - 1;
        assert_eq!(
            [g.issue(3), g.issue(3), g.issue(3)],
            [Some(u32::MAX), None, None]
        );
    }

    #[test]
    fn skipping_does_not_go_past_the_end() {
        let mut g = Generations::new();
        g.wind(1);
        g.skip();
        g.skip();
        assert_eq!([g.issue(0), g.issue(0)], [Some(1), Some(2)]);
    }
}
