# petr-dispatch

Run an operation by its number: a table with 256 places, filled in code or from TOML.

```toml
[dependencies]
petr-dispatch = "0.2"
```

## Smallest use

```rust
use petr_dispatch::{OpFrame, table_from_toml};

let table = table_from_toml(r#"
[operations]
"0x01" = { type = "add_prefix", prefix = "pre_" }
"0x30" = { type = "acc_add", value = 5 }
"#)?;
assert_eq!(table.execute(0x01, OpFrame::text("x"))?.text, "pre_x");
assert_eq!(table.execute(0x30, OpFrame::acc(2))?.acc, 7);
# Ok::<(), petr_dispatch::DispatchError>(())
```

An operation of your own is a function `fn(OpFrame, &OpArg) -> DispatchResult<OpFrame>`; put it in
with `OperationTable::register`. For a state of your own type there is
`TypedDenseOperationTable`.

## When something is wrong

```rust
use petr_dispatch::{OpFrame, default_table, table_from_toml};

let error = |text| table_from_toml(text).unwrap_err().to_string();
assert_eq!(
    error("[operations]\n\"0x01\" = { type = \"add_prefix\" }"),
    "missing parameter `prefix` for operation `add_prefix`",
);
assert_eq!(
    error("[operations]\n\"0x10\" = { type = \"nop\" }\n\"16\" = { type = \"nop\" }"),
    "invalid input: `0x10` and `16` are the same selector",
);

let table = default_table();
let missing = table.execute(0x99, OpFrame::text("x")).unwrap_err();
assert_eq!(missing.to_string(), "operation not found for selector 0x99");
let overflow = table.execute(0x30, OpFrame::acc(i64::MAX)).unwrap_err();
assert_eq!(
    overflow.to_string(),
    "invalid input: 9223372036854775807 + 1 does not fit in an i64",
);
```

## Operation types in a configuration

| `type` | Parameter | Does |
| --- | --- | --- |
| `nop` | | nothing |
| `add_prefix`, `add_suffix` | `prefix`, `suffix` | adds text |
| `octal_add`, `octet_add` | `value`, 0 to 2^32 - 1 | adds to octal or hexadecimal digits |
| `octal_multiply` | `multiplier`, 0 to 2^32 - 1 | multiplies octal digits |
| `octet_encode` | | hexadecimal digits in capitals, without leading zeros |
| `acc_add` | `value`, 1 if left out | adds to the accumulator |
| `acc_mul` | `multiplier`, 2 if left out | multiplies the accumulator |

A selector is written `"16"` or `"0x10"`. A result on digits stops at 2^32 - 1.

## Limits

- Keys that no operation knows are ignored, so a misspelled `value` of `acc_add` means 1.
- An `OperationTable` refuses a selector without an operation. A `DenseOperationTable` does
  nothing for one and gives the frame back.
- Only the function byte of a `SelectorWord` chooses the operation.
- A `ShuffledOperationTable` renumbers the operations. That is no protection.

## Features

`liaise`: diagnostic codes `PTDI0001` to `PTDI0005` for `DispatchError`.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
