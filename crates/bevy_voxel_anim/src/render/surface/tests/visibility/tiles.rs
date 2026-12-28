//! One list of original draw indices per screen tile, shared by all samples.
//! Rebuild from the current view's clipped, outline-inclusive rectangles.
//! Page order, point count and the number of covered samples are irrelevant.
use super::{Layout, Region};
use bevy::{prelude::*, render::render_resource::WgpuLimits};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Scan {
    #[default]
    Full,
    Tile8,
    Tile16,
    Listed16,
    Masked16,
}

impl Scan {
    pub const TILED: [Self; 2] = [Self::Tile8, Self::Tile16];

    pub fn side(self) -> u32 {
        match self {
            Self::Full => 1, // shader specialisation for the original scan
            Self::Tile8 => 8,
            Self::Tile16 | Self::Listed16 | Self::Masked16 => 16,
        }
    }

    pub fn listed(self) -> bool {
        matches!(self, Self::Listed16 | Self::Masked16)
    }

    pub fn for_limits(self, limits: &WgpuLimits, layout: &Layout) -> Option<Directory> {
        if self == Self::Full {
            return None;
        }
        let bytes = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let mut bins = build(&layout.regions, layout.size, self.side(), bytes)?;
        if self.listed() {
            bins.append_list(bytes, limits.max_compute_workgroups_per_dimension)?;
        }
        Some(bins)
    }
}

pub struct Directory {
    // Absolute offsets [0..=tiles] followed by the concatenated lists.
    words: Vec<u32>,
    tiles: usize,
    listed: Option<u32>,
}

impl Directory {
    // The outline footprint can extend beyond the raster rectangle.
    // Keep the original rect for sparse lookup and pad only the draw list.
    pub fn outlines(layout: &Layout, near: f32, widths: &[f32], limit: u64) -> Self {
        assert_eq!(widths.len(), layout.regions.len());
        let mut regions = layout.regions.clone();
        for r in &mut regions {
            r.screen.min = r.screen.min.saturating_sub(UVec2::splat(4));
            r.screen.max = (r.screen.max + 4).min(layout.size);
        }
        let mut bins = build(&regions, layout.size, 16, limit).unwrap();
        bins.words.push(near.to_bits());
        bins.words.extend(widths.iter().map(|w| w.to_bits()));
        assert!(bins.words.len() as u64 * 4 <= limit);
        bins
    }

    pub fn masked_pixel(&self, viewport: UVec2, x: u32, y: u32) -> bool {
        let side = Scan::Masked16.side();
        let i = (y / side * viewport.x.div_ceil(side) + x / side) as usize;
        self.words[i] == self.words[i + 1]
    }

    // Append one screen index per nonempty tile to the existing upload.
    // Preserve the original absolute offsets and per-tile draw order. An
    // oversized list must never silently drop a tile from the dispatch.
    fn append_list(&mut self, bytes: u64, groups: u32) -> Option<()> {
        let start = self.words.len();
        let limit = usize::try_from(bytes / 4).unwrap_or(usize::MAX);
        self.words
            .try_reserve_exact(self.tiles.min(limit.checked_sub(start)?))
            .ok()?;
        for tile in 0..self.tiles {
            if self.words[tile] != self.words[tile + 1] {
                if self.words.len() == limit {
                    return None;
                }
                self.words.push(u32::try_from(tile).ok()?);
            }
        }
        let count = u32::try_from(self.words.len() - start).ok()?;
        if count == 0 || count > groups || groups < 4 {
            return None;
        }
        self.listed = Some(count);
        Some(())
    }

    pub fn words(&self) -> &[u32] {
        &self.words
    }

    pub fn listed(&self) -> Option<u32> {
        self.listed
    }

    // Readback only. Keep every candidate pixel, even a transparent one.
    // Convert undefined gaps to transparent black for whole-buffer hashes.
    // The fixed checks seed these bytes and verify that B2 left them alone.
    pub fn materialise_gaps(
        &self,
        viewport: UVec2,
        bytes: &mut [u8],
        sentinel: Option<&[u8]>,
    ) -> usize {
        const PIXEL: usize = 4 * 8;
        let width = viewport.x as usize;
        let side = Scan::Masked16.side() as usize;
        let columns = width.div_ceil(side);
        assert_eq!(self.tiles, columns * (viewport.y as usize).div_ceil(side));
        assert_eq!(bytes.len(), width * viewport.y as usize * PIXEL);
        let mut skipped = 0;
        for (y, row) in bytes.chunks_exact_mut(width * PIXEL).enumerate() {
            for (x, span) in row.chunks_mut(side * PIXEL).enumerate() {
                let i = y / side * columns + x;
                if self.words[i] == self.words[i + 1] {
                    if let Some(white) = sentinel {
                        assert!(
                            span.as_chunks::<PIXEL>()
                                .0
                                .iter()
                                .all(|pixel| pixel == white)
                        );
                    }
                    skipped += span.len() / PIXEL;
                    span.fill(0);
                }
            }
        }
        skipped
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
            self.words[self.tiles] as usize - self.tiles - 1,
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
        listed: None,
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

#[test]
fn listed_tiles_keep_one_entry_per_nonempty_tile_with_exact_limits() {
    let regions = [
        URect::new(0, 0, 1, 1),
        URect::new(0, 0, 2, 2),
        URect::new(34, 18, 35, 19),
    ]
    .map(|screen| Region {
        screen,
        origin: screen.min,
    });
    let bins = || build(&regions, UVec2::new(35, 19), 16, 48).unwrap();
    let mut listed = bins();
    listed.append_list(48, 4).unwrap();
    assert_eq!(listed.listed, Some(2));
    assert_eq!(listed.words[..10], bins().words);
    assert_eq!(listed.words[10..], [0, 5]);
    assert!(bins().append_list(47, 4).is_none());
    let all = [Region {
        screen: URect::new(0, 0, 35, 19),
        origin: UVec2::ZERO,
    }];
    let mut over = build(&all, UVec2::new(35, 19), 16, 128).unwrap();
    assert!(over.append_list(128, 5).is_none());
}

#[test]
fn skipped_samples_are_materialised_only_in_empty_tiles() {
    let size = UVec2::new(35, 19);
    let region = Region {
        screen: URect::new(34, 18, 35, 19),
        origin: UVec2::ZERO,
    };
    let bins = build(&[region], size, 16, 128).unwrap();
    let mut output = vec![1; 35 * 19 * 32];
    assert_eq!(
        bins.materialise_gaps(size, &mut output, Some(&[1; 32])),
        35 * 19 - 9
    );
    for (i, pixel) in output.as_chunks::<32>().0.iter().enumerate() {
        assert_eq!(*pixel, [u8::from(i % 35 >= 32 && i / 35 >= 16); 32]);
    }
}

#[derive(Default)]
pub struct Occupancy {
    pub candidates: u64,
    pub occupied: u64,
    pub clipped: u64,
    // Number of screen tiles with exactly N occupied character layers.
    pub layers: Vec<u64>,
}

// Count (instance, screen tile) pairs. Only depth is defined for empty
// samples. Even a fully transparent winner still owns its surface.
pub fn occupancy(layout: &Layout, samples: &[[u32; 4]], tile: u32) -> Occupancy {
    let cols = layout.size.x.div_ceil(tile);
    let rows = layout.size.y.div_ceil(tile);
    let mut layers = vec![0_usize; (cols * rows) as usize];
    let mut counts = Occupancy::default();
    let mut area = 0_u64;
    for (region, words) in layout.regions.iter().zip(&layout.words) {
        let screen = region.screen;
        let lo = screen.min / tile;
        let hi = (screen.max - UVec2::ONE) / tile;
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let start = UVec2::new(x, y) * tile;
                let rect = screen.intersect(URect::from_corners(start, start + UVec2::splat(tile)));
                let pixels = u64::from(rect.width()) * u64::from(rect.height());
                counts.candidates += 1;
                area += pixels;
                let hit = (rect.min.y..rect.max.y).any(|row| {
                    let first = words[6]
                        + 4 * ((row - screen.min.y) * screen.width() + rect.min.x - screen.min.x);
                    samples[first as usize..(first + 4 * rect.width()) as usize]
                        .iter()
                        .any(|s| s[0] != (-1f32).to_bits())
                });
                if hit {
                    counts.occupied += 1;
                    counts.clipped += pixels;
                    layers[(y * cols + x) as usize] += 1;
                }
            }
        }
    }
    assert_eq!(area * 4, samples.len() as u64);
    for n in layers {
        if counts.layers.len() <= n {
            counts.layers.resize(n + 1, 0);
        }
        counts.layers[n] += 1;
    }
    counts
}

#[test]
fn tiles_preserve_independent_layers_and_clipped_edges() {
    let rects = [
        URect::new(2, 1, 6, 5),
        URect::new(2, 1, 6, 5),
        URect::new(8, 4, 9, 5),
    ];
    let layout = super::pack(rects.into_iter(), UVec2::new(9, 5), u64::MAX).unwrap();
    let mut samples = vec![[(-1_f32).to_bits(), 0, 0, 0]; 33 * 4];
    // Zero depth and zero opacity are valid. A hit in lane 3 is enough.
    for pixel in [0, 16, 32] {
        samples[pixel * 4 + 3][0] = 0;
    }
    let counts = occupancy(&layout, &samples, 4);
    assert_eq!((counts.candidates, counts.occupied), (9, 3));
    assert_eq!(counts.layers, [4, 1, 1]);
    assert_eq!(counts.clipped, 2 * (2 * 3) + 1);
}
