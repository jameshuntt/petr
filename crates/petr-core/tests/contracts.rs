//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use petr_core::{
    Key, LowTagLayout, PortHint, ProphecyBits, ResidualClass, SelectorWord, SplitTaggedNonNull,
    TagError, TaggedNonNull, ValueWord,
};
use test_spec_contract::contract_tests;
use test_spec_contract::error_system::ErrorSystem;
use test_spec_contract::round_trip::RoundTrip;
use test_spec_contract::total_function::TotalFunction;

struct Errors;

impl ErrorSystem for Errors {
    type Error = TagError;
    const VARIANTS: Option<usize> = Some(7);

    fn samples() -> Vec<TagError> {
        vec![
            TagError::LowBitsTooLarge { bits: 13, max: 12 },
            TagError::TagTooLarge { tag: 9, mask: 7 },
            TagError::NullAddress,
            TagError::Misaligned { addr: 9, align: 8 },
            TagError::KeyRevealFailed,
            TagError::ZeroModulus,
            TagError::BadResidue {
                modulus: 3,
                residue: 4,
            },
        ]
    }
    fn about() -> Vec<(TagError, Vec<&'static str>)> {
        vec![
            (
                TagError::LowBitsTooLarge { bits: 13, max: 12 },
                vec!["13", "12"],
            ),
            (
                TagError::TagTooLarge { tag: 9, mask: 7 },
                vec!["0x9", "0x7"],
            ),
            (
                TagError::Misaligned { addr: 9, align: 8 },
                vec!["0x9", "8 bytes"],
            ),
            (
                TagError::BadResidue {
                    modulus: 3,
                    residue: 4,
                },
                vec!["4", "3"],
            ),
        ]
    }
}

contract_tests!(error_system: errors = Errors);

/// All eighty prophecies. A byte that no prophecy packs into is read as one all the same.
struct Prophecy;

impl RoundTrip for Prophecy {
    type Value = ProphecyBits;
    type Repr = Vec<u8>;

    fn values() -> Vec<ProphecyBits> {
        let hints = [
            PortHint::Integer,
            PortHint::Vector,
            PortHint::Load,
            PortHint::Store,
            PortHint::Dispatch,
        ];
        (0..80u8)
            .map(|n| ProphecyBits {
                maybe_zero: n & 1 != 0,
                maybe_empty: n & 2 != 0,
                hot: n & 4 != 0,
                skip_hint: n & 8 != 0,
                port_hint: hints[usize::from(n >> 4)],
            })
            .collect()
    }
    fn encode(value: &ProphecyBits) -> Result<Vec<u8>, String> {
        Ok(vec![value.pack()])
    }
    fn decode(repr: &Vec<u8>) -> Result<ProphecyBits, String> {
        match repr[..] {
            [byte] => Ok(ProphecyBits::unpack(byte)),
            _ => Err("one byte".into()),
        }
    }
    fn same(a: &ProphecyBits, b: &ProphecyBits) -> bool {
        a == b
    }
    fn exempt() -> test_spec_contract::Exempt {
        &[(
            "a_changed_byte_is_noticed",
            "unpack answers every byte: bit 7 is not looked at, and a port hint nobody packs is Integer",
        )]
    }
}

contract_tests!(round_trip_bytes: prophecy = Prophecy);

/// The three parts of a selector: a part that does not fit is refused, not cut.
struct Selector;

impl TotalFunction for Selector {
    const ARGS: &'static [&'static str] = &["trait_id", "impl_id", "function_id"];

    fn call(args: &[u64]) -> Result<String, String> {
        let [a, b, c] = [args[0], args[1], args[2]].map(|part| part as u8);
        let word = SelectorWord::try_new(a, b, c).map_err(|error| error.to_string())?;
        assert_eq!(SelectorWord::from_raw(word.raw()), word);
        Ok(format!(
            "{} {} {} {}",
            word.trait_id(),
            word.impl_id(),
            word.function_id(),
            word.table_index()
        ))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let [a, b, c] = [args[0], args[1], args[2]].map(|part| part % 256);
        Some(if a < 16 && b < 16 {
            Ok(format!("{a} {b} {c} {c}"))
        } else {
            Err(())
        })
    }
    fn more() -> Vec<u64> {
        vec![15, 16, 17, 240]
    }
}

contract_tests!(total_function: selector = Selector);

/// A 32-bit number carried as an immediate, and an even word carried as a handle.
struct Immediate;

impl TotalFunction for Immediate {
    const ARGS: &'static [&'static str] = &["bits"];

    fn call(args: &[u64]) -> Result<String, String> {
        let number = args[0] as u32 as i32;
        let (immediate, handle) = (ValueWord::immediate_i31(number), ValueWord::handle(args[0]));
        Ok(format!(
            "{} {:?} {} {:?} {}",
            immediate.is_immediate(),
            immediate.as_i31(),
            handle.is_immediate(),
            handle.as_i31(),
            handle.raw()
        ))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let number = args[0] as u32 as i32;
        let even = args[0] - args[0] % 2;
        Some(Ok(format!("true Some({number}) false None {even}")))
    }
}

contract_tests!(total_function: immediate = Immediate);

/// An address and a tag, masked with a key and revealed with it.
struct Masked;

impl TotalFunction for Masked {
    const ARGS: &'static [&'static str] = &["seed", "addr", "tag"];

    fn call(args: &[u64]) -> Result<String, String> {
        let key = Key::<3>::from_seed(args[0]);
        let (addr, tag) = (args[1] as usize, args[2] as usize);
        if tag == 0 && addr == key.mask() {
            return Ok("the one address without a word".into());
        }
        let word = key
            .mask_addr(addr, tag)
            .map_err(|error| error.to_string())?;
        let revealed = key.reveal_addr(word).map_err(|error| error.to_string())?;
        Ok(format!(
            "{revealed} {}",
            LowTagLayout::<3>::low_tag(word.get())
        ))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let (addr, tag) = (args[1], args[2]);
        let taken = addr != 0 && addr % 8 == 0 && tag < 8;
        Some(if taken {
            Ok(format!("{addr} {tag}"))
        } else {
            Err(())
        })
    }
}

contract_tests!(total_function: masked = Masked);

/// Any word, read as a tagged pointer and as a split one: the parts make the word again.
struct AnyWord;

impl TotalFunction for AnyWord {
    const ARGS: &'static [&'static str] = &["clean", "low"];

    fn call(args: &[u64]) -> Result<String, String> {
        let word = (args[0] ^ (args[1] & 7)) as usize;
        let split = SplitTaggedNonNull::<u64, 3>::from_word(word);
        if let Ok(split) = split {
            assert_eq!(split.word(), word);
            assert_eq!(split.checked_word(), Some(word));
        }
        let tagged = TaggedNonNull::<u64, 3>::from_word(word).map_err(|error| error.to_string())?;
        Ok(format!("{} {}", tagged.clean_addr(), tagged.tag()))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let word = args[0] ^ (args[1] % 8);
        let (clean, tag) = (word / 8 * 8, word % 8);
        Some(if clean == 0 {
            Err(())
        } else {
            Ok(format!("{clean} {tag}"))
        })
    }
}

contract_tests!(total_function: any_word = AnyWord);

struct Residue;

impl TotalFunction for Residue {
    const ARGS: &'static [&'static str] = &["modulus", "residue", "word"];

    fn call(args: &[u64]) -> Result<String, String> {
        let [modulus, residue, word] = [args[0], args[1], args[2]].map(|n| n as usize);
        let class = ResidualClass::new(modulus, residue).map_err(|error| error.to_string())?;
        Ok(format!("{} {}", class.check(word), class.residue_of(word)))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let [modulus, residue, word] = [args[0], args[1], args[2]];
        Some(match word.checked_rem(modulus) {
            Some(rest) if residue < modulus => Ok(format!("{} {rest}", rest == residue)),
            _ => Err(()),
        })
    }
}

contract_tests!(total_function: residue = Residue);
