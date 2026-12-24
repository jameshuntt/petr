//! Routes against digits: a route is the last base-4 digits of the code, from the top.

use petr_spatial::{BranchlessQuadtree, Point2};

/// The code by its definition, one digit after the other from the top.
fn by_digits(x: u32, y: u32) -> u64 {
    format!("{x:032b}")
        .bytes()
        .zip(format!("{y:032b}").bytes())
        .fold(0, |code, (x, y)| {
            code * 4 + u64::from(x - b'0') + 2 * u64::from(y - b'0')
        })
}

const EDGES: [u32; 10] = [
    0,
    1,
    2,
    0x5555_5555,
    0x7FFF_FFFF,
    0x8000_0000,
    0x8000_0001,
    0xAAAA_AAAA,
    u32::MAX - 1,
    u32::MAX,
];

/// Every depth that can be written, 33 to 255 included. Miri: seven of them.
#[test]
fn a_route_is_the_last_digits_of_the_code_at_every_depth() {
    for depth in (0..=u8::MAX).filter(|d| !cfg!(miri) || matches!(d, 0 | 1 | 31..=33 | 129 | 255)) {
        for x in EDGES {
            for y in [0, x, u32::MAX] {
                let route = BranchlessQuadtree::new(depth).route(Point2 { x, y });
                assert_eq!(route.len(), depth as usize);
                let mut rest = by_digits(x, y);
                for step in route.iter().rev() {
                    assert_eq!(u64::from(step.quadrant), rest % 4, "depth {depth}");
                    rest /= 4;
                }
                for (level, step) in route.iter().enumerate() {
                    assert_eq!(usize::from(step.level), level);
                    assert_eq!(usize::from(step.selector.function_id()), level);
                    assert_eq!(step.selector.impl_id(), step.quadrant);
                }
            }
        }
    }
}
