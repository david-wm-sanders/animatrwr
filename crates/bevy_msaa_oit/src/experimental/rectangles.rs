//! Rectangular capture batches for the D.8D queue. The producer and consumer
//! must agree on the same physical tile origins, including partial edge rows.
use bevy::prelude::{URect, UVec2};

/// Each batch contains whole tile rows, or part of one row if it is wider
/// than the slot budget. The last batch of a row never wraps into the next.
#[derive(Clone, Copy)]
pub struct CaptureGrid {
    extent: UVec2,
    across: u32,
    count: u32,
}

impl CaptureGrid {
    /// Construct from the viewport size in tiles and the maximum slots per batch.
    pub fn new(tiles: UVec2, slots: u32) -> Option<Self> {
        if slots == 0 || tiles.min_element() == 0 {
            return None;
        }
        let extent = UVec2::new(tiles.x.min(slots), (slots / tiles.x).max(1));
        let across = tiles.x.div_ceil(extent.x);
        let count = across.checked_mul(tiles.y.div_ceil(extent.y))?;
        Some(Self {
            extent,
            across,
            count,
        })
    }

    /// Dispatch one packing workgroup per rectangle in raster order.
    pub fn batches(self) -> u32 {
        self.count
    }

    /// Pixel bounds for one batch, clipped to the render target.
    pub fn scissor(self, batch: u32, size: UVec2) -> URect {
        let step = self.extent * crate::geometry::SIDE;
        let min = UVec2::new(batch % self.across, batch / self.across) * step;
        URect {
            min,
            max: (min + step).min(size),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::SIDE;

    #[test]
    fn rectangular_batches_charge_each_partial_row() {
        let grid = CaptureGrid::new(UVec2::new(33, 65), 32).unwrap();
        assert_eq!(grid.batches(), 130);
        assert!(CaptureGrid::new(UVec2::splat(65536), 1).is_none());
        assert!(CaptureGrid::new(UVec2::ZERO, 32).is_none());
        assert!(CaptureGrid::new(UVec2::ONE, 0).is_none());
    }

    #[test]
    fn scissors_partition_partial_pixels_and_wide_rows_once() {
        for (w, h, slots, expected) in [
            (256, 256, 256, 1),
            (256, 256, 32, 8),
            (257, 259, 128, 3),
            (523, 37, 32, 6),
            (1, 1, 32, 1),
        ] {
            let size = UVec2::new(w, h);
            let grid = CaptureGrid::new(size.map(|n| n.div_ceil(SIDE)), slots).unwrap();
            assert_eq!(grid.batches(), expected);
            let mut pixels = vec![0u8; (w * h) as usize];
            for i in 0..grid.batches() {
                let rect = grid.scissor(i, size);
                assert!(rect.width().div_ceil(SIDE) * rect.height().div_ceil(SIDE) <= slots);
                for y in rect.min.y..rect.max.y {
                    for x in rect.min.x..rect.max.x {
                        pixels[(y * w + x) as usize] += 1;
                    }
                }
            }
            assert!(pixels.iter().all(|&hits| hits == 1));
        }
    }
}
