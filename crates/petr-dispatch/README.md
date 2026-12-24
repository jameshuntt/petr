<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-dispatch

Selector-driven operation dispatch, TOML configuration, shuffled bytecode maps,
and continuation-style programs.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | forbidden: `#![forbid(unsafe_code)]` |
| Dependencies | `petr-core`, `serde`, `thiserror`, `toml` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-dispatch> |

## Use

```toml
[dependencies]
petr-dispatch = "0.2.1"
```

## Example

`examples/table.rs`:

```rust
//! Operations by number, read from TOML, and three requests that are refused.
//!
//! `cargo run --example table`

use petr_dispatch::{DispatchError, OpFrame, table_from_toml};

fn main() -> Result<(), DispatchError> {
    let table = table_from_toml(
        r#"
[operations]
"0x01" = { type = "add_prefix", prefix = "pre_" }
"0x30" = { type = "acc_add", value = 5 }
"#,
    )?;
    println!("{}", table.execute(0x01, OpFrame::text("x"))?.text);
    println!("{}", table.execute(0x30, OpFrame::acc(2))?.acc);

    if let Err(refused) = table.execute(0x99, OpFrame::text("x")) {
        println!("refused: {refused}");
    }
    if let Err(refused) = table.execute(0x30, OpFrame::acc(i64::MAX)) {
        println!("refused: {refused}");
    }
    if let Err(refused) = table_from_toml("[operations]\n\"0x01\" = { type = \"add_prefix\" }") {
        println!("refused: {refused}");
    }
    Ok(())
}
```

`cargo run --example table` prints:

```text
pre_x
7
refused: operation not found for selector 0x99
refused: invalid input: 9223372036854775807 + 5 does not fit in an i64
refused: missing parameter `prefix` for operation `add_prefix`
```

## Features

| Feature | Turns on |
| --- | --- |
| `liaise` | the dependency `liaise` |

## Public items

| Kind | Names |
| --- | --- |
| Modules | `builtins`, `chain`, `config`, `dense`, `error`, `shuffle`, `table`, `typed` |
| Structs | `ChainProgram`, `ChainStep`, `DenseOpArg`, `DenseOpEntry`, `DenseOperationTable`, `OpArg`, `OpEntry`, `OpFrame`, `OperationConfig`, `OperationDefinition`, `OperationTable`, `SelectorPermutation`, `ShuffledOperationTable`, `TypedDenseOperationTable` |
| Enums | `DispatchError` |
| Type aliases | `DenseOpFn`, `DispatchResult`, `OpFn`, `TypedDenseOpFn` |
| Functions | `default_dense_table`, `default_table`, `dense_acc_add`, `dense_acc_mul`, `dense_add_prefix`, `dense_add_suffix`, `dense_nop`, `dense_octet_encode`, `op_acc_add`, `op_acc_mul`, `op_add_prefix`, `op_add_suffix`, `op_nop`, `op_octal_add`, `op_octal_multiply`, `op_octet_add`, `op_octet_encode`, `parse_selector`, `table_from_config`, `table_from_toml` |

## Errors

| Type | Variants |
| --- | --- |
| `DispatchError` | `OperationNotFound`, `InvalidInput`, `UnknownOperationType`, `MissingParam`, `InvalidContinuation` |

## Diagnostic codes

| Code | Message or slug |
| --- | --- |
| `PTDI0001` | operation-not-found |
| `PTDI0002` | invalid-input |
| `PTDI0003` | unknown-operation-type |
| `PTDI0004` | missing-param |
| `PTDI0005` | invalid-continuation |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| Arithmetic of the accumulator is exact or refused. | `tests/limits_and_configs.rs::accumulator_arithmetic_is_exact_or_refused` |
| Two names for one selector in a configuration are refused. | `tests/limits_and_configs.rs::two_names_for_one_selector_are_refused` |
| A program that runs in a circle is stopped. | `tests/dispatch_invariants.rs::chain_program_guard_catches_cycles` |

## Limitations

- A table has 256 places.
- The shuffled table changes numbers; it hides nothing from who can run it.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-dispatch

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
