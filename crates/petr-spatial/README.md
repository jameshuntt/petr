<!-- readme 1: written by `crate-package-standard readme generate --write`; change what it is made from, not this file -->
# petr-spatial

Spatial routing examples: arithmetic quadrant routing and Morton codes.

| | |
| --- | --- |
| Kind | library |
| Version | 0.2.1 |
| Minimum Rust | 1.85 |
| `no_std` | no |
| Unsafe code | forbidden: `#![forbid(unsafe_code)]` |
| Dependencies | `petr-core` |
| Categories | data-structures, memory-management |
| Documentation | <https://docs.rs/petr-spatial> |

## Use

```toml
[dependencies]
petr-spatial = "0.2.1"
```

## Example

`examples/morton.rs`:

```rust
//! A point as a Morton code and as a way through a quadtree, and a point outside of the tree.
//!
//! `cargo run --example morton`

use petr_spatial::{BranchlessQuadtree, Morton2, Point2};

fn main() {
    let point = Point2 { x: 0b101, y: 0b010 };
    let code = Morton2::encode(point);
    println!("code {:06b}, back: {}", code.0, code.decode() == point);

    let tree = BranchlessQuadtree::new(3);
    let quadrants =
        |point| -> Vec<u8> { tree.route(point).iter().map(|step| step.quadrant).collect() };
    println!("way: {:?}", quadrants(point));

    // Depth 3 covers the coordinates below 8: 9 goes the way of 1.
    let same = quadrants(Point2 { x: 9, y: 0 }) == quadrants(Point2 { x: 1, y: 0 });
    println!("9 goes the way of 1: {same}");
}
```

`cargo run --example morton` prints:

```text
code 011001, back: true
way: [1, 2, 1]
9 goes the way of 1: true
```

## Public items

| Kind | Names |
| --- | --- |
| Structs | `BranchlessQuadtree`, `Morton2`, `Point2`, `QuadStep` |

## Guarantees

| Guarantee | Held by |
| --- | --- |
| The largest coordinates come back from their code. | `tests/whole_domains.rs::the_largest_coordinates_come_back` |
| A route is the last digits of the code, at every depth. | `tests/whole_domains.rs::a_route_is_the_last_digits_of_the_code_at_every_depth` |

## Limitations

- Nothing is refused: a tree of depth `d` covers the coordinates below `2^d`, and larger ones wrap around.

## Documents

- [CHANGELOG.md](CHANGELOG.md)
- [GUIDE.md](GUIDE.md): Guide to petr-spatial

## License

MIT OR Apache-2.0: [LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT)
