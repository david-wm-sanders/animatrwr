//! CPU workload descriptions and conservative memory estimates for the scale trials.
//! Estimate a full run before materialising any synthetic points.
pub mod atlas;
pub mod chunks;
pub mod fixture;
pub mod projection;
pub mod shaders;

use super::{
    raster::{Draw, end_rank},
    tiling::{
        SIDE,
        compact::{BLOCK, THREADS, budget},
    },
};
use bevy::prelude::*;
use bevy_rwr_assets::MAX_BONES;
use std::ops::Range;

pub const MIB: u64 = 1 << 20;
pub const SAMPLES: u64 = 4;
pub const TILE_BYTES: u64 = SIDE as u64 * SIDE as u64 * SAMPLES * 8;
pub const PAGE_POINTS: u32 = 1_000_000;

#[derive(Clone, Copy, Debug)]
pub enum Geometry {
    Shared,
    Synchronised,
    Unique,
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Dense,
    Many,
}

impl Shape {
    // One large foreground patch or 10 by 10 smaller ones at the same
    // nominal spacing and depth. Both layouts fit the signed point format.
    pub fn extent(self) -> UVec3 {
        match self {
            Self::Dense => UVec3::new(100, 200, 10),
            Self::Many => UVec3::new(10, 20, 10),
        }
    }
}

pub struct Workload {
    geometry: Geometry,
    pub points: u32,
    pub actors: u32,
    pub per_actor: u32,
    split: u32,
    pub columns: u32,
    pub rows: u32,
}

pub struct Actor {
    pub source: Range<u32>,
    pub centres: Range<u32>,
    pub pose: u32,
    pub cell: UVec2,
}

impl Workload {
    pub fn new(points: u32, shape: Shape, geometry: Geometry) -> Option<Self> {
        let patch = Shape::Dense.extent().element_product();
        if points == 0 || !points.is_multiple_of(patch) {
            return None;
        }
        end_rank(0, points, 2)?;
        let per_actor = shape.extent().element_product();
        let split = Shape::Dense.extent().x / shape.extent().x;
        // Fit 1:2 patches into a 16:9 viewport with the same vacant tail
        // in either layout. Never truncate the last character.
        let patches = points / patch;
        let square = (patches * 32).div_ceil(9);
        let columns = ((square - 1).isqrt() + 1).min(patches);
        Some(Self {
            geometry,
            points,
            split,
            per_actor,
            actors: points / per_actor,
            columns: columns * split,
            rows: patches.div_ceil(columns) * split,
        })
    }

    pub fn actor(&self, slot: u32) -> Option<Actor> {
        if slot >= self.actors {
            return None;
        }
        let start = slot * self.per_actor;
        let source = if matches!(self.geometry, Geometry::Unique) {
            start
        } else {
            0
        };
        let split = self.split;
        let patch = slot / (split * split);
        let wide = self.columns / split;
        Some(Actor {
            source: source..source + self.per_actor,
            centres: start..start + self.per_actor,
            pose: if matches!(self.geometry, Geometry::Synchronised) {
                0
            } else {
                slot
            },
            cell: UVec2::new(
                (patch % wide) * split + slot % split,
                (patch / wide) * split + slot / split % split,
            ),
        })
    }

    // One extra tile for arbitrary alignment, then round the billboard
    // radius outwards on both sides. Check real posed rectangles in 8B.
    fn tiles_per_actor(&self, size: UVec2, width: u32) -> u64 {
        let padding = 2 * width.div_ceil(2 * SIDE);
        let span = |pixels: u32, cells| {
            u64::from(
                (pixels.div_ceil(cells).div_ceil(SIDE) + 1 + padding).min(pixels.div_ceil(SIDE)),
            )
        };
        span(size.x, self.columns) * span(size.y, self.rows)
    }
}

pub struct Limits {
    pub binding: u64,
    pub groups: u32,
    pub dimension: u32,
}

#[derive(Debug, PartialEq)]
pub enum Stop {
    View,
    Dispatch,
    Binding,
    Overflow,
    Budget,
}

pub struct Estimate {
    pub source: u64,
    pub pose: u64,
    pub dense: u64,
    pub winners: u64,
    pub pages: u32,
    pub scratch: u64,
    pub peak: u64,
}

// All page-local rank records, lists, scan scratch and winners must be
// bindable. One dispatch per actor projects both layers. The two flat
// count and scatter passes visit all ranks in a page.
pub fn page(limits: &Limits, points: u32, slots: u32, tiles: u64, refs: u64) -> Result<u64, Stop> {
    let ranks = end_rank(0, points, 2).ok_or(Stop::Overflow)?;
    let tiles = u32::try_from(tiles).map_err(|_| Stop::Overflow)?;
    let ids = u64::from(ranks)
        .checked_mul(refs)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(Stop::Overflow)?;
    let winners = u64::from(tiles) * TILE_BYTES;
    if slots > limits.groups
        || ranks.div_ceil(THREADS) > limits.groups
        || tiles.div_ceil(BLOCK) > limits.groups
    {
        return Err(Stop::Dispatch);
    }
    if winners > limits.binding
        || u64::from(slots) * size_of::<[Mat4; MAX_BONES]>() as u64 > limits.binding
    {
        return Err(Stop::Binding);
    }
    let bytes = budget(tiles, ranks, ids, limits.binding).ok_or(Stop::Binding)?;
    bytes
        .into_iter()
        .try_fold(u64::from(points) * 16, |sum, n| {
            sum.checked_add(n).ok_or(Stop::Overflow)
        })
}

pub fn estimate(
    w: &Workload,
    size: UVec2,
    width: u32,
    limits: &Limits,
    ceiling: u64,
) -> Result<Estimate, Stop> {
    if width == 0
        || size.min_element() == 0
        || size.max_element() > limits.dimension
        || size.max_element() > u32::MAX / 256
    {
        return Err(Stop::View);
    }
    let pixels = u64::from(size.x) * u64::from(size.y);
    // Two resident view buffers: four opaque depth samples and one linear
    // RGBA32F output per pixel. No expanded per-character Hit array.
    let view = pixels * 16;
    if view > limits.binding
        || size.x.div_ceil(SIDE) > limits.groups
        || size.y.div_ceil(SIDE) > limits.groups
        || pixels.div_ceil(u64::from(THREADS)) > u64::from(limits.groups)
    {
        return Err(Stop::View);
    }
    if limits.groups < 4 || pixels > u64::from(u32::MAX) / SAMPLES || limits.binding < 32 * MIB {
        return Err(Stop::Binding);
    }
    let last = w.actor(w.actors - 1).ok_or(Stop::Overflow)?;
    let source = u64::from(last.source.end) * size_of::<crate::point_buffer::VoxelPoint8>() as u64;
    let pose = u64::from(last.pose + 1) * size_of::<[Mat4; MAX_BONES]>() as u64;
    let actors = u64::from(w.actors);
    let commands = actors * (16 + size_of::<Draw>() as u64);
    let dense = pixels
        .checked_mul(SAMPLES * 8 * actors)
        .ok_or(Stop::Overflow)?;
    let tiles = w.tiles_per_actor(size, width);
    let winners = tiles
        .checked_mul(TILE_BYTES * actors)
        .ok_or(Stop::Overflow)?;
    // A footprint no wider than one tile can straddle two per axis.
    let refs = (u64::from(width).div_ceil(u64::from(SIDE)) + 1)
        .pow(2)
        .min(tiles);
    let mut slots = w.actors.min(PAGE_POINTS / w.per_actor);
    let scratch = loop {
        let n = slots * w.per_actor;
        match page(limits, n, slots, tiles * u64::from(slots), refs) {
            Ok(bytes) => break bytes,
            Err(reason) if slots <= 1 => return Err(reason),
            Err(_) => slots = slots.div_ceil(2),
        }
    };
    // All source pages and independent winners stay resident. Recycle
    // centres and bins after each page. Allow one upload and one readback
    // chunk in addition to persistent depth, output and a tile directory.
    let directory = tiles.checked_mul(actors * 16).ok_or(Stop::Overflow)?;
    let peak = [
        source,
        pose,
        commands,
        view,
        view,
        directory,
        winners,
        scratch,
        64 * MIB,
    ]
    .into_iter()
    .try_fold(0u64, |sum, n| sum.checked_add(n).ok_or(Stop::Overflow))?;
    if peak > ceiling {
        return Err(Stop::Budget);
    }
    Ok(Estimate {
        source,
        pose,
        dense,
        winners,
        pages: w.actors.div_ceil(slots),
        scratch,
        peak,
    })
}
