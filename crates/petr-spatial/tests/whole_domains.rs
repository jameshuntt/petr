//! Codes and routes against digits: a code is the number whose base-4 digits are the pairs of
//! coordinate bits, and a route is those digits from the top.

use petr_spatial::{BranchlessQuadtree, Morton2, Point2};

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

#[test]
fn the_first_points_fill_the_first_codes_and_come_back() {
    let side = if cfg!(miri) { 8 } else { 256u32 };
    let mut seen = vec![false; (side * side) as usize];
    for x in 0..side {
        for y in 0..side {
            let code = Morton2::encode(Point2 { x, y });
            assert_eq!(code.0, by_digits(x, y));
            assert_eq!(code.decode(), Point2 { x, y });
            assert!(!std::mem::replace(&mut seen[code.0 as usize], true));
        }
    }
    assert!(seen.into_iter().all(|seen| seen));
}

#[test]
fn the_largest_coordinates_come_back() {
    for x in EDGES {
        for y in EDGES {
            let code = Morton2::encode(Point2 { x, y });
            assert_eq!(code.0, by_digits(x, y));
            assert_eq!(code.decode(), Point2 { x, y });
        }
    }
    let largest = Point2 {
        x: u32::MAX,
        y: u32::MAX,
    };
    assert_eq!(Morton2::encode(largest), Morton2(u64::MAX));
    for code in [1 << 63, 1 << 62, 0x0123_4567_89AB_CDEF] {
        assert_eq!(Morton2::encode(Morton2(code).decode()), Morton2(code));
    }
}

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
