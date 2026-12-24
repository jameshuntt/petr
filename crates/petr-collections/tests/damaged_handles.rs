//! Encoded handles with one part damaged.

use petr_collections::{ArenaEngine, EncodedArenaHandle};
use petr_core::{Key, PortHint, ProphecyBits, SelectorWord};
use petr_dispatch::OperationTable;

#[repr(align(16))]
#[derive(Debug, PartialEq)]
struct Item(u64);

fn selector() -> SelectorWord {
    SelectorWord::new(1, 2, 3)
}

fn prophecy() -> ProphecyBits {
    ProphecyBits::unpack(0)
}

/// Every single damaged bit of an encoded handle, except in the copy of the tag, which is said
/// to be for logs only.
#[test]
fn a_damaged_bit_is_refused_wherever_it_is() {
    let table = OperationTable::new();
    let mut engine = ArenaEngine::<Item, 4>::with_key_and_table(Key::from_seed(5), table);
    for lane in [PortHint::Integer, PortHint::Dispatch] {
        let prophecy = ProphecyBits {
            port_hint: lane,
            ..prophecy()
        };
        let handle = engine.insert(Item(1), 9, selector(), prophecy).unwrap();
        let good = engine.encode_handle(handle).unwrap();
        assert_eq!(engine.decode_handle(good), Ok(handle));

        let mut damaged = Vec::new();
        for bit in 0..32 {
            damaged.push(EncodedArenaHandle {
                index: good.index ^ (1 << bit),
                ..good
            });
            damaged.push(EncodedArenaHandle {
                generation: good.generation ^ (1 << bit),
                ..good
            });
        }
        for bit in 0..usize::BITS {
            damaged.push(EncodedArenaHandle {
                check: good.check ^ (1 << bit),
                ..good
            });
        }
        for bit in 0..16 {
            damaged.push(EncodedArenaHandle {
                selector: good.selector ^ (1 << bit),
                ..good
            });
        }
        // All of them, because several bytes are read as the same bits.
        for byte in (0..=u8::MAX).filter(|byte| *byte != good.prophecy) {
            damaged.push(EncodedArenaHandle {
                prophecy: byte,
                ..good
            });
        }
        damaged.push(EncodedArenaHandle { check: 0, ..good });
        for bad in damaged {
            assert!(engine.decode_handle(bad).is_err(), "{bad:?} for {good:?}");
        }
        let relabelled = EncodedArenaHandle { tag: 1, ..good };
        assert_eq!(engine.decode_handle(relabelled), Ok(handle));
    }
}
