//! A logical 4x4 block fits either physical tile size. Only the current
//! four-row band needs sample data. Sort the digests by draw and screen
//! position, never by reservation order.
use super::chunks::Reader;
use crate::render::surface::tests::visibility::{
    Layout, coverage::Winner, sparse, tiles::Directory,
};
use bevy::{prelude::*, render::render_resource::Buffer};
use std::collections::BTreeMap;
mod tests;

const EMPTY: Winner = [(-1f32).to_bits(), 0, 0, 0];

struct Block {
    key: [u32; 3],
    lanes: u64,
    hash: blake3::Hash,
}

#[derive(Default)]
pub struct Samples {
    band: Option<(u32, u32)>,
    pending: BTreeMap<u32, [Winner; 64]>,
    blocks: Vec<Block>,
    pub transparent: bool,
    tie_depths: Vec<u32>,
    pub tie: bool,
}

impl Samples {
    fn flush(&mut self) {
        let Some((draw, y)) = self.band.take() else {
            return;
        };
        for (x, samples) in std::mem::take(&mut self.pending) {
            let mut lanes = 0;
            for (i, sample) in samples.iter().enumerate() {
                if sample[0] != EMPTY[0] {
                    lanes |= 1 << i;
                }
            }
            self.blocks.push(Block {
                key: [draw, y, x],
                lanes,
                hash: blake3::hash(bytemuck::cast_slice(&samples)),
            });
        }
    }

    fn pixel(&mut self, draw: u32, x: u32, y: u32, samples: &[Winner]) {
        if samples.iter().all(|w| w[0] == EMPTY[0]) {
            return;
        }
        if self.band != Some((draw, y / 4)) {
            self.flush();
            self.band = Some((draw, y / 4));
        }
        let block = self.pending.entry(x / 4).or_insert([EMPTY; 64]);
        let first = (4 * (4 * (y % 4) + x % 4)) as usize;
        for (lane, &sample) in samples.iter().enumerate() {
            // Empty lanes define only depth. Zero depth is a valid winner.
            if sample[0] != EMPTY[0] {
                self.transparent |= sample[2] == 0;
                block[first + lane] = sample;
            }
        }
    }

    fn dense_chunk(&mut self, layout: &Layout, offset: u64, bytes: &[u8]) {
        let mut index = u32::try_from(offset / 16).unwrap();
        let mut draw = layout.words.partition_point(|r| r[6] <= index) - 1;
        let words: &[Winner] = bytemuck::cast_slice(bytes);
        let (pixels, []) = words.as_chunks::<4>() else {
            panic!("dense readback split an MSAA pixel");
        };
        for pixel in pixels {
            if layout.words.get(draw + 1).is_some_and(|r| r[6] == index) {
                draw += 1;
            }
            let [x, y, right, _, _, _, base, _] = layout.words[draw];
            let p = (index - base) / 4;
            self.pixel(
                u32::try_from(draw).unwrap(),
                x + p % (right - x),
                y + p / (right - x),
                pixel,
            );
            if !self.tie_depths.is_empty() && !self.tie {
                for (depth, sample) in self.tie_depths[(index - base) as usize..]
                    .iter_mut()
                    .zip(pixel)
                {
                    if draw == 0 {
                        *depth = sample[0];
                    } else if *depth != EMPTY[0] && *depth == sample[0] {
                        self.tie = true;
                    }
                }
            }
            index += 4;
        }
    }

    pub fn dense(
        reader: &Reader,
        world: &World,
        layout: &Layout,
        buffer: &Buffer,
        check_tie: bool,
    ) -> Self {
        let mut samples = Self::default();
        if check_tie {
            let [a, b] = layout.words.as_slice() else {
                panic!("expected a crossing pair")
            };
            assert_eq!(a[..4], b[..4]);
            samples.tie_depths.resize(b[6] as usize, EMPTY[0]);
        }
        let bytes = layout.bytes / layout.format.stride() * 16;
        reader.chunks(world, buffer, bytes, |offset, chunk| {
            samples.dense_chunk(layout, offset, chunk);
        });
        samples.tie_depths = Vec::new();
        samples.finish()
    }

    fn finish(mut self) -> Self {
        self.flush();
        self.blocks.sort_unstable_by_key(|b| b.key);
        assert!(self.blocks.windows(2).all(|p| p[0].key < p[1].key));
        self
    }

    pub fn digest(&self, layout: &Layout) -> blake3::Hash {
        let mut hash = blake3::Hasher::new();
        hash.update(bytemuck::bytes_of(&layout.size.to_array()));
        hash.update(&u32::try_from(layout.words.len()).unwrap().to_le_bytes());
        for rect in &layout.words {
            hash.update(bytemuck::cast_slice(&rect[..7]));
        }
        for block in &self.blocks {
            hash.update(bytemuck::bytes_of(&block.key));
            hash.update(block.hash.as_bytes());
        }
        hash.finalize()
    }

    pub fn masks(&self) -> impl Iterator<Item = ([u32; 3], u64)> + '_ {
        self.blocks.iter().map(|b| (b.key, b.lanes))
    }

    pub fn occupied(&self, side: u32) -> u32 {
        let mut tiles = self
            .blocks
            .iter()
            .map(|b| {
                let [draw, y, x] = b.key;
                (draw, y * 4 / side, x * 4 / side)
            })
            .collect::<Vec<_>>();
        tiles.sort_unstable();
        tiles.dedup();
        u32::try_from(tiles.len()).unwrap()
    }
}

// Invert the small directory once. Read occupied slots in physical order,
// with whole tiles per transfer, even when the last copy is short.
fn locations(layout: &Layout, side: u32, slots: &[u32]) -> Vec<(u32, u32, u32)> {
    let mut ordered = vec![None; slots[0] as usize];
    let mut next = 1;
    for (draw, &rect) in layout.words.iter().enumerate() {
        let extent = sparse::extent(rect, side);
        assert_eq!(next, rect[7]);
        for y in 0..extent.y {
            for x in 0..extent.x {
                let slot = slots[next as usize];
                next += 1;
                if slot != u32::MAX {
                    let origin = (
                        u32::try_from(draw).unwrap(),
                        (rect[0] / side + x) * side,
                        (rect[1] / side + y) * side,
                    );
                    assert!(ordered[slot as usize].replace(origin).is_none());
                }
            }
        }
    }
    assert_eq!(next as usize, slots.len());
    ordered.into_iter().map(Option::unwrap).collect()
}

impl Samples {
    fn tile(&mut self, layout: &Layout, (draw, x, y): (u32, u32, u32), side: u32, tile: &[Winner]) {
        let [left, top, right, bottom, ..] = layout.words[draw as usize];
        let (pixels, []) = tile.as_chunks::<4>() else {
            panic!("tile readback split an MSAA pixel");
        };
        for (i, pixel) in (0..).zip(pixels) {
            let px = x + i % side;
            let py = y + i / side;
            if (left..right).contains(&px) && (top..bottom).contains(&py) {
                self.pixel(draw, px, py, pixel);
            }
        }
    }

    pub fn tiled(
        reader: &Reader,
        world: &World,
        layout: &Layout,
        buffer: &Buffer,
        side: u32,
        slots: &[u32],
    ) -> Self {
        let order = locations(layout, side, slots);
        let stride = u64::from(side).pow(2) * 4 * 16;
        let mut samples = Self::default();
        reader.chunks(
            world,
            buffer,
            u64::from(slots[0]) * stride,
            |offset, bytes| {
                let first = usize::try_from(offset / stride).unwrap();
                let tiles = bytes.chunks_exact(usize::try_from(stride).unwrap());
                assert_eq!(tiles.remainder(), []);
                for (index, tile) in (first..).zip(tiles) {
                    samples.tile(layout, order[index], side, bytemuck::cast_slice(tile));
                }
            },
        );
        samples.finish()
    }
}

pub fn overlay(
    reader: &Reader,
    world: &World,
    output: &Buffer,
    size: UVec2,
    mask: Option<&Directory>,
    region: Option<URect>,
) -> blake3::Hash {
    let mut hash = blake3::Hasher::new();
    assert_eq!(output.size(), u64::from(size.element_product()) * 32);
    reader.chunks(world, output, output.size(), |offset, bytes| {
        overlay_chunk(&mut hash, size, mask, region, offset, bytes);
    });
    hash.finalize()
}

// Hash skipped pixels as transparent black. The GPU can leave arbitrary
// data there, so use the absolute pixel offset even for a short final copy.
fn overlay_chunk(
    hash: &mut blake3::Hasher,
    size: UVec2,
    mask: Option<&Directory>,
    region: Option<URect>,
    offset: u64,
    bytes: &[u8],
) {
    if mask.is_none() && region.is_none() {
        hash.update(bytes);
        return;
    }
    let (pixels, tail) = bytes.as_chunks::<32>();
    assert_eq!(tail, []);
    let first = u32::try_from(offset / 32).unwrap();
    for (p, pixel) in (first..).zip(pixels) {
        let (x, y) = (p % size.x, p / size.x);
        let gap = mask.is_some_and(|m| m.masked_pixel(size, x, y))
            || region.is_some_and(|r| x < r.min.x || y < r.min.y || x >= r.max.x || y >= r.max.y);
        hash.update(if gap { &[0; 32] } else { pixel });
    }
}
