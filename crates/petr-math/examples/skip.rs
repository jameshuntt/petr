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
