use crate::{DispatchError, DispatchResult, OpArg, OpFrame, OperationTable};

/// No-op operation.
pub fn op_nop(frame: OpFrame, _arg: &OpArg) -> DispatchResult<OpFrame> {
    Ok(frame)
}

/// Prefix text.
pub fn op_add_prefix(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    frame.text = format!("{}{}", arg.text, frame.text);
    Ok(frame)
}

/// Suffix text.
pub fn op_add_suffix(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    frame.text = format!("{}{}", frame.text, arg.text);
    Ok(frame)
}

/// At most `chars` characters of a text for a message, and whether there are more.
pub(crate) fn shortened(text: &str, chars: usize) -> (&str, &'static str) {
    match text.char_indices().nth(chars) {
        Some((end, _)) => (&text[..end], "..."),
        None => (text, ""),
    }
}

/// A text of the caller as a message shows it: characters that end the line or turn the direction
/// of the text are written as Rust writes them, `\n` and `\u{202e}`. Quotes stay as they are.
pub(crate) fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' | '\'' | '\\' => out.push(c),
            _ => out.extend(c.escape_debug()),
        }
    }
    out
}

/// At most 40 characters of a text for a message, [`printable`].
pub(crate) fn short_name(text: &str) -> String {
    let (shown, more) = shortened(text, 40);
    printable(shown) + more
}

/// The text of a refused number. A long text is cut short.
fn not_digits(text: &str, digits: &str) -> DispatchError {
    let (shown, more) = shortened(text, 40);
    DispatchError::InvalidInput(format!(
        "{shown:?}{more} is not {digits} number from 0 to 2^32 - 1"
    ))
}

/// The number that `text` writes in `radix`, digits only.
fn digits(text: &str, radix: u32) -> DispatchResult<u32> {
    // `from_str_radix` alone would take a plus sign.
    if text.chars().all(|c| c.is_digit(radix)) {
        if let Ok(value) = u32::from_str_radix(text, radix) {
            return Ok(value);
        }
    }
    Err(not_digits(
        text,
        if radix == 8 {
            "an octal"
        } else {
            "a hexadecimal"
        },
    ))
}

/// The argument of an operation on digits.
pub(crate) fn digits_arg(n: i64) -> DispatchResult<u32> {
    u32::try_from(n).map_err(|_| {
        DispatchError::InvalidInput(format!("the argument {n} is not from 0 to 2^32 - 1"))
    })
}

pub(crate) fn checked_add(acc: i64, n: i64) -> DispatchResult<i64> {
    acc.checked_add(n)
        .ok_or_else(|| DispatchError::InvalidInput(format!("{acc} + {n} does not fit in an i64")))
}

pub(crate) fn checked_mul(acc: i64, n: i64) -> DispatchResult<i64> {
    acc.checked_mul(n)
        .ok_or_else(|| DispatchError::InvalidInput(format!("{acc} * {n} does not fit in an i64")))
}

pub(crate) fn octet_text(text: &str) -> DispatchResult<String> {
    Ok(format!("{:X}", digits(text, 16)?))
}

/// Add to accumulator. A sum that does not fit is [`DispatchError::InvalidInput`].
pub fn op_acc_add(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    frame.acc = checked_add(frame.acc, arg.n)?;
    Ok(frame)
}

/// Multiply accumulator. A product that does not fit is [`DispatchError::InvalidInput`].
pub fn op_acc_mul(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    frame.acc = checked_mul(frame.acc, arg.n)?;
    Ok(frame)
}

/// Validate and multiply an octal string. The text and the argument are numbers of 32 bits
/// without a sign; a larger product stops at `u32::MAX`.
pub fn op_octal_multiply(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    let value = digits(&frame.text, 8)?.saturating_mul(digits_arg(arg.n)?);
    frame.text = format!("{value:o}");
    Ok(frame)
}

/// Validate and add to an octal string. The text and the argument are numbers of 32 bits
/// without a sign; a larger sum stops at `u32::MAX`.
pub fn op_octal_add(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    let value = digits(&frame.text, 8)?.saturating_add(digits_arg(arg.n)?);
    frame.text = format!("{value:o}");
    Ok(frame)
}

/// Validate and normalize a hex/octet string of at most 32 bits.
pub fn op_octet_encode(mut frame: OpFrame, _arg: &OpArg) -> DispatchResult<OpFrame> {
    frame.text = octet_text(&frame.text)?;
    Ok(frame)
}

/// Validate and add to a hex/octet string. The text and the argument are numbers of 32 bits
/// without a sign; a larger sum stops at `u32::MAX`.
pub fn op_octet_add(mut frame: OpFrame, arg: &OpArg) -> DispatchResult<OpFrame> {
    let value = digits(&frame.text, 16)?.saturating_add(digits_arg(arg.n)?);
    frame.text = format!("{value:X}");
    Ok(frame)
}

/// Install a useful default selector table.
pub fn default_table() -> OperationTable {
    let mut table = OperationTable::new();
    table.register(0x00, "nop", op_nop, OpArg::default());
    table.register(0x01, "add_prefix", op_add_prefix, OpArg::text("Prefix_"));
    table.register(0x02, "add_suffix", op_add_suffix, OpArg::text("_Suffix"));
    table.register(0x10, "octal_multiply", op_octal_multiply, OpArg::n(2));
    table.register(0x11, "octal_add", op_octal_add, OpArg::n(1));
    table.register(0x20, "octet_encode", op_octet_encode, OpArg::default());
    table.register(0x21, "octet_add", op_octet_add, OpArg::n(1));
    table.register(0x30, "acc_add", op_acc_add, OpArg::n(1));
    table.register(0x31, "acc_mul", op_acc_mul, OpArg::n(2));
    table
}
