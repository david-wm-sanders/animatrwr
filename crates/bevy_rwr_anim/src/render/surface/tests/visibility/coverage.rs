//! Count tile occupancy from dense winners or streamed 4×4 sample masks.
//! Draw order is stable across readback chunks. Zero depth is a valid hit.
use super::{Layout, pack};
use bevy::prelude::*;

pub type Winner = [u32; 4];

#[derive(Debug, Default, PartialEq)]
pub struct Coverage {
    occupied: usize,
    crowded: usize,
    disjoint: usize,
    peak: usize,
    spare: usize,
}

// A tile needs at least as many layers as its busiest sample. This is an
// optimistic bound, since a single layer assignment may have other conflicts.
pub fn coverage(layout: &Layout, samples: &[Winner], tile: u32) -> Coverage {
    let mut tracker = Tracker::new(layout.size, tile);
    for (draw, &[x0, y0, x1, y1, _, _, base, _]) in layout.words.iter().enumerate() {
        for y in y0..y1 {
            for x in x0..x1 {
                let first = base + 4 * ((y - y0) * (x1 - x0) + x - x0);
                for lane in 0..4 {
                    if samples[(first + lane) as usize][0] != (-1f32).to_bits() {
                        tracker.hit(u32::try_from(draw).unwrap(), x, y, lane);
                    }
                }
            }
        }
    }
    tracker.finish()
}

// Both sources visit every draw in order, so a tile only needs to
// remember the last draw it counted, even across readback boundaries.
struct Tracker {
    width: u32,
    side: u32,
    hits: Vec<u16>,
    tiles: Vec<(Option<u32>, usize, u16)>,
}

impl Tracker {
    fn new(viewport: UVec2, side: u32) -> Self {
        Self {
            width: viewport.x,
            side,
            hits: vec![0; viewport.element_product() as usize * 4],
            tiles: vec![
                (None, 0, 0);
                (viewport.x.div_ceil(side) * viewport.y.div_ceil(side)) as usize
            ],
        }
    }

    fn hit(&mut self, draw: u32, x: u32, y: u32, lane: u32) {
        let index = y / self.side * self.width.div_ceil(self.side) + x / self.side;
        let (last, layers, peak) = &mut self.tiles[index as usize];
        if *last != Some(draw) {
            *last = Some(draw);
            *layers += 1;
        }
        let n = &mut self.hits[(4 * (y * self.width + x) + lane) as usize];
        *n += 1;
        *peak = (*peak).max(*n);
    }

    fn finish(self) -> Coverage {
        let mut counts = Coverage::default();
        for (_, layers, peak) in self.tiles {
            counts.occupied += usize::from(layers > 0);
            counts.crowded += usize::from(layers > 1);
            counts.disjoint += usize::from(layers > 1 && peak == 1);
            counts.peak = counts.peak.max(layers);
            counts.spare += layers - usize::from(peak);
        }
        counts
    }
}

// A mask stores four sample bits per pixel in row-major order. Blocks use
// (draw, block row, block column) keys so a draw can span several masks.
pub fn mask_coverage(
    size: UVec2,
    masks: impl Iterator<Item = ([u32; 3], u64)>,
    tile: u32,
) -> Coverage {
    let mut tracker = Tracker::new(size, tile);
    for ([draw, y, x], mut lanes) in masks {
        while lanes != 0 {
            let i = lanes.trailing_zeros();
            tracker.hit(draw, x * 4 + i / 4 % 4, y * 4 + i / 16, i % 4);
            lanes &= lanes - 1;
        }
    }
    tracker.finish()
}

#[test]
fn distinct_msaa_lanes_can_share_a_tile_but_equal_lanes_cannot() {
    let layout = pack(
        [URect::new(1, 1, 2, 2); 2].into_iter(),
        UVec2::new(3, 3),
        128,
    )
    .unwrap();
    assert_eq!(layout.bounds(), URect::new(1, 1, 2, 2));
    let mut samples = [[(-1f32).to_bits(), 0, 0, 0]; 8];
    samples[0][0] = 0;
    samples[7][0] = 0;
    assert_eq!(
        coverage(&layout, &samples, 4),
        Coverage {
            occupied: 1,
            crowded: 1,
            disjoint: 1,
            peak: 2,
            spare: 1
        }
    );
    samples[4][0] = 0;
    assert_eq!(
        coverage(&layout, &samples, 4),
        Coverage {
            occupied: 1,
            crowded: 1,
            disjoint: 0,
            peak: 2,
            spare: 0
        }
    );
}

#[test]
fn streamed_masks_match_dense_coverage_across_block_edges() {
    let size = UVec2::new(9, 5);
    let layout = pack([URect::new(0, 0, 9, 5); 2].into_iter(), size, u64::MAX).unwrap();
    let mut samples = [[(-1f32).to_bits(), 0, 0, 0]; 2 * 45 * 4];
    // Draw zero spans three blocks. Draw one shares a sample at (4, 3)
    // but hits a different lane at the clipped right edge.
    for (draw, x, y, lane) in [
        (0, 3, 3, 3),
        (0, 4, 3, 1),
        (0, 8, 4, 0),
        (1, 4, 3, 1),
        (1, 8, 4, 3),
    ] {
        samples[((draw * 5 + y) * 9 + x) * 4 + lane][0] = 0;
    }
    let masks = [
        ([0, 0, 0], 1_u64 << 63),
        ([0, 0, 1], 1 << 49),
        ([0, 1, 2], 1),
        ([1, 0, 1], 1 << 49),
        ([1, 1, 2], 1 << 3),
    ];
    for side in [4, 8] {
        let dense = coverage(&layout, &samples, side);
        assert_eq!(dense.disjoint, 1);
        assert_eq!(dense.crowded, 2);
        assert_eq!(mask_coverage(size, masks.into_iter(), side), dense);
    }
}
