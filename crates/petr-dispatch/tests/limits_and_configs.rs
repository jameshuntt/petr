//! Numbers at the limits of the operations, and configurations with mistakes in them. The
//! expected results come from `i128` arithmetic and from the tables below.

use petr_dispatch::{
    ChainProgram, ChainStep, DenseOpArg, DispatchError, OpArg, OpFrame, OperationTable,
    SelectorPermutation, dense_acc_add, dense_acc_mul, op_acc_add, op_acc_mul, op_octal_add,
    op_octal_multiply, op_octet_add, op_octet_encode, parse_selector, table_from_toml,
};

const EDGES: [i64; 11] = [
    i64::MIN,
    i64::MIN + 1,
    -4_294_967_297,
    -2,
    -1,
    0,
    1,
    2,
    4_294_967_297,
    i64::MAX - 1,
    i64::MAX,
];

/// Characters in a text that is too long for a message.
const LONG: usize = if cfg!(miri) { 1000 } else { 100_000 };

fn refused(result: Result<OpFrame, DispatchError>) -> String {
    match result {
        Err(DispatchError::InvalidInput(text)) => text,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn accumulator_arithmetic_is_exact_or_refused() {
    for start in EDGES {
        for n in EDGES {
            let cases = [
                (
                    i128::from(start) + i128::from(n),
                    op_acc_add(OpFrame::acc(start), &OpArg::n(n)),
                    dense_acc_add(OpFrame::acc(start), DenseOpArg::n(n)),
                ),
                (
                    i128::from(start) * i128::from(n),
                    op_acc_mul(OpFrame::acc(start), &OpArg::n(n)),
                    dense_acc_mul(OpFrame::acc(start), DenseOpArg::n(n)),
                ),
            ];
            for (exact, sparse, dense) in cases {
                assert_eq!(sparse, dense, "{start} and {n}");
                match i64::try_from(exact) {
                    Ok(value) => assert_eq!(sparse, Ok(OpFrame::acc(value)), "{start} and {n}"),
                    Err(_) => {
                        let text = refused(sparse);
                        assert!(text.contains(&start.to_string()), "{text}");
                        assert!(text.contains(&n.to_string()), "{text}");
                    }
                }
            }
        }
    }
}

/// The digits hold 32 bits without a sign. An argument that is no such number was cut to one:
/// adding -1 added 4294967295, and adding 2^32 + 1 added one.
#[test]
fn an_argument_of_a_digit_operation_has_to_fit_32_bits() {
    for n in EDGES {
        let results = [
            op_octal_add(OpFrame::text("17"), &OpArg::n(n)),
            op_octal_multiply(OpFrame::text("17"), &OpArg::n(n)),
            op_octet_add(OpFrame::text("F"), &OpArg::n(n)),
        ];
        let expected = [
            format!("{:o}", 15 + i128::from(n)),
            format!("{:o}", 15 * i128::from(n)),
            format!("{:X}", 15 + i128::from(n)),
        ];
        for (result, text) in results.into_iter().zip(expected) {
            if (0..=i64::from(u32::MAX)).contains(&n) {
                assert_eq!(result, Ok(OpFrame::text(text)), "{n}");
            } else {
                assert!(refused(result).contains(&n.to_string()), "{n}");
            }
        }
    }
}

#[test]
fn a_digit_result_stops_at_the_largest_value() {
    let top = OpFrame::text(format!("{:o}", u32::MAX));
    assert_eq!(op_octal_add(top.clone(), &OpArg::n(1)), Ok(top.clone()));
    assert_eq!(op_octal_multiply(top.clone(), &OpArg::n(2)), Ok(top));
    let top = OpFrame::text("FFFFFFFF");
    assert_eq!(op_octet_add(top.clone(), &OpArg::n(1)), Ok(top));
}

#[test]
fn a_text_that_is_no_number_is_refused_with_the_text_and_what_was_expected() {
    for text in ["", "8", "+7", "-1", " 7", "7_7", "40000000000", "٣"] {
        let message = refused(op_octal_add(OpFrame::text(text), &OpArg::n(1)));
        assert!(message.contains(&format!("{text:?}")), "{message}");
        assert!(message.contains("octal"), "{message}");
    }
    for text in ["", "G", "0x1", "+F", "100000000"] {
        let message = refused(op_octet_encode(OpFrame::text(text), &OpArg::default()));
        assert!(message.contains(&format!("{text:?}")), "{message}");
        assert!(message.contains("hex"), "{message}");
    }
}

#[test]
fn a_long_text_is_not_repeated_in_full() {
    let message = refused(op_octal_add(OpFrame::text("é".repeat(LONG)), &OpArg::n(1)));
    assert!(message.len() < 300, "{} bytes", message.len());

    let long = "é".repeat(LONG);
    for text in [
        format!("[operations]\n\"1\" = {{ type = \"{long}\n"),
        format!("[operations]\n\"1\" = {{ type = \"{long}\" }}"),
        format!("[operations]\n\"{long}\" = {{ type = \"nop\" }}"),
    ] {
        let message = table_from_toml(&text).unwrap_err().to_string();
        assert!(message.len() < 1000, "{} bytes", message.len());
        assert!(message.contains("éé"), "{message}");
    }
}

/// The map of a TOML table has no order, so of two names for one selector sometimes the one and
/// sometimes the other was kept.
#[test]
fn two_names_for_one_selector_are_refused() {
    let config = |a: &str, b: &str| {
        table_from_toml(&format!(
            "[operations]\n\"{a}\" = {{ type = \"acc_add\", value = 1 }}\n\
             \"{b}\" = {{ type = \"acc_add\", value = 2 }}\n"
        ))
    };
    for (a, b) in [
        ("0x10", "16"),
        ("0x0A", "0x0a"),
        ("0XFF", "255"),
        ("7", " 7"),
        ("07", "7"),
    ] {
        for _ in 0..if cfg!(miri) { 1 } else { 8 } {
            let error = config(a, b).unwrap_err();
            assert_eq!(
                error,
                config(b, a).unwrap_err(),
                "the order does not matter"
            );
            let text = error.to_string();
            assert!(text.contains(&format!("`{a}`")), "{text}");
            assert!(text.contains(&format!("`{b}`")), "{text}");
        }
    }
    assert!(config("0x10", "10").is_ok());
}

#[test]
fn of_several_mistakes_the_same_one_is_reported_every_time() {
    let text = "[operations]\n\
        \"0x03\" = { type = \"three\" }\n\
        \"0x01\" = { type = \"one\" }\n\
        \"0x02\" = { type = \"two\" }\n\
        \"0x04\" = { type = \"add_prefix\" }\n";
    for _ in 0..if cfg!(miri) { 2 } else { 32 } {
        assert_eq!(
            table_from_toml(text).unwrap_err(),
            DispatchError::UnknownOperationType("one".into())
        );
    }
}

#[test]
fn a_number_that_the_operation_cannot_use_is_refused_when_loading() {
    for (kind, param) in [
        ("octal_add", "value"),
        ("octet_add", "value"),
        ("octal_multiply", "multiplier"),
    ] {
        let load = |n: i64| {
            table_from_toml(&format!(
                "[operations]\n\"1\" = {{ type = \"{kind}\", {param} = {n} }}\n"
            ))
        };
        for n in [0, 1, i64::from(u32::MAX)] {
            assert!(load(n).unwrap().contains(1), "{kind} {n}");
        }
        for n in [-1, i64::from(u32::MAX) + 1, i64::MIN, i64::MAX] {
            let text = load(n).unwrap_err().to_string();
            for part in [kind, param, &n.to_string()] {
                assert!(text.contains(part), "{part} is not in: {text}");
            }
        }
    }
}

#[test]
fn each_mistake_in_a_config_has_a_message_that_leads_to_it() {
    let table = "[operations]\n";
    let cases: [(&str, &[&str]); 9] = [
        ("", &["operations"]),
        ("operations = 3", &["invalid type"]),
        ("[operations", &["invalid table header"]),
        ("\"1\" = { }", &["type"]),
        ("\"1\" = { type = 5 }", &["invalid type", "string"]),
        ("\"300\" = { type = \"nop\" }", &["`300`", "255"]),
        ("\"0x\" = { type = \"nop\" }", &["`0x`"]),
        ("\"1\" = { type = \"Nop\" }", &["Nop", "acc_mul", "nop"]),
        (
            "\"1\" = { type = \"nop\" }\n\"1\" = { type = \"nop\" }",
            &["duplicate key"],
        ),
    ];
    for (text, parts) in cases {
        let whole = if text.is_empty() || text.starts_with(['o', '[']) {
            text.to_string()
        } else {
            format!("{table}{text}")
        };
        let message = table_from_toml(&whole).unwrap_err().to_string();
        for part in parts {
            assert!(message.contains(part), "{part} is not in: {message}");
        }
    }
}

#[test]
fn every_selector_has_a_decimal_and_a_hex_name_and_nothing_else_is_one() {
    for selector in (0..=u8::MAX).step_by(if cfg!(miri) { 51 } else { 1 }) {
        for name in [
            format!("{selector}"),
            format!("0x{selector:02x}"),
            format!("0X{selector:X}"),
            format!("  {selector}\t"),
        ] {
            assert_eq!(parse_selector(&name), Ok(selector), "{name}");
        }
    }
    for name in [
        "", " ", "0x", "0x100", "256", "-1", "1.0", "x1", "0b1", "1 2",
    ] {
        assert!(parse_selector(name).is_err(), "{name:?}");
    }
}

fn step(function: u8, next: Option<usize>) -> ChainStep {
    ChainStep {
        selector: petr_core::SelectorWord::new(0, 0, function),
        arg: OpArg::default(),
        next,
    }
}

/// The guard is there for a cycle. A chain without one runs to its end at any length.
#[test]
fn a_long_chain_without_a_cycle_is_not_taken_for_one() {
    let mut table = OperationTable::new();
    table.register(1, "one", op_acc_add, OpArg::n(1));
    for length in [1usize, 63, 64, 65, if cfg!(miri) { 200 } else { 1000 }] {
        let mut chain = ChainProgram::new();
        for at in 0..length {
            chain.push(step(1, (at + 1 < length).then_some(at + 1)));
        }
        let end = chain.run(&table, 0, OpFrame::acc(0)).unwrap();
        assert_eq!(end.acc, length as i64);
    }
    let empty = ChainProgram::new();
    assert_eq!(
        empty.run(&table, 0, OpFrame::acc(0)),
        Err(DispatchError::InvalidContinuation(0))
    );
}

/// Each step of a cycle runs, up to the guard: the step after 64, or after four times the chain.
#[test]
fn a_cycle_is_stopped_where_the_guard_says() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let mut table = OperationTable::new();
    let counting = |frame, _: &OpArg| {
        RUNS.fetch_add(1, Ordering::Relaxed);
        Ok(frame)
    };
    table.register(1, "count", counting, OpArg::default());
    for (length, runs) in [(1, 65), (16, 65), (17, 69), (100, 401)] {
        let mut chain = ChainProgram::new();
        for at in 0..length {
            chain.push(step(1, Some((at + 1) % length)));
        }
        RUNS.store(0, Ordering::Relaxed);
        assert!(chain.run(&table, 0, OpFrame::acc(0)).is_err());
        assert_eq!(RUNS.load(Ordering::Relaxed), runs, "{length}");
    }
}

/// Programs are stored with shuffled selectors, so a seed has to keep its permutation. Written
/// out once more here, with a list from which one is drawn after the other.
#[test]
fn a_seed_keeps_its_permutation() {
    for seed in [1u64, 2, 0xDEAD_BEEF, u64::MAX] {
        let mut order: Vec<u8> = (0..=255).collect();
        let mut state = seed;
        for last in (1..256u64).rev() {
            for shift in [(13, true), (7, false), (17, true)] {
                let (by, left) = shift;
                state ^= if left { state << by } else { state >> by };
            }
            // Where `usize` has 32 bits, only so many of the state are used.
            let drawn = state as usize % (last as usize + 1);
            order.swap(last as usize, drawn);
        }
        let permutation = SelectorPermutation::from_seed(seed);
        for (logical, physical) in order.into_iter().enumerate() {
            assert_eq!(permutation.encode(logical as u8), physical, "seed {seed}");
        }
    }
    let rotation = SelectorPermutation::from_seed(0);
    for logical in 0..=u8::MAX {
        assert_eq!(rotation.encode(logical), logical.wrapping_add(1));
    }
}

#[test]
fn a_selector_word_is_registered_by_its_function_byte() {
    let mut table = OperationTable::new();
    let word = petr_core::SelectorWord::new(3, 4, 0x55);
    table.register_word(word, "add", op_acc_add, OpArg::n(2));
    assert_eq!(table.execute(0x55, OpFrame::acc(1)), Ok(OpFrame::acc(3)));
    let other = petr_core::SelectorWord::new(1, 1, 0x55);
    assert_eq!(
        table.execute_word(other, OpFrame::acc(1)),
        Ok(OpFrame::acc(3))
    );
}

/// The characters that turn the direction of text, end a line or begin a terminal sequence do not
/// reach a message, wherever in a configuration they are.
#[test]
fn messages_show_strange_characters_by_their_number() {
    let turning = ('\u{202A}'..='\u{202E}').chain('\u{2066}'..='\u{2069}');
    let others = ['\r', '\0', '\u{1B}', '\u{85}', '\u{2028}', '\u{200F}'];
    for c in turning.chain(others) {
        let escape = format!("\\u{:04X}", c as u32);
        let mut messages = vec![
            parse_selector(&format!("a{c}b")).unwrap_err().to_string(),
            DispatchError::UnknownOperationType(format!("a{c}b")).to_string(),
        ];
        for text in [
            format!("[operations]\n\"a{escape}b\" = {{ type = \"nop\" }}"),
            format!("[operations]\n\"1\" = {{ type = \"a{escape}b\" }}"),
            // Not TOML: the parser repeats the line.
            format!("[operations]\n\"1\" = {{ type = {c} }}"),
        ] {
            messages.push(table_from_toml(&text).unwrap_err().to_string());
        }
        // White space around a selector is ignored, so such a name can be a good one.
        let same = format!(
            "[operations]\n\"16\" = {{ type = \"nop\" }}\n\"16{escape}\" = {{ type = \"nop\" }}"
        );
        messages.push(table_from_toml(&same).unwrap_err().to_string());
        for message in messages {
            assert!(!message.contains(c), "{message:?}");
        }
    }
    assert_eq!(
        parse_selector("it's \"1\"").unwrap_err().to_string(),
        "invalid input: bad selector `it's \"1\"`: expected 0 to 255 or 0x00 to 0xFF",
    );
}

#[test]
fn a_long_name_for_a_selector_that_is_there_is_cut() {
    let long = format!("{}16", "0".repeat(LONG));
    assert_eq!(parse_selector(&long), Ok(16));
    let text = format!(
        "[operations]\n\"16\" = {{ type = \"nop\" }}\n\"{long}\" = {{ type = \"nop\" }}"
    );
    let message = table_from_toml(&text).unwrap_err().to_string();
    assert!(message.ends_with("are the same selector"), "{message:.200}");
    assert!(message.len() < 200, "{} bytes", message.len());
}
