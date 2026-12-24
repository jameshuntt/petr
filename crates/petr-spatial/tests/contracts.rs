//! The contracts this crate keeps, declared: each line `contract_tests!` is one test per law.
use petr_core::SelectorWord;
use petr_spatial::{BranchlessQuadtree, Morton2, Point2};
use test_spec_contract::contract_tests;
use test_spec_contract::total_function::TotalFunction;

/// The code of a point, against its two numbers written in binary and read as base four.
struct Morton;

impl TotalFunction for Morton {
    const ARGS: &'static [&'static str] = &["x", "y"];

    fn call(args: &[u64]) -> Result<String, String> {
        let point = Point2 {
            x: args[0] as u32,
            y: args[1] as u32,
        };
        let code = Morton2::encode(point);
        assert_eq!(code.decode(), point);
        Ok(code.0.to_string())
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let spread =
            |n: u64| u64::from_str_radix(&format!("{:b}", n as u32), 4).expect("32 digits of 0, 1");
        Some(Ok((spread(args[0]) + 2 * spread(args[1])).to_string()))
    }
}

contract_tests!(total_function: morton = Morton);

/// One step for each level of any depth; each step halves the square.
struct Route;

impl TotalFunction for Route {
    const ARGS: &'static [&'static str] = &["depth", "x", "y"];

    fn call(args: &[u64]) -> Result<String, String> {
        let point = Point2 {
            x: args[1] as u32,
            y: args[2] as u32,
        };
        let steps = BranchlessQuadtree::new(args[0] as u8).route(point);
        for (level, step) in steps.iter().enumerate() {
            assert_eq!(usize::from(step.level), level);
            let selector = SelectorWord::new(0x0A, step.quadrant, step.level);
            assert_eq!(step.selector, selector);
        }
        Ok(steps
            .iter()
            .map(|step| step.quadrant.to_string())
            .collect::<Vec<_>>()
            .concat())
    }
    fn model(args: &[u64]) -> Option<Result<String, ()>> {
        let (depth, x, y) = (args[0] % 256, u128::from(args[1]), u128::from(args[2]));
        let (x, y) = (x % (1 << 32), y % (1 << 32));
        // a coordinate has 32 bits: a level above them is quadrant 0
        let bit = |n: u128, at: u64| if at < 32 { n >> at & 1 } else { 0 };
        let quadrants = (0..depth).rev().map(|at| bit(x, at) + 2 * bit(y, at));
        Some(Ok(quadrants
            .map(|q| q.to_string())
            .collect::<Vec<_>>()
            .concat()))
    }
}

contract_tests!(total_function: route = Route);
