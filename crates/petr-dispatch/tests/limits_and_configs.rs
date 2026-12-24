//! Numbers at the limits of the operations, and configurations with mistakes in them.

use petr_dispatch::{
    DenseOpArg, DispatchError, OpArg, OpFrame, dense_acc_add, dense_acc_mul, op_acc_add, op_acc_mul,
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
