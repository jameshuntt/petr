//! A tag in the free low bits of a pointer, and a tag that does not fit.

use petr_core::{TagError, TaggedNonNull};

#[repr(align(8))] // three low bits are free
struct Node(u32);

fn main() -> Result<(), TagError> {
    let mut node = Node(7);
    let tagged = TaggedNonNull::<Node, 3>::from_mut(&mut node, 0b101)?;
    println!("tag {:#05b}", tagged.tag());
    println!(
        "the word is the address and {}",
        tagged.word() - tagged.clean_addr()
    );
    // SAFETY: `node` is alive and not borrowed otherwise.
    println!("the node holds {}", unsafe { tagged.as_ref() }.0);

    let refused = TaggedNonNull::<Node, 3>::from_mut(&mut node, 8).unwrap_err();
    println!("refused: {refused}");
    Ok(())
}
