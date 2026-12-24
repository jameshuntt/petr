//! The product against a dense matrix that is filled in and multiplied the long way.

use petr_core::ProphecyBits;
use petr_math::{SparseCell, SparseMatrix};

/// A stream of numbers from a seed: xorshift.
struct Random(u64);
impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end
    }
}

/// Whole numbers small enough that every sum is exact in any order.
#[test]
fn any_matrix_multiplies_like_a_dense_one() {
    for seed in 1..=if cfg!(miri) { 20 } else { 2000 } {
        let mut random = Random(seed * 0x9E37_79B9);
        let (rows, cols) = (random.below(6), random.below(6));
        let mut dense = vec![vec![0i64; cols]; rows];
        let mut cells = Vec::new();
        for _ in 0..random.below(20) {
            // Some are outside, some are repeated, some are to be skipped.
            let (row, col) = (random.below(7), random.below(7));
            let value = random.below(2001) as i64 - 1000;
            let prophecy = ProphecyBits::unpack(random.below(256) as u8);
            if row < rows && col < cols && !prophecy.skip_hint {
                dense[row][col] += value;
            }
            let value = value as f64;
            cells.push(SparseCell {
                row,
                col,
                value,
                prophecy,
            });
        }
        let vector: Vec<i64> = (0..cols).map(|_| random.below(201) as i64 - 100).collect();
        let expected: Vec<f64> = dense
            .iter()
            .map(|row| row.iter().zip(&vector).map(|(a, b)| a * b).sum::<i64>() as f64)
            .collect();
        let matrix = SparseMatrix { rows, cols, cells };
        let vector: Vec<f64> = vector.into_iter().map(|n| n as f64).collect();
        assert_eq!(matrix.mul_vec_prophecy(&vector), expected, "seed {seed}");
    }
}

/// The length of the vector is not compared with the columns. This is what comes of it.
#[test]
fn a_vector_of_another_length_counts_as_far_as_it_goes() {
    let matrix = SparseMatrix::demo();
    assert_eq!(matrix.mul_vec_prophecy(&[]), [0.0, 0.0, 0.0]);
    assert_eq!(matrix.mul_vec_prophecy(&[1.0, 1.0]), [2.0, 4.0, 0.0]);
    let longer = matrix.mul_vec_prophecy(&[1.0, 1.0, 1.0, 99.0]);
    assert_eq!(longer, [2.0, 4.0, 8.0]);
}

/// A cell that is active is multiplied whatever is in it: zero times infinity is not a number.
#[test]
fn only_a_skip_hint_leaves_a_cell_out() {
    let cell = |skip_hint| SparseCell {
        row: 0,
        col: 0,
        value: 0.0,
        prophecy: ProphecyBits {
            maybe_zero: true,
            skip_hint,
            ..ProphecyBits::unpack(0)
        },
    };
    let product = |skip| {
        let cells = vec![cell(skip)];
        let matrix = SparseMatrix {
            rows: 1,
            cols: 1,
            cells,
        };
        matrix.mul_vec_prophecy(&[f64::INFINITY])[0]
    };
    assert!(product(false).is_nan());
    assert_eq!(product(true), 0.0);
}
