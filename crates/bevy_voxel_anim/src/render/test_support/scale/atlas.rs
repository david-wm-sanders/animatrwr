//! CPU-side page layout and binding admission for independent actor surfaces.
use super::{Limits, MIB, PAGE_POINTS, SAMPLES, Stop, TILE_BYTES};
use crate::render::test_support::{
    raster::{Draw, end_rank},
    tiling::{
        RECORD, SIDE,
        compact::{BLOCK, THREADS, budget},
    },
};
use bevy::{math::URect, prelude::*};

pub const LIMITS: Limits = Limits {
    binding: 128 * MIB,
    groups: 65_535,
    dimension: 8192,
};

pub const PAIR_SIZE: UVec2 = UVec2::new(319, 317);

pub fn pair() -> [Request; 2] {
    [
        Request {
            actor: 17,
            points: 2,
            pixels: URect::new(8, 8, 24, 24),
        },
        Request {
            actor: 42,
            points: 1,
            pixels: URect::new(16, 16, 32, 32),
        },
    ]
}

pub(crate) struct Request {
    pub(crate) actor: u32,
    pub(crate) points: u32,
    // Clipped, half-open, including both layers. Omit culled actors.
    pub(crate) pixels: URect,
}

impl Request {
    // Count whole allocated tiles even where only a sliver of the
    // clipped, padded rectangle crosses the first or last tile.
    pub(crate) fn tile_span(&self) -> UVec2 {
        self.pixels.max.map(|n| n.div_ceil(SIDE)) - self.pixels.min / SIDE
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Region {
    pub origin: UVec2,
    pub extent: UVec2,
    pub base: u32,
    pub first: u32,
    pub count: u32,
    pub actor: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Classic,
    Main,
    Standard,
    Enhanced,
    StandardReject,
    EnhancedReject,
    StandardCompact,
    EnhancedCompact,
}

impl Style {
    pub(crate) fn filtered(self) -> bool {
        !matches!(self, Self::Classic | Self::Main)
    }

    pub fn reject_empty(self) -> bool {
        matches!(self, Self::StandardReject | Self::EnhancedReject)
    }

    pub fn compact(self) -> bool {
        matches!(self, Self::StandardCompact | Self::EnhancedCompact)
    }

    pub fn glow(self) -> bool {
        matches!(
            self,
            Self::Enhanced | Self::EnhancedReject | Self::EnhancedCompact
        )
    }

    pub(crate) fn layers(self) -> u32 {
        if self == Self::Classic { 2 } else { 1 }
    }
}

// The global bin grid can be finer than the 8 px surface directory.
// Only the packed Standard trial opts in. The scan reads buffer lengths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterTiles {
    Eight,
    Reject,
    AuditReject,
    Four,
    FourShort,
    Local,
    Reuse,
    ByWidth,
    ByLength,
}

impl RasterTiles {
    // Local trials differ only at shading. All upstream buffers,
    // occupancy tests and reference counts retain the 8 px layout.
    pub(crate) fn bins(self) -> Self {
        match self {
            Self::Reject
            | Self::AuditReject
            | Self::Local
            | Self::Reuse
            | Self::ByWidth
            | Self::ByLength => Self::Eight,
            other => other,
        }
    }

    pub fn entry(self) -> &'static str {
        match self {
            Self::Eight | Self::Reject | Self::AuditReject => "shade_candidates",
            Self::Four | Self::FourShort => "shade_quadrant",
            Self::Local | Self::Reuse | Self::ByWidth | Self::ByLength => "shade_local",
        }
    }

    pub fn flags(self, flags: &str) -> String {
        let extra = match self {
            Self::Eight => "",
            Self::Reject => ",DEPTH_REJECT",
            Self::AuditReject => ",DEPTH_REJECT,AUDIT_REJECT",
            Self::Four => ",FOUR_PX",
            Self::FourShort => ",FOUR_PX,SHORT_GROUP",
            Self::Local => ",LOCAL_TILE",
            Self::Reuse => ",LOCAL_TILE,REUSE",
            Self::ByWidth => ",LOCAL_TILE,BY_WIDTH",
            Self::ByLength => ",LOCAL_TILE,BY_LENGTH",
        };
        format!("{flags}{extra}")
    }
}

pub struct Layout {
    pub raster: RasterTiles,
    pub style: Style,
    pub size: UVec2,
    pub regions: Vec<Region>,
    pub buffers: [u64; 6],
    pub winners: u64,
    pub bins: UVec3,
    pub shade: UVec3,
}

impl Layout {
    // Keep the surface directory at 8 px. Only the count, scan and
    // scatter buffers are indexed on the finer grid.
    pub fn subdivide(&mut self, raster: RasterTiles, ids: u32, limit: u32, binding: u64) {
        assert_eq!(self.raster, RasterTiles::Eight);
        assert_ne!(raster.bins(), RasterTiles::Eight);
        let [records, cursors, ..] = self.buffers;
        // Each 4-byte parent cursor becomes four child cursors.
        let tiles = u32::try_from(cursors).unwrap();
        assert!(self.shade.truncate().max_element() <= limit / 2);
        assert!(tiles.div_ceil(BLOCK) <= limit);
        self.buffers = budget(
            tiles,
            u32::try_from(records / RECORD).unwrap(),
            ids,
            binding,
        )
        .expect("4 px bin allocation exceeds binding limit");
        self.raster = raster;
    }

    pub fn new(size: UVec2, requests: &[Request], ids: u32, limits: &Limits) -> Result<Self, Stop> {
        Self::for_style(size, requests, ids, limits, Style::Classic)
    }

    pub fn for_style(
        size: UVec2,
        requests: &[Request],
        ids: u32,
        limits: &Limits,
        style: Style,
    ) -> Result<Self, Stop> {
        let layers = style.layers();
        let actors = u32::try_from(requests.len()).map_err(|_| Stop::Overflow)?;
        let samples = u64::from(size.x) * u64::from(size.y);
        if size.min_element() == 0
            || size.max_element() > limits.dimension
            || size.max_element() > u32::MAX / 256
            || samples > u64::from(u32::MAX) / SAMPLES
        {
            return Err(Stop::View);
        }
        if actors == 0 || actors > limits.groups / 4 {
            return Err(Stop::Dispatch);
        }
        if samples * 16 > limits.binding
            || u64::from(actors) * size_of::<Region>() as u64 > limits.binding
        {
            return Err(Stop::Binding);
        }
        let mut regions = Vec::with_capacity(requests.len());
        let mut ranks = 0;
        let mut tiles = 0u32;
        let mut blocks = 0u32;
        let mut widest = 0;
        let mut extent = UVec2::ZERO;
        let mut seen = std::collections::HashSet::new();
        for request in requests {
            let rect = request.pixels;
            if rect.min.cmpge(rect.max).any()
                || rect.max.cmpgt(size).any()
                || request.points == 0
                || !seen.insert(request.actor)
            {
                return Err(Stop::View);
            }
            let origin = rect.min / SIDE;
            let span = request.tile_span();
            let end = end_rank(ranks, request.points, layers).ok_or(Stop::Overflow)?;
            if end > layers * PAGE_POINTS {
                return Err(Stop::Budget);
            }
            regions.push(Region {
                origin,
                extent: span,
                base: tiles,
                first: ranks,
                count: request.points,
                actor: request.actor,
            });
            tiles = tiles
                .checked_add(span.x.checked_mul(span.y).ok_or(Stop::Overflow)?)
                .ok_or(Stop::Overflow)?;
            if style.compact() {
                // At most one entry per 2 x 2 tiles (round each axis up).
                // The indirect dispatch consumes the entire list along X.
                blocks += span.x.div_ceil(2) * span.y.div_ceil(2);
                if blocks > limits.groups {
                    return Err(Stop::Dispatch);
                }
            }
            extent = extent.max(span);
            widest = widest.max(end - ranks);
            ranks = end;
        }
        let bins = UVec3::new(widest.div_ceil(THREADS), actors, 1);
        let shade = extent.extend(actors * 4);
        if bins.max_element() > limits.groups
            || shade.max_element() > limits.groups
            || tiles.div_ceil(BLOCK) > limits.groups
        {
            return Err(Stop::Dispatch);
        }
        let buffers = budget(tiles, ranks, ids, limits.binding).ok_or(Stop::Binding)?;
        let winners = u64::from(tiles) * TILE_BYTES;
        if winners > limits.binding || winners / 8 > u64::from(u32::MAX) {
            return Err(Stop::Binding);
        }
        Ok(Self {
            raster: RasterTiles::Eight,
            style,
            size,
            regions,
            buffers,
            winners,
            bins,
            shade,
        })
    }
}

// One live page only. Reserve every ID for the worst legal footprint,
// even when this particular pose uses far fewer. Recheck before every
// upload. A larger fixture needs a separate multi-page lifetime model.
pub(crate) fn single_page_bytes(
    size: UVec2,
    requests: &[Request],
    source: u64,
    poses: u64,
    ceiling: u64,
) -> Result<(u64, u64), Stop> {
    let limits = LIMITS;
    let points = requests
        .iter()
        .try_fold(0u32, |n, r| n.checked_add(r.points).ok_or(Stop::Overflow))?;
    if points > PAGE_POINTS {
        return Err(Stop::Budget);
    }
    let layout = Layout::new(size, requests, points * 2 * 4, &limits)?;
    let actors = u64::try_from(requests.len()).map_err(|_| Stop::Overflow)?;
    let jobs = actors * 16;
    let draws = actors * size_of::<Draw>() as u64;
    let directory = actors * size_of::<Region>() as u64;
    let view = u64::from(size.element_product()) * 16;
    let centres = u64::from(points) * 16;
    let params = size_of::<Draw>() as u64;
    // Live sources and changing pose, job, directory and projection uploads
    // must fit the existing 32 MiB transfer allowance without extra staging.
    let upload = [source, poses, jobs, draws, directory, params]
        .into_iter()
        .try_fold(0u64, |n, bytes| n.checked_add(bytes).ok_or(Stop::Overflow))?;
    if upload > 32 * MIB {
        return Err(Stop::Budget);
    }
    let total = layout
        .buffers
        .into_iter()
        .chain([upload, centres, view, view, layout.winners, 64 * MIB])
        .try_fold(0u64, |n, bytes| n.checked_add(bytes).ok_or(Stop::Overflow))?;
    if total > ceiling {
        return Err(Stop::Budget);
    }
    Ok((layout.winners / TILE_BYTES, total))
}

// Admission for full-view bins without an actor surface allocation.
pub fn bin_sizes(size: UVec2, points: u32, limits: &wgpu::Limits) -> Option<[u64; 6]> {
    let span = size.map(|n| n.div_ceil(SIDE));
    let tiles = span.x.checked_mul(span.y)?;
    let groups = limits.max_compute_workgroups_per_dimension;
    if tiles.div_ceil(BLOCK).max(points.div_ceil(THREADS)) > groups {
        return None;
    }
    budget(
        tiles,
        points,
        points.checked_mul(64)?,
        limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size),
    )
}
