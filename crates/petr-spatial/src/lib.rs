//! Spatial routing examples: arithmetic quadrant routing and Morton codes.
#![forbid(unsafe_code)]

use petr_core::SelectorWord;

/// 2D point in normalized integer space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Point2 {
    /// X coordinate.
    pub x: u32,
    /// Y coordinate.
    pub y: u32,
}

/// Morton/Z-order helper: the bits of `x` at the even places and those of `y` at the odd ones.
///
/// All 64 bits are used, so every point has its own code and every code is a point. Codes are
/// ordered along the Z curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Morton2(pub u64);

impl Morton2 {
    /// Encode a point into a simple Morton code.
    pub fn encode(p: Point2) -> Self {
        let mut out = 0u64;
        for i in 0..32 {
            out |= (((p.x as u64 >> i) & 1) << (2 * i)) | (((p.y as u64 >> i) & 1) << (2 * i + 1));
        }
        Self(out)
    }

    /// The point that [`encode`](Self::encode) makes this code of.
    pub fn decode(self) -> Point2 {
        let mut point = Point2 { x: 0, y: 0 };
        for i in 0..32 {
            point.x |= ((self.0 >> (2 * i)) as u32 & 1) << i;
            point.y |= ((self.0 >> (2 * i + 1)) as u32 & 1) << i;
        }
        point
    }
}

/// A quadtree route step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuadStep {
    /// Level/depth.
    pub level: u8,
    /// Quadrant 0..=3.
    pub quadrant: u8,
    /// Selector word representing spatial behavior.
    pub selector: SelectorWord,
}

/// Branchless-style quadtree router.
///
/// A tree of depth `d` covers the coordinates below `2^d`. Of larger ones only the low `d` bits
/// are used, so a point outside is routed like the one inside that it wraps around to.
#[derive(Debug, Clone, Copy)]
pub struct BranchlessQuadtree {
    depth: u8,
}

impl BranchlessQuadtree {
    /// Create a router with fixed depth. Coordinates have 32 bits, so with a depth over 32 the
    /// levels above those are quadrant 0 for every point.
    pub const fn new(depth: u8) -> Self {
        Self { depth }
    }

    /// Route a point by arithmetic quadrant extraction.
    pub fn route(self, point: Point2) -> Vec<QuadStep> {
        let morton = Morton2::encode(point).0;
        let mut steps = Vec::with_capacity(self.depth as usize);
        for level in 0..self.depth {
            let shift = u32::from(self.depth - level - 1) * 2;
            // Past the 64 bits of the code there is nothing: the highest levels are 0.
            let quadrant = (morton.checked_shr(shift).unwrap_or(0) & 0b11) as u8;
            let selector = SelectorWord::new(0x0A, quadrant & 0x0F, level);
            steps.push(QuadStep {
                level,
                quadrant,
                selector,
            });
        }
        steps
    }
}

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
