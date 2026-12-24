# petr-math

A demonstration, not a library for linear algebra: a sparse matrix whose cells say beforehand
whether they are worth multiplying.

```toml
[dependencies]
petr-math = "0.2"
petr-core = "0.2"
```

## Smallest use

```rust
use petr_core::ProphecyBits;
use petr_math::{SparseCell, SparseMatrix};

let active = ProphecyBits::unpack(0);
let skipped = ProphecyBits { skip_hint: true, ..active };
let matrix = SparseMatrix {
    rows: 2,
    cols: 2,
    cells: vec![
        SparseCell { row: 0, col: 0, value: 2.0, prophecy: active },
        SparseCell { row: 1, col: 1, value: 9.0, prophecy: skipped },
    ],
};
assert_eq!(matrix.mul_vec_prophecy(&[10.0, 10.0]), [20.0, 0.0]);
```

## When something is wrong

Nothing is reported. A cell outside of the matrix is left out, and a vector that is too short
counts as if it ended in zeros. Compare the lengths yourself:

```rust
let matrix = petr_math::SparseMatrix::demo();
let short = [10.0];
assert_ne!(short.len(), matrix.cols);
assert_eq!(matrix.mul_vec_prophecy(&short), [20.0, 0.0, 0.0]);
```

A `skip_hint` is believed: a cell that has it is not multiplied, whatever its value.

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
