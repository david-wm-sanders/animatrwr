//! One list of original draw indices per screen tile, shared by all samples.
//! Rebuild from the current view's clipped, outline-inclusive rectangles.
//! Page order, point count and the number of covered samples are irrelevant.
use super::{Layout, Region};
use bevy::{
    prelude::*,
    render::{render_resource::*, renderer::RenderDevice},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Scan {
    #[default]
    Full,
    Tile8,
    Tile16,
}

impl Scan {
    pub const TILED: [Self; 2] = [Self::Tile8, Self::Tile16];

    pub fn side(self) -> u32 {
        match self {
            Self::Full => 1, // shader specialisation for the original scan
            Self::Tile8 => 8,
            Self::Tile16 => 16,
        }
    }

    pub fn directory(self, device: &RenderDevice, layout: &Layout) -> Option<Directory> {
        if self == Self::Full {
            return None;
        }
        let limits = device.limits();
        let bytes = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        build(&layout.regions, layout.size, self.side(), bytes)
    }
}

pub(super) struct Directory {
    // Absolute offsets [0..=tiles] followed by the concatenated lists.
    words: Vec<u32>,
    tiles: usize,
}

impl Directory {
    pub fn upload(&self, device: &RenderDevice) -> Buffer {
        device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("surface tile candidates"),
            contents: bytemuck::cast_slice(&self.words),
            usage: BufferUsages::STORAGE,
        })
    }

    pub fn report(&self) {
        let mut occupied = 0;
        let mut peak = 0;
        for pair in self.words[..=self.tiles].windows(2) {
            let count = pair[1] - pair[0];
            occupied += usize::from(count != 0);
            peak = peak.max(count);
        }
        eprintln!(
            "tiles,{},{occupied},{peak},{},{}",
            self.tiles,
            self.words.len() - self.tiles - 1,
            self.words.len() * 4
        );
    }
}

fn build(regions: &[Region], viewport: UVec2, side: u32, bytes: u64) -> Option<Directory> {
    let grid = UVec2::new(viewport.x.div_ceil(side), viewport.y.div_ceil(side));
    let tiles = grid.x.checked_mul(grid.y)?;
    let header = tiles.checked_add(1)?;
    let limit = u32::try_from(bytes / 4).unwrap_or(u32::MAX);
    if header > limit || tiles == 0 {
        return None;
    }
    // Half-open bounds visit each (tile, draw) once, including partial edge
    // tiles. Never merge two instances that happen to share model data.
    let covered = |region: &Region| {
        let lo = region.screen.min / side;
        let max = region.screen.max;
        let hi = UVec2::new(max.x.div_ceil(side), max.y.div_ceil(side));
        (lo.y..hi.y).flat_map(move |y| (lo.x..hi.x).map(move |x| (y * grid.x + x) as usize))
    };
    let mut words = Vec::<u32>::new();
    words.try_reserve_exact(header as usize).ok()?;
    words.resize(header as usize, 0);
    for region in regions {
        if region.screen.is_empty() || region.screen.max.cmpgt(viewport).any() {
            return None;
        }
        for tile in covered(region) {
            words[tile + 1] = words[tile + 1].checked_add(1)?;
        }
    }
    // Slot t+1 starts as the write cursor for tile t. After the fill it
    // holds the exclusive end, which is also the start of the next list.
    words[0] = header;
    let mut total = header;
    for count in &mut words[1..] {
        let start = total;
        total = total.checked_add(*count)?;
        if total > limit {
            return None;
        }
        *count = start;
    }
    words.try_reserve_exact((total - header) as usize).ok()?;
    words.resize(total as usize, 0);
    for (draw, region) in regions.iter().enumerate() {
        for tile in covered(region) {
            let cursor = words[tile + 1] as usize;
            words[cursor] = u32::try_from(draw).ok()?;
            words[tile + 1] += 1;
        }
    }
    Some(Directory {
        words,
        tiles: tiles as usize,
    })
}

#[test]
fn crowded_tile_keeps_every_draw_or_rejects_the_whole_directory() {
    let viewport = UVec2::splat(16);
    let regions: Vec<_> = (0..266)
        .map(|_| Region {
            screen: URect::new(0, 0, 16, 16),
            origin: UVec2::ZERO,
        })
        .collect();
    let bytes = 4 * (2 + 266);
    let directory = build(&regions, viewport, 16, bytes).unwrap();
    assert_eq!(directory.words[..2], [2, 268]);
    assert!(directory.words[2..].iter().copied().eq(0..266));
    assert!(build(&regions, viewport, 16, bytes - 1).is_none());
}

#[test]
fn tile_ranges_preserve_ties_and_clip_to_odd_edges() {
    let viewport = UVec2::new(35, 19);
    let first = URect::new(0, 0, 8, 8);
    let rects = [
        first,
        URect::new(7, 6, 35, 9),
        first,
        URect::new(34, 18, 35, 19),
    ];
    let regions = rects.map(|screen| Region {
        screen,
        origin: screen.min,
    });
    for scan in Scan::TILED {
        let side = scan.side();
        let directory = build(&regions, viewport, side, u64::MAX).unwrap();
        let grid = UVec2::new(viewport.x.div_ceil(side), viewport.y.div_ceil(side));
        let words = directory.words;
        for (t, pair) in words[..=directory.tiles].windows(2).enumerate() {
            let i = u32::try_from(t).unwrap();
            let lo = UVec2::new(i % grid.x, i / grid.x) * side;
            let tile = URect::from_corners(lo, (lo + side).min(viewport));
            let expected: Vec<_> = (0u32..4)
                .filter(|&j| !rects[j as usize].intersect(tile).is_empty())
                .collect();
            assert_eq!(&words[pair[0] as usize..pair[1] as usize], expected);
        }
        let bytes = words.len() as u64 * 4;
        assert!(build(&regions, viewport, side, bytes).is_some());
        assert!(build(&regions, viewport, side, bytes - 1).is_none());
    }
    assert!(build(&regions, UVec2::splat(u32::MAX), 8, u64::MAX).is_none());
}
