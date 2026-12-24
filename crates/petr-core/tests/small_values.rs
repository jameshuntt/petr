//! The small encodings over their whole domain, against tables and arithmetic written here.

use petr_core::{PortHint, ProphecyBits, ResidualRouter, SelectorWord, TagError, ValueWord};

#[test]
fn every_selector_word_comes_back_from_its_number() {
    for raw in (0..=u16::MAX).step_by(if cfg!(miri) { 257 } else { 1 }) {
        let word = SelectorWord::from_raw(raw);
        assert_eq!(word.raw(), raw);
        let (high, middle) = ((raw / 4096) as u8, (raw / 256 % 16) as u8);
        assert_eq!(
            (word.trait_id(), word.impl_id(), word.function_id()),
            (high, middle, (raw % 256) as u8)
        );
        assert_eq!(SelectorWord::new(high, middle, (raw % 256) as u8), word);
    }
}

#[test]
fn an_id_that_does_not_fit_is_cut_by_new_and_refused_by_try_new() {
    for id in 0..=u8::MAX {
        assert_eq!(SelectorWord::new(id, 0, 0).trait_id(), id % 16);
        assert_eq!(SelectorWord::new(0, id, 0).impl_id(), id % 16);
        let refused = Err(TagError::TagTooLarge {
            tag: id as usize,
            mask: 15,
        });
        if id < 16 {
            assert_eq!(
                SelectorWord::try_new(id, id, 7),
                Ok(SelectorWord::new(id, id, 7))
            );
        } else {
            assert_eq!(SelectorWord::try_new(id, 0, 7), refused);
            assert_eq!(SelectorWord::try_new(0, id, 7), refused);
            assert_eq!(SelectorWord::try_new(15, id, 7), refused);
        }
    }
}

/// 80 bytes stand for something. The others are read as the nearest of these, so two bytes can
/// mean one thing; who needs to notice compares `unpack(byte).pack()` with the byte.
#[test]
fn every_prophecy_byte_is_read_and_80_of_them_are_exact() {
    let lanes = [
        PortHint::Integer,
        PortHint::Vector,
        PortHint::Load,
        PortHint::Store,
        PortHint::Dispatch,
    ];
    let mut exact = 0;
    for byte in 0..=u8::MAX {
        let bits = ProphecyBits::unpack(byte);
        assert_eq!(bits.maybe_zero, byte % 2 == 1);
        assert_eq!(bits.maybe_empty, byte / 2 % 2 == 1);
        assert_eq!(bits.hot, byte / 4 % 2 == 1);
        assert_eq!(bits.skip_hint, byte / 8 % 2 == 1);
        let lane = byte as usize / 16;
        if let Some(hint) = lanes.get(lane % 8) {
            assert_eq!(bits.port_hint, *hint);
        } else {
            assert_eq!(bits.port_hint, PortHint::Integer);
        }
        assert_eq!(bits.pack() == byte, lane < 5);
        exact += usize::from(lane < 5);
    }
    assert_eq!(exact, 80);
}

#[test]
fn an_immediate_holds_every_i32() {
    let edges = [i32::MIN, i32::MIN + 1, -(1 << 30) - 1, -(1 << 30), -1, 0, 1];
    let more = [(1 << 30) - 1, 1 << 30, i32::MAX - 1, i32::MAX];
    let spread = (0..64).map(|bit| (1i64 << (bit % 32)) as i32);
    for value in edges.into_iter().chain(more).chain(spread) {
        let word = ValueWord::immediate_i31(value);
        assert!(word.is_immediate());
        assert_eq!(word.as_i31(), Some(value));
    }
}

#[test]
fn a_handle_loses_its_lowest_bit_only() {
    for raw in [0, 1, 2, 3, u64::MAX, 1 << 63] {
        let word = ValueWord::handle(raw);
        assert_eq!(word.raw(), raw / 2 * 2);
        assert_eq!(word.as_i31(), None);
    }
}

#[test]
fn a_router_of_one_and_the_largest_word() {
    let router = ResidualRouter::new(1).unwrap().set(0, 7).unwrap();
    assert_eq!(router.selector_for(usize::MAX), 7);
    let router = ResidualRouter::new(16).unwrap().set(15, 9).unwrap();
    assert_eq!(router.selector_for(usize::MAX), 9);
    assert_eq!(ResidualRouter::new(0).unwrap_err(), TagError::ZeroModulus);
}
