//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use petr_dispatch::{
    DispatchError, OpArg, OpFrame, SelectorPermutation, op_acc_add, op_acc_mul, op_octal_add,
    op_octal_multiply, op_octet_add, op_octet_encode, parse_selector, table_from_toml,
};
use test_spec_contract::contract_tests;
use test_spec_contract::error_system::ErrorSystem;
use test_spec_contract::parser::TextParser;
use test_spec_contract::total_function::TotalFunction;

struct Errors;

impl ErrorSystem for Errors {
    type Error = DispatchError;
    const VARIANTS: Option<usize> = Some(5);

    fn samples() -> Vec<DispatchError> {
        vec![
            DispatchError::OperationNotFound(16),
            DispatchError::InvalidInput("`9` is not an octal number".into()),
            DispatchError::UnknownOperationType("add".into()),
            DispatchError::MissingParam {
                op: "octal_add".into(),
                param: "value",
            },
            DispatchError::InvalidContinuation(7),
        ]
    }
    fn about() -> Vec<(DispatchError, Vec<&'static str>)> {
        Self::samples()
            .into_iter()
            .zip([
                vec!["0x10"],
                vec!["`9`"],
                vec!["add", "octal_add", "acc_mul"],
                vec!["`value`", "`octal_add`"],
                vec!["7"],
            ])
            .collect()
    }
}

contract_tests!(error_system: errors = Errors);

struct Selector;

impl TextParser for Selector {
    type Value = u8;
    type Error = DispatchError;

    fn parse(text: &str) -> Result<u8, DispatchError> {
        parse_selector(text)
    }
    fn words() -> Vec<&'static str> {
        vec!["0x", "0X", "10", "f", "-", "+"]
    }
    fn valid() -> Vec<&'static str> {
        vec!["0", "255", "0x00", "0xFF", " 0x10 ", "32"]
    }
    fn invalid() -> Vec<&'static str> {
        vec!["", "256", "0x", "0x100", "-1", "ten", "1 0"]
    }
    fn print(value: &u8) -> Option<String> {
        Some(format!("{value:#04x}"))
    }
    fn atoms() -> Vec<&'static str> {
        vec!["255", "0xFF", "0x10"]
    }
}

contract_tests!(text_parser: selector = Selector);

/// A configuration, read into the names of the table it makes.
struct Config;

impl TextParser for Config {
    type Value = Vec<u8>;
    type Error = DispatchError;

    fn parse(text: &str) -> Result<Vec<u8>, DispatchError> {
        let table = table_from_toml(text)?;
        Ok((0..=255).filter(|n| table.contains(*n)).collect())
    }
    fn words() -> Vec<&'static str> {
        vec![
            "[operations.\"0x10\"]\n",
            "type = \"nop\"\n",
            "type = \"octal_add\"\n",
            "value = 1\n",
            "\"",
            "=",
        ]
    }
    fn valid() -> Vec<&'static str> {
        vec![
            "[operations.\"0x10\"]\ntype = \"octal_add\"\nvalue = 1\n",
            "[operations.1]\ntype = \"acc_mul\"\nmultiplier = 3\n[operations.2]\ntype = \"nop\"\n",
        ]
    }
    fn invalid() -> Vec<&'static str> {
        vec![
            "",
            "operations = 1",
            "[operations.x]\ntype = \"nop\"",
            "[operations.1]\ntype = \"add\"",
            "[operations.1]\ntype = \"octal_add\"",
            "[operations.1]\ntype = \"octal_add\"\nvalue = -1",
        ]
    }
    fn nested() -> Vec<(&'static str, &'static str, &'static str)> {
        vec![("[", "", "]"), ("a = [", "", "]"), ("a = {b = ", "1", "}")]
    }
}

contract_tests!(text_parser: config = Config);

fn text(result: Result<OpFrame, DispatchError>) -> Result<String, String> {
    result
        .map(|frame| frame.text)
        .map_err(|error| error.to_string())
}

/// The operations on digits: numbers of 32 bits, a larger result stops at the largest.
struct Digits;

impl TotalFunction for Digits {
    const ARGS: &'static [&'static str] = &["operation", "text", "argument"];

    fn call(args: &[u64]) -> Result<String, String> {
        let (n, argument) = (args[1], OpArg::n(args[2] as i64));
        match args[0] {
            0 => text(op_octal_add(OpFrame::text(format!("{n:o}")), &argument)),
            1 => text(op_octal_multiply(
                OpFrame::text(format!("{n:o}")),
                &argument,
            )),
            2 => text(op_octet_add(OpFrame::text(format!("{n:x}")), &argument)),
            _ => text(op_octet_encode(OpFrame::text(format!("{n:x}")), &argument)),
        }
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let largest = u64::from(u32::MAX);
        let (n, argument) = (args[1], args[2]);
        let encode = args[0] > 2;
        if n > largest || (!encode && argument > largest) {
            return Some(Err(()));
        }
        Some(Ok(match args[0] {
            0 => format!("{:o}", (n + argument).min(largest)),
            1 => format!("{:o}", (n * argument).min(largest)),
            2 => format!("{:X}", (n + argument).min(largest)),
            _ => format!("{n:X}"),
        }))
    }
}

contract_tests!(total_function: digits = Digits);

/// The accumulator is an `i64`; a result that does not fit is refused.
struct Accumulator;

impl TotalFunction for Accumulator {
    const ARGS: &'static [&'static str] = &["acc", "argument"];

    fn call(args: &[u64]) -> Result<String, String> {
        let (acc, argument) = (args[0] as i64, OpArg::n(args[1] as i64));
        let sum = op_acc_add(OpFrame::acc(acc), &argument);
        let product = op_acc_mul(OpFrame::acc(acc), &argument);
        let shown = |result: Result<OpFrame, DispatchError>| match result {
            Ok(frame) => frame.acc.to_string(),
            Err(_) => "refused".into(),
        };
        Ok(format!("{} {}", shown(sum), shown(product)))
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let (acc, argument) = (i128::from(args[0] as i64), i128::from(args[1] as i64));
        let shown = |n: i128| match i64::try_from(n) {
            Ok(n) => n.to_string(),
            Err(_) => "refused".into(),
        };
        Some(Ok(format!(
            "{} {}",
            shown(acc + argument),
            shown(acc * argument)
        )))
    }
}

contract_tests!(total_function: accumulator = Accumulator);

/// A permutation from any seed gives every selector back.
struct Permutation;

impl TotalFunction for Permutation {
    const ARGS: &'static [&'static str] = &["seed", "logical"];

    fn call(args: &[u64]) -> Result<String, String> {
        let permutation = SelectorPermutation::from_seed(args[0]);
        let logical = args[1] as u8;
        Ok(permutation.decode(permutation.encode(logical)).to_string())
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        Some(Ok((args[1] % 256).to_string()))
    }
}

contract_tests!(total_function: permutation = Permutation);
