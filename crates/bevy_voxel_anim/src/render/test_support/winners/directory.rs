//! CPU index for the stored control. A composition tile references only
//! overlapping instances. Each reference addresses a rectangle of 8 px
//! tiles in the shared winner buffer, independent of the insertion order.
use bevy::prelude::{URect, UVec2};

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(in crate::render) struct Region {
    rank: u32,
    base: u32,
    first: UVec2,
    end: UVec2,
}

pub(in crate::render) struct Directory {
    grid: UVec2,
    bins: Vec<Vec<Region>>,
    rows: Vec<Region>,
    tiles: u32,
}

impl Directory {
    pub(in crate::render) fn new(size: UVec2) -> Self {
        let grid = size.map(|n| n.div_ceil(16));
        Self {
            grid,
            bins: vec![vec![]; grid.element_product() as usize],
            rows: Vec::new(),
            tiles: 0,
        }
    }

    // Input bounds are viewport-local. Round out once to retain the four
    // possible child tiles, even when the contour crosses a parent edge.
    pub(in crate::render) fn add(&mut self, rank: u32, bounds: URect) {
        let first = bounds.min / 8;
        let end = bounds.max.map(|n| n.div_ceil(8));
        let region = Region {
            rank,
            base: self.tiles,
            first,
            end,
        };
        self.tiles = self
            .tiles
            .checked_add((end - first).element_product())
            .unwrap();
        self.rows.push(region);
        for y in first.y / 2..end.y.div_ceil(2) {
            for x in first.x / 2..end.x.div_ceil(2) {
                self.bins[(y * self.grid.x + x) as usize].push(region);
            }
        }
    }

    // First two words are the first mesh rank and the tile row stride.
    // The final sentinel lets even an empty tile consume a half-open range.
    pub(in crate::render) fn flatten(&self) -> (Vec<u32>, Vec<Region>) {
        let mut offsets = vec![u32::try_from(self.rows.len()).unwrap(), self.grid.x];
        let mut refs = Vec::new();
        for bin in &self.bins {
            offsets.push(u32::try_from(refs.len()).unwrap());
            refs.extend_from_slice(bin);
        }
        offsets.push(u32::try_from(refs.len()).unwrap());
        (offsets, refs)
    }
}

#[test]
fn partial_edges_and_viewport_offsets() {
    let origin = UVec2::new(7, 19);
    let size = UVec2::new(35, 17);
    let mut dir = Directory::new(size);
    let rect = URect::new(22, 34, 42, 36);
    dir.add(1, URect::from_corners(rect.min - origin, rect.max - origin));
    dir.add(0, URect::new(0, 0, 8, 8));
    let (offsets, rows) = dir.flatten();
    assert_eq!(offsets, [2, 3, 0, 2, 3, 4, 5, 6, 7]);
    assert_eq!(rows[0].first, UVec2::ONE);
    assert_eq!(rows[0].end, UVec2::new(5, 3));
    assert_eq!(rows[1].base, 8);
    assert_eq!(rows[1].rank, 0);
    assert_eq!(dir.tiles, 9);
    assert_eq!(size_of::<Region>(), 24);
}

#[test]
fn empty_and_disjoint_tiles() {
    let mut dir = Directory::new(UVec2::new(48, 16));
    assert_eq!(dir.flatten().0, [0, 3, 0, 0, 0, 0]);
    dir.add(0, URect::new(0, 0, 16, 16));
    dir.add(1, URect::new(32, 0, 48, 16));
    assert_eq!(dir.flatten().0, [2, 3, 0, 1, 1, 2]);
}
