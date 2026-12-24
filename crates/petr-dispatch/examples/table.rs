//! Operations by number, read from TOML, and three requests that are refused.
//!
//! `cargo run --example table`

use petr_dispatch::{DispatchError, OpFrame, table_from_toml};

fn main() -> Result<(), DispatchError> {
    let table = table_from_toml(
        r#"
[operations]
"0x01" = { type = "add_prefix", prefix = "pre_" }
"0x30" = { type = "acc_add", value = 5 }
"#,
    )?;
    println!("{}", table.execute(0x01, OpFrame::text("x"))?.text);
    println!("{}", table.execute(0x30, OpFrame::acc(2))?.acc);

    if let Err(refused) = table.execute(0x99, OpFrame::text("x")) {
        println!("refused: {refused}");
    }
    if let Err(refused) = table.execute(0x30, OpFrame::acc(i64::MAX)) {
        println!("refused: {refused}");
    }
    if let Err(refused) = table_from_toml("[operations]\n\"0x01\" = { type = \"add_prefix\" }") {
        println!("refused: {refused}");
    }
    Ok(())
}
