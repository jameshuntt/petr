//! An operation that runs only if its chunks are there, and gives them back however it ends: a
//! result, an error or a panic. Dropping a handle releases nothing, so the operation holds a
//! guard that does.
//!
//! `cargo run -p petr-resource --example bounded_operation`

use std::sync::Mutex;

use petr_resource::{
    ChunkClass, ResourceHandle, ResourceKind, ResourceManager, ResourcePool, ResourceResult,
};

/// RAM for one operation.
struct Grant<'a> {
    from: &'a Mutex<ResourceManager>,
    handle: ResourceHandle,
}

impl<'a> Grant<'a> {
    fn new(from: &'a Mutex<ResourceManager>, chunks: u32) -> ResourceResult<Self> {
        let handle = from
            .lock()
            .unwrap()
            .acquire(ResourceKind::Ram, ChunkClass::K64, chunks)?;
        Ok(Self { from, handle })
    }

    fn bytes(&self) -> usize {
        self.handle.chunks() as usize * ChunkClass::K64.bytes()
    }
}

impl Drop for Grant<'_> {
    fn drop(&mut self) {
        // The handle is in no other hands, so the release cannot be refused.
        let released = self
            .from
            .lock()
            .map(|mut manager| manager.release(self.handle));
        debug_assert!(matches!(released, Ok(Ok(_))));
    }
}

/// Copies `input` if it fits into `chunks` chunks.
fn copy(
    memory: &Mutex<ResourceManager>,
    chunks: u32,
    input: &[u8],
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let grant = Grant::new(memory, chunks)?;
    if input.len() > grant.bytes() {
        return Err(format!("{} bytes do not fit into {}", input.len(), grant.bytes()).into());
    }
    Ok(input.to_vec())
}

fn main() {
    let memory = Mutex::new(ResourceManager::new_randomized(1, ResourcePool::new(3, 0)));
    let left = || memory.lock().unwrap().pool().ram_chunks;

    assert_eq!(copy(&memory, 2, b"some data").unwrap(), b"some data");
    println!("done, {} chunks left", left());

    let refused = copy(&memory, 4, b"some data").unwrap_err();
    println!("not begun: {refused}; {} chunks left", left());

    let failed = copy(&memory, 1, &[0; 70_000]).unwrap_err();
    println!("begun and failed: {failed}; {} chunks left", left());

    let panicked = std::thread::scope(|scope| {
        let thread = scope.spawn(|| {
            let _grant = Grant::new(&memory, 3).unwrap();
            // Without a message on the terminal.
            std::panic::resume_unwind(Box::new("the operation panics"));
        });
        thread.join().is_err()
    });
    println!("panicked: {panicked}; {} chunks left", left());
    assert_eq!((panicked, left()), (true, 3));
}
