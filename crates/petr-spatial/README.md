# petr-spatial

Morton codes for points with two 32-bit coordinates, and the way to a point through a quadtree.

```toml
[dependencies]
petr-spatial = "0.2"
```

## Smallest use

```rust
use petr_spatial::{BranchlessQuadtree, Morton2, Point2};

let point = Point2 { x: 0b101, y: 0b010 };
let code = Morton2::encode(point);
assert_eq!(code.0, 0b01_10_01);
assert_eq!(code.decode(), point);

// The same digits, one level of the tree after the other.
let route = BranchlessQuadtree::new(3).route(point);
let quadrants: Vec<u8> = route.iter().map(|step| step.quadrant).collect();
assert_eq!(quadrants, [1, 2, 1]);
```

Sorting by `Morton2` puts points that are near each other mostly near each other in the list.

## When something is wrong

Nothing can fail: every point has a code and every code is a point. What to look out for is the
depth. A tree of depth `d` covers the coordinates below `2^d`, and larger ones wrap around:

```rust
use petr_spatial::{BranchlessQuadtree, Point2};

let tree = BranchlessQuadtree::new(3);
assert_eq!(tree.route(Point2 { x: 9, y: 0 }), tree.route(Point2 { x: 1, y: 0 }));
```

## Rust version

1.85.

## License

MIT or Apache-2.0, at your option.
