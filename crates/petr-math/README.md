<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-math

Matrix/math demos using selector-style active/nop dispatch.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | forbidden: `#![forbid(unsafe_code)]` |
| Dependencies | `petr-core` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-math> |

## Use

```toml
[dependencies]
petr-math = "0.2.1"
```

## Example

`examples/skip.rs`:

```rust
//! A sparse matrix whose cells say beforehand whether they are worth multiplying.
//!
//! `cargo run --example skip`

use petr_core::ProphecyBits;
use petr_math::{SparseCell, SparseMatrix};

fn main() {
    let active = ProphecyBits::unpack(0);
    let skipped = ProphecyBits {
        skip_hint: true,
        ..active
    };
    let cell = |row, col, value, prophecy| SparseCell {
        row,
        col,
        value,
        prophecy,
    };
    let matrix = SparseMatrix {
        rows: 2,
        cols: 2,
        cells: vec![cell(0, 0, 2.0, active), cell(1, 1, 9.0, skipped)],
    };
    println!("{:?}", matrix.mul_vec_prophecy(&[10.0, 10.0]));

    // A vector that is too short is no error: compare the lengths yourself.
    let short = [10.0];
    println!("{} of {} values", short.len(), matrix.cols);
    println!("{:?}", matrix.mul_vec_prophecy(&short));
}
```

`cargo run --example skip` prints:

```text
[20.0, 0.0]
1 of 2 values
[20.0, 0.0]
```

## Public items

| Kind | Names |
| --- | --- |
| Structs | `SparseCell`, `SparseMatrix` |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| A matrix multiplies as a dense one does. | `tests/naive_reference.rs::any_matrix_multiplies_like_a_dense_one` |
| Only a skip hint leaves a cell out. | `tests/naive_reference.rs::only_a_skip_hint_leaves_a_cell_out` |

## Limitations

- It is a demonstration and no library for linear algebra.
- Nothing is refused: a cell outside of the matrix is left out, and a short vector counts as if it ended in zeros.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-math

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
