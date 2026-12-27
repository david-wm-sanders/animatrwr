//! Plan independent 16 × 16 tiles against the existing fragment pool.
use crate::{MsaaOit, geometry::SIDE};
use std::{collections::BTreeMap, ops::Range};

// Keep in sync with TileBatch in mesh.wgsl.
pub(crate) const MAX_TILES: u32 = 128;
const HEADS: u32 = 16 * 16 * 4;
pub(super) const HEADS_OFFSET: u64 = heads_offset(MAX_TILES);

pub(super) const fn heads_offset(capacity: u32) -> u64 {
    8 + capacity as u64 * 8
}

pub(super) fn head_bytes(count: u32) -> u64 {
    u64::from(count * HEADS) * 4
}

pub(super) struct Tile {
    pub origin: [u32; 2],
    pub ids: Vec<u32>,
}

/// One capture scissor. The resolve still visits each tile independently.
pub(super) struct Run<'a> {
    pub first_slot: u32,
    pub scissor: [u32; 4],
    pub ids: &'a [u32],
}

/// Only inspect one batch at a time. A gap, row change or different draw
/// order invalidates the fragment shader's horizontal slot calculation.
pub(super) fn capture_runs(
    tiles: &[Tile],
    size: [u32; 2],
    merge: bool,
) -> impl Iterator<Item = Run<'_>> {
    let mut slot = 0;
    tiles
        .chunk_by(move |a, b| {
            merge
                && !a.ids.is_empty()
                && b.origin == [a.origin[0] + SIDE, a.origin[1]]
                && a.ids == b.ids
        })
        .map(move |group| {
            // Each chunk is nonempty and bounded by MAX_TILES.
            let first = &group[0];
            let [x, y] = first.origin;
            let width = group[group.len() - 1].origin[0] - x + SIDE;
            let first_slot = slot;
            slot += width / SIDE;
            Run {
                first_slot,
                scissor: [x, y, width.min(size[0] - x), SIDE.min(size[1] - y)],
                ids: &first.ids,
            }
        })
}

/// A direct draw uses its first instance as the original triangle key.
/// Never fill a hole or reorder coincident fragments to get a longer draw.
/// Geometry validation bounds all IDs by the size of the triangle buffer.
pub(super) fn triangle_ranges(
    ids: &[u32],
    instance: bool,
) -> impl Iterator<Item = Range<u32>> + '_ {
    ids.chunk_by(move |&a, &b| instance && a + 1 == b)
        .map(|chunk| chunk[0]..chunk[chunk.len() - 1] + 1)
}

/// At least one primary block per tile, even for cloud-only tiles.
pub(super) fn tile_limit(budget: u32, enabled: bool) -> u32 {
    if enabled {
        (budget / MsaaOit::MIN_FRAGMENT_POOL_BYTES).min(MAX_TILES)
    } else {
        1
    }
}

#[derive(Default)]
pub(super) struct BatchPlan {
    pub tiles: Vec<Tile>,
    pub sizes: Vec<u32>,
}

impl BatchPlan {
    /// Profile-only estimate of grouping on the just-encoded bins. Consume
    /// scissor and draw ranges without issuing commands. Timing each draw
    /// separately would overwhelm the small runs with clock reads.
    pub fn replay_groups(&self, size: [u32; 2], merge: bool, instance: bool) {
        let mut remaining = self.tiles.as_slice();
        for &count in &self.sizes {
            let (tiles, tail) = remaining.split_at(count as usize);
            remaining = tail;
            if tiles.iter().all(|tile| tile.ids.is_empty()) {
                continue;
            }
            for run in capture_runs(tiles, size, merge) {
                if merge && run.ids.is_empty() {
                    continue;
                }
                std::hint::black_box((run.first_slot, run.scissor));
                for range in triangle_ranges(run.ids, instance) {
                    std::hint::black_box(range);
                }
            }
        }
    }

    pub fn list_bytes(&self) -> u64 {
        HEADS_OFFSET + head_bytes(self.sizes.iter().copied().max().unwrap_or(1))
    }

    pub fn build(
        bins: BTreeMap<(u32, u32), Vec<u32>>,
        budget: u32,
        enabled: bool,
    ) -> (Self, Vec<u32>) {
        let limit = tile_limit(budget, enabled);
        let capacity = (budget / MsaaOit::MIN_FRAGMENT_POOL_BYTES) as usize;
        let mut tiles = Vec::with_capacity(bins.len());
        let mut sizes = Vec::new();
        let mut words = Vec::with_capacity(3 * bins.len());
        let mut count = 0;
        let mut cursor = 0;
        let mut free = 0;
        for ((y, x), ids) in bins {
            // A triangle contributes at most once per sample. Even a cloud-only
            // tile needs disjoint heads. A dense bin may exceed this conservative
            // bound on paper: give it the original pool alone and let actual
            // coverage determine overflow, just as in the one-tile path.
            let cost = ids.len().max(1);
            if count == limit || cost > free {
                if count != 0 {
                    sizes.push(count);
                }
                count = 0;
                free = capacity;
                cursor = words.len();
                words.push(0);
            }
            free = free.saturating_sub(cost);
            count += 1;
            // Primary nodes occupy the prefix, followed by shared spill space.
            words[cursor] = count * HEADS;
            words.extend([x, y]);
            tiles.push(Tile {
                origin: [x, y],
                ids,
            });
        }
        if count != 0 {
            sizes.push(count);
        }
        (Self { tiles, sizes }, words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(counts: &[u32], layers: u32, enabled: bool) -> (BatchPlan, Vec<u32>) {
        let bins = (0..)
            .zip(counts)
            .map(|(i, &n)| ((16, i * 16), (0..n).collect()))
            .collect();
        BatchPlan::build(bins, layers * MsaaOit::MIN_FRAGMENT_POOL_BYTES, enabled)
    }

    fn tile(x: u32, y: u32, ids: &[u32]) -> Tile {
        Tile {
            origin: [x, y],
            ids: ids.to_vec(),
        }
    }

    #[test]
    fn runs_clip_at_both_edges_and_keep_batch_local_slots() {
        let (plan, _) = schedule(&[2; 5], 8, true);
        let size = [71, 21];
        let (first, tail) = plan.tiles.split_at(4);
        let scissors = |tiles: &[Tile], merge| {
            capture_runs(tiles, size, merge)
                .map(|run| (run.first_slot, run.scissor))
                .collect::<Vec<_>>()
        };
        assert_eq!(scissors(first, true), [(0, [0, 16, 64, 5])]);
        assert_eq!(scissors(tail, true), [(0, [64, 16, 7, 5])]);
        assert_eq!(scissors(first, false).len(), 4);
        assert_eq!(scissors(&plan.tiles[2..], true), [(0, [32, 16, 39, 5])]);
    }

    #[test]
    fn runs_stop_at_gaps_rows_empty_bins_and_different_draw_order() {
        let tiles = [
            tile(0, 0, &[1, 2]),
            tile(32, 0, &[1, 2]),
            tile(48, 0, &[2, 1]),
            tile(64, 0, &[]),
            tile(80, 0, &[2, 1]),
            tile(96, 0, &[2, 1]),
            tile(112, 16, &[2, 1]),
            tile(128, 16, &[2, 1]),
        ];
        let runs = capture_runs(&tiles, [144, 32], true)
            .map(|run| (run.first_slot, run.scissor[2], run.ids))
            .collect::<Vec<_>>();
        assert_eq!(
            runs,
            [
                (0, 16, &[1, 2][..]),
                (1, 16, &[1, 2]),
                (2, 16, &[2, 1]),
                (3, 16, &[]),
                (4, 32, &[2, 1]),
                (6, 32, &[2, 1]),
            ]
        );
    }

    #[test]
    fn instances_preserve_nonzero_ids_gaps_repeats_and_order() {
        let ids = [17, 18, 19, 21, 21, 22, 9, 10, 4];
        let ranges: Vec<_> = triangle_ranges(&ids, true).collect();
        assert_eq!(ranges, [17..20, 21..22, 21..23, 9..11, 4..5]);
        assert_eq!(ranges.into_iter().flatten().collect::<Vec<_>>(), ids);
        assert_eq!(triangle_ranges(&ids, false).count(), ids.len());
        assert_eq!(triangle_ranges(&[], true).count(), 0);
        assert_eq!(triangle_ranges(&[6], true).next(), Some(6..7));
    }

    #[test]
    fn dense_tiles_keep_the_full_pool() {
        let (plan, words) = schedule(&[2, 0, 1, 9, 2, 2], 4, true);
        assert_eq!(plan.sizes, [3, 1, 2]);
        assert_eq!(
            words,
            [
                3 * HEADS,
                0,
                16,
                16,
                16,
                32,
                16,
                HEADS,
                48,
                16,
                2 * HEADS,
                64,
                16,
                80,
                16
            ]
        );
        assert_eq!(plan.list_bytes(), 1032 + 3 * 4096);
        assert_eq!(plan.tiles[3].ids, (0..9).collect::<Vec<_>>());
    }

    #[test]
    fn minimum_budget_and_control_use_singletons() {
        assert_eq!(schedule(&[0, 1, 2], 1, true).0.sizes, [1; 3]);
        assert_eq!(schedule(&[2, 2, 2], 8, false).0.sizes, [1; 3]);
        assert_eq!(schedule(&[], 8, true).0.sizes, [] as [u32; 0]);
    }

    #[test]
    fn cap_origins_and_dispatch_the_partial_tail() {
        assert_eq!(schedule(&[0; 17], 8, true).0.sizes, [8, 8, 1]);
        assert_eq!(schedule(&[0; 129], 256, true).0.sizes, [128, 1]);
        for (layers, count) in [(8, 4), (16, 8), (32, 16), (64, 32), (128, 64), (256, 128)] {
            let (plan, words) = schedule(&[2; 129], layers, true);
            assert_eq!(plan.sizes[0], count);
            assert_eq!(words[0], count * HEADS);
            assert_eq!(plan.list_bytes(), 1032 + head_bytes(count));
            assert_eq!(plan.sizes.iter().sum::<u32>(), 129);
        }
        assert_eq!(schedule(&[2; 9], 8, true).0.sizes, [4, 4, 1]);
        assert!(
            crate::experimental::ResolveShader::MeshOnly
                .source()
                .contains(&format!("const ORIGIN_SLOTS = {MAX_TILES}u;"))
        );
    }
}
