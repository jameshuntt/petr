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
