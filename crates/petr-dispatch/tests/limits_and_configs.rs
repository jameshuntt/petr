//! Numbers at the limits of the operations, and configurations with mistakes in them.

use petr_dispatch::{
    DenseOpArg, DispatchError, OpArg, OpFrame, dense_acc_add, dense_acc_mul, op_acc_add,
    op_acc_mul, op_octal_add, op_octal_multiply, op_octet_add, table_from_toml,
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
