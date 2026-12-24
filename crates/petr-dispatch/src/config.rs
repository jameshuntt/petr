use std::collections::HashMap;

use serde::Deserialize;

use crate::{
    DispatchError, DispatchResult, OpArg, OperationTable,
    builtins::{digits_arg, printable, short_name, shortened},
    op_acc_add, op_acc_mul, op_add_prefix, op_add_suffix, op_nop, op_octal_add, op_octal_multiply,
    op_octet_add, op_octet_encode,
};

/// Top-level operation TOML config.
#[derive(Debug, Deserialize)]
pub struct OperationConfig {
    /// Operation declarations keyed by hex or decimal selector string.
    pub operations: HashMap<String, OperationDefinition>,
}

/// One operation declaration.
#[derive(Debug, Deserialize)]
pub struct OperationDefinition {
    /// Operation kind.
    #[serde(rename = "type")]
    pub op_type: String,
    /// Optional prefix string.
    pub prefix: Option<String>,
    /// Optional suffix string.
    pub suffix: Option<String>,
    /// Optional multiplier.
    pub multiplier: Option<i64>,
    /// Optional numeric value.
    pub value: Option<i64>,
}

/// Parse a selector string like `0x10` (16), `10` (ten) or `32`. Spaces around it are ignored, and
/// so are zeros and one plus sign before the digits.
pub fn parse_selector(text: &str) -> DispatchResult<u8> {
    let trimmed = text.trim();
    let parsed = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u8::from_str_radix(hex, 16)
    } else {
        trimmed.parse::<u8>()
    };
    parsed.map_err(|_| {
        DispatchError::InvalidInput(format!(
            "bad selector `{}`: expected 0 to 255 or 0x00 to 0xFF",
            short_name(text)
        ))
    })
}

/// Build an operation table from TOML text.
///
/// A mistake in the TOML itself is [`DispatchError::InvalidInput`] with the message and the
/// place that the parser gives, long lines cut short. The rest is as for [`table_from_config`].
pub fn table_from_toml(text: &str) -> DispatchResult<OperationTable> {
    let config: OperationConfig = toml::from_str(text)
        .map_err(|e| DispatchError::InvalidInput(short_lines(&e.to_string())))?;
    table_from_config(config)
}

/// The parser repeats the line that a mistake is in. That line may be of any length and have any
/// character in it.
fn short_lines(message: &str) -> String {
    let lines = message.lines().map(|line| {
        let (shown, more) = shortened(line, 160);
        // A tab stays, so that the mark under the line does.
        let shown: Vec<_> = shown.split('\t').map(printable).collect();
        shown.join("\t") + more
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Build an operation table from a parsed config.
///
/// Refused are: a selector that is no byte, two names for one selector (`"0x10"` and `"16"`),
/// an unknown operation type, a parameter that is missing, and a number that the operation
/// could not use. Of several mistakes, the one with the lowest selector is reported.
///
/// Parameters that an operation does not take are ignored, and so are keys that no operation
/// knows. `acc_add` without `value` adds 1, `acc_mul` without `multiplier` multiplies by 2; a
/// misspelled key has the same effect.
pub fn table_from_config(config: OperationConfig) -> DispatchResult<OperationTable> {
    // The map has no order of its own: without this one, what is kept or reported would vary.
    let mut names: Vec<_> = config.operations.into_iter().collect();
    names.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut operations = Vec::with_capacity(names.len());
    for (name, op) in names {
        operations.push((parse_selector(&name)?, name, op));
    }
    operations.sort_by_key(|(selector, ..)| *selector);
    if let Some(pair) = operations.windows(2).find(|pair| pair[0].0 == pair[1].0) {
        return Err(DispatchError::InvalidInput(format!(
            "`{}` and `{}` are the same selector",
            short_name(&pair[0].1),
            short_name(&pair[1].1)
        )));
    }

    let mut table = OperationTable::new();
    for (selector, _, op) in operations {
        let name = op.op_type.clone();
        match op.op_type.as_str() {
            "nop" => table.register(selector, name, op_nop, OpArg::default()),
            "add_prefix" => {
                let prefix = op.prefix.ok_or_else(|| DispatchError::MissingParam {
                    op: name.clone(),
                    param: "prefix",
                })?;
                table.register(selector, name, op_add_prefix, OpArg::text(prefix));
            }
            "add_suffix" => {
                let suffix = op.suffix.ok_or_else(|| DispatchError::MissingParam {
                    op: name.clone(),
                    param: "suffix",
                })?;
                table.register(selector, name, op_add_suffix, OpArg::text(suffix));
            }
            "octal_multiply" => {
                let n = op.multiplier.ok_or_else(|| DispatchError::MissingParam {
                    op: name.clone(),
                    param: "multiplier",
                })?;
                check_digits_arg(&name, "multiplier", n)?;
                table.register(selector, name, op_octal_multiply, OpArg::n(n));
            }
            "octal_add" => {
                let n = op.value.ok_or_else(|| DispatchError::MissingParam {
                    op: name.clone(),
                    param: "value",
                })?;
                check_digits_arg(&name, "value", n)?;
                table.register(selector, name, op_octal_add, OpArg::n(n));
            }
            "octet_encode" => table.register(selector, name, op_octet_encode, OpArg::default()),
            "octet_add" => {
                let n = op.value.ok_or_else(|| DispatchError::MissingParam {
                    op: name.clone(),
                    param: "value",
                })?;
                check_digits_arg(&name, "value", n)?;
                table.register(selector, name, op_octet_add, OpArg::n(n));
            }
            "acc_add" => {
                table.register(selector, name, op_acc_add, OpArg::n(op.value.unwrap_or(1)))
            }
            "acc_mul" => table.register(
                selector,
                name,
                op_acc_mul,
                OpArg::n(op.multiplier.unwrap_or(2)),
            ),
            other => return Err(DispatchError::UnknownOperationType(other.to_string())),
        }
    }
    Ok(table)
}

/// The operations on digits take a number of 32 bits without a sign.
fn check_digits_arg(op: &str, param: &str, n: i64) -> DispatchResult<()> {
    digits_arg(n).map(drop).map_err(|_| {
        DispatchError::InvalidInput(format!(
            "`{param} = {n}` for operation `{op}` is not from 0 to 2^32 - 1"
        ))
    })
}
