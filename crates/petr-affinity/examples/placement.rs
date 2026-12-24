//! A CPU chosen by a fixed rule, and one that is required and taken.
//!
//! `cargo run --example placement`

use petr_affinity::{AffinityError, CpuId, CpuSet, Placement};

fn main() -> Result<(), AffinityError> {
    let allowed = CpuSet::from_count(4)?;
    let occupied = [CpuId(0), CpuId(2)];
    for placement in [
        Placement::Any,
        Placement::Prefer(CpuId(3)),
        Placement::Prefer(CpuId(2)), // taken: the lowest free one
        Placement::Require(CpuId(2)),
    ] {
        match placement.resolve(&allowed, &occupied) {
            Ok(cpu) => println!("{placement:?}: {cpu:?}"),
            Err(refused) => println!("{placement:?}: refused, {refused}"),
        }
    }
    Ok(())
}
