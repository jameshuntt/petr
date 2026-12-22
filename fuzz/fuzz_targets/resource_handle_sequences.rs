#![no_main]
//! Any sequence of allocations with any selector, releases, stale releases and claimed
//! generations. The counters have to be what the live grants say, at every step.

use libfuzzer_sys::fuzz_target;
use petr_core::{Key, PortHint};
use petr_resource::{
    ChunkClass, ResourceHandle, ResourceKind, ResourceManager, ResourceOp, ResourcePool,
    ResourceSelector,
};

const KINDS: [ResourceKind; 4] = [
    ResourceKind::Ram,
    ResourceKind::Storage,
    ResourceKind::FilePatch,
    ResourceKind::Network,
];

const OPS: [ResourceOp; 5] = [
    ResourceOp::Allocate,
    ResourceOp::Release,
    ResourceOp::Grow,
    ResourceOp::Shrink,
    ResourceOp::Commit,
];

struct Grant {
    handle: ResourceHandle<4>,
    kind: usize,
    chunks: i64,
    live: bool,
}

fuzz_target!(|data: &[u8]| {
    let Some((start, steps)) = data.split_first_chunk::<4>() else { return };
    let start = start.map(|count| i64::from(count % 8));
    let mut manager = ResourceManager::<4>::with_key(
        202,
        ResourcePool {
            ram_chunks: start[0] as u32,
            storage_chunks: start[1] as u32,
            file_patch_chunks: start[2] as u32,
            network_chunks: start[3] as u32,
        },
        Key::<4>::from_seed(0xF033),
    );
    let mut grants: Vec<Grant> = Vec::new();

    for step in steps.chunks_exact(3).take(256) {
        let pick = |byte: u8| usize::from(byte).checked_rem(grants.len());
        match step[0] % 4 {
            0 | 1 => {
                let kind = usize::from(step[1] % 4);
                let op = OPS[usize::from(step[1] / 4 % 5)];
                // Now and then more than any pool here has.
                let chunks = if step[2] == 0xFF { u32::MAX } else { u32::from(step[2] % 10) };
                let selector = ResourceSelector {
                    kind: KINDS[kind],
                    class: ChunkClass::K4,
                    op,
                    hint: PortHint::Load,
                };
                if let Ok(handle) = manager.allocate(selector, chunks) {
                    let takes = matches!(op, ResourceOp::Allocate | ResourceOp::Grow);
                    assert!(if kind < 2 { takes } else { op == ResourceOp::Commit });
                    grants.push(Grant { handle, kind, chunks: i64::from(chunks), live: true });
                }
            }
            2 => {
                if let Some(n) = pick(step[1]) {
                    let was_live = std::mem::replace(&mut grants[n].live, false);
                    assert_eq!(manager.release(grants[n].handle).is_ok(), was_live);
                }
            }
            _ => {
                if let (Some(n), Some(m)) = (pick(step[1]), pick(step[2])) {
                    if n != m {
                        let claimed = grants[m].handle.generation();
                        assert!(manager.release(grants[n].handle.with_generation(claimed)).is_err());
                    }
                }
            }
        }

        let mut expected = start;
        for grant in grants.iter().filter(|grant| grant.live) {
            expected[grant.kind] += if grant.kind < 2 { -grant.chunks } else { grant.chunks };
        }
        let pool = manager.pool();
        let actual = [
            pool.ram_chunks,
            pool.storage_chunks,
            pool.file_patch_chunks,
            pool.network_chunks,
        ];
        assert_eq!(actual.map(i64::from), expected);
    }

    for grant in &grants {
        assert_eq!(manager.validate(grant.handle).is_ok(), grant.live);
    }
});
