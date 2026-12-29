//! CPU references for the independent surface and visible-draw controls.
//! The GPU harness depends on these checks' data layouts and ordering rules.
pub mod admission;
pub mod cases;
pub mod coverage;
pub mod gather;
pub mod output;
pub mod shaders;
pub mod sparse;
pub mod tiles;

use super::readback::Sample;
use crate::render::test_support::surface::DepthOwner;
use bevy::{prelude::*, render::render_resource::WgpuLimits};

// Reverse Z. At equal depth the later instance wins, matching a fixed draw
// order with GreaterEqual. The wall is opaque, so output alpha is always one.
pub fn composite(mut winners: [(Sample, Vec4); 2], wall: f32) -> Vec3 {
    if winners[0].0.depth > winners[1].0.depth {
        winners.swap(0, 1);
    }
    let mut rgb = Vec3::Y;
    for (sample, rgba) in winners {
        if sample.owner != 0 && sample.depth >= wall {
            rgb = rgba.truncate() * rgba.w + rgb * (1. - rgba.w);
        }
    }
    rgb
}

#[test]
fn ordering_and_opacity_are_independent_at_each_sample() {
    let red = |depth, alpha| (Sample { owner: 1, depth }, Vec4::new(1., 0., 0., alpha));
    let blue = (
        Sample {
            owner: 1,
            depth: 0.5,
        },
        Vec4::new(0., 0., 1., 0.5),
    );
    let lanes = [0.75, 0.25, 0.5, 0.75].map(|z| composite([red(z, 0.5), blue], 0.1));
    assert_eq!(lanes[0], Vec3::new(0.5, 0.25, 0.25));
    assert_eq!(lanes[1], Vec3::new(0.25, 0.25, 0.5));
    assert_eq!(lanes[2], lanes[1]);
    assert_eq!(
        lanes.into_iter().sum::<Vec3>() / 4.,
        Vec3::new(0.375, 0.25, 0.375)
    );
    assert_eq!(
        composite([red(0.75, 0.), blue], 0.1),
        Vec3::new(0., 0.5, 0.5)
    );
    assert_eq!(composite([red(0.75, 1.), blue], 0.75), Vec3::X);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinnerFormat {
    Shaded,
    DepthOwner,
}

impl WinnerFormat {
    pub const fn stride(self) -> u64 {
        match self {
            Self::Shaded => size_of::<[u32; 4]>() as u64,
            Self::DepthOwner => size_of::<DepthOwner>() as u64,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub screen: URect,
    pub origin: UVec2,
}

impl Region {
    pub fn words(self) -> [u32; 8] {
        let URect { min, max } = self.screen;
        [
            min.x,
            min.y,
            max.x,
            max.y,
            self.origin.x,
            self.origin.y,
            0,
            0,
        ]
    }
}

// Both possible arrangements are cheap to evaluate for this two-instance
// experiment. Reject an overfull page as a unit and keep the dense pair.
pub fn pack_pair(rects: [URect; 2], limit: u32) -> Option<(UVec2, [Region; 2])> {
    let [a, b] = rects.map(|r| r.size());
    if a.min_element() == 0 || b.min_element() == 0 {
        return None;
    }
    [UVec2::new(a.x, 0), UVec2::new(0, a.y)]
        .into_iter()
        .filter_map(|offset| {
            let size = a.max(offset.checked_add(b)?);
            (size.max_element() <= limit).then_some((size, offset))
        })
        .min_by_key(|(size, _)| u64::from(size.x) * u64::from(size.y))
        .map(|(size, offset)| {
            (
                size,
                [
                    Region {
                        screen: rects[0],
                        origin: UVec2::ZERO,
                    },
                    Region {
                        screen: rects[1],
                        origin: offset,
                    },
                ],
            )
        })
}

#[test]
fn layout_checks_both_axes_and_refuses_partial_overflow() {
    let wide = URect::new(4, 3, 15, 8);
    let tall = URect::new(0, 0, 5, 11);
    assert_eq!(pack_pair([wide; 2], 11).unwrap().0, UVec2::new(11, 10));
    assert_eq!(pack_pair([tall; 2], 11).unwrap().0, UVec2::new(10, 11));
    assert!(pack_pair([wide, tall], 15).is_none());
    assert!(pack_pair([URect::default(), tall], 16).is_none());
    assert!(pack_pair([URect::new(0, 0, u32::MAX, u32::MAX); 2], u32::MAX).is_none());
}

// Even an integer viewport shift changed sample coverage on the distant grid.
// Share one screen-aligned page between disjoint rectangles. The original
// draw index determines the scratch address and tie order on every page.
pub struct Layout {
    pub format: WinnerFormat,
    pub size: UVec2,
    pub pages: Vec<Vec<usize>>,
    pub regions: Vec<Region>,
    pub words: Vec<[u32; 8]>,
    pub bytes: u64,
}

impl Layout {
    // Both storage paths need every rectangle, at least one batched job,
    // and a full-screen 8x8 dispatch with one Z group per sample. A failed
    // candidate bin can use a full scan, but that still reads all rectangles.
    pub fn fits(&self, limits: &WgpuLimits) -> bool {
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let groups = self.size.max_element().div_ceil(8).max(4);
        self.size.max_element() <= limits.max_texture_dimension_2d
            && groups <= limits.max_compute_workgroups_per_dimension
            && limits.max_compute_workgroup_size_x >= 8
            && limits.max_compute_workgroup_size_y >= 8
            && limits.max_compute_invocations_per_workgroup >= 64
            && size_of::<gather::Job>() as u64 <= binding
            && size_of_val(self.words.as_slice()) as u64 <= binding
    }
}

pub fn pack(rects: impl Iterator<Item = URect>, size: UVec2, max_bytes: u64) -> Option<Layout> {
    pack_for(rects, size, max_bytes, WinnerFormat::Shaded)
}

pub fn pack_for(
    rects: impl Iterator<Item = URect>,
    size: UVec2,
    max_bytes: u64,
    format: WinnerFormat,
) -> Option<Layout> {
    let mut samples = 0u32;
    let mut pages: Vec<Vec<usize>> = Vec::new();
    let mut regions: Vec<Region> = Vec::new();
    let mut words = Vec::new();
    for (i, screen) in rects.enumerate() {
        let extent = screen.size();
        if screen.max.cmpgt(size).any() || extent.min_element() == 0 {
            return None;
        }
        if let Some(page) = pages.iter_mut().find(|page| {
            page.iter()
                .all(|&j| screen.intersect(regions[j].screen).is_empty())
        }) {
            page.push(i);
        } else {
            pages.push(vec![i]);
        }
        let region = Region {
            screen,
            origin: screen.min,
        };
        let mut data = region.words();
        data[6] = samples;
        samples = samples.checked_add(extent.x.checked_mul(extent.y)?.checked_mul(4)?)?;
        words.push(data);
        regions.push(region);
    }
    let bytes = u64::from(samples) * format.stride();
    if bytes == 0 || bytes > max_bytes {
        return None;
    }
    Some(Layout {
        format,
        size,
        pages,
        regions,
        words,
        bytes,
    })
}

#[test]
fn pages_keep_the_original_order_and_check_total_storage() {
    let a = URect::new(0, 0, 8, 8);
    let b = URect::new(8, 0, 16, 8);
    let layout = |limit, bytes| pack([a, a, b, b, a].into_iter(), UVec2::splat(limit), bytes);
    let packed = layout(16, 20480).unwrap();
    assert_eq!(packed.pages, [vec![0, 2], vec![1, 3], vec![4]]);
    assert_eq!(packed.words[4][6], 1024);
    assert!(layout(16, 20479).is_none());
    assert!(layout(7, u64::MAX).is_none());
    assert!(
        pack(
            [URect::new(0, 0, 65536, 65536)].into_iter(),
            UVec2::splat(65536),
            u64::MAX
        )
        .is_none()
    );
}

#[test]
fn compact_records_change_bytes_without_moving_samples() {
    let view = UVec2::new(5, 4);
    let rects = [URect::new(0, 0, 3, 2), URect::new(2, 1, 5, 4)];
    let shaded = pack(rects.into_iter(), view, 960).unwrap();
    let compact = |limit| pack_for(rects.into_iter(), view, limit, WinnerFormat::DepthOwner);
    let packed = compact(480).unwrap();
    assert_eq!(packed.pages, shaded.pages);
    assert_eq!(packed.words, shaded.words);
    assert_eq!(packed.words[1][6], 24);
    assert_eq!(packed.bytes * 2, shaded.bytes);
    assert!(compact(479).is_none());
}

const GROUP: UVec2 = UVec2::splat(8);

pub fn groups(size: UVec2) -> UVec2 {
    UVec2::new(size.x.div_ceil(GROUP.x), size.y.div_ceil(GROUP.y))
}

impl Layout {
    pub fn bounds(&self) -> URect {
        // pack rejects empty layouts. An uncertain projection already
        // contributes a full-view rectangle in Route::try_layout.
        self.regions
            .iter()
            .map(|r| r.screen)
            .reduce(|a, b| a.union(b))
            .unwrap()
    }
}

pub fn footprint(size: UVec2, rect: URect) -> Option<URect> {
    if rect.is_empty() || rect.max.cmpgt(size).any() {
        return None;
    }
    let min = rect.min / GROUP * GROUP;
    let max = (groups(rect.max) * GROUP).min(size);
    (min != UVec2::ZERO || max != size).then(|| URect::from_corners(min, max))
}

#[test]
fn region_covers_partial_groups_and_clips_at_odd_view_edges() {
    let size = UVec2::new(513, 387);
    assert_eq!(
        footprint(size, URect::new(9, 17, 512, 385)),
        Some(URect::new(8, 16, 512, 387))
    );
    assert_eq!(
        footprint(size, URect::new(512, 386, 513, 387)),
        Some(URect::new(512, 384, 513, 387))
    );
    assert_eq!(footprint(size, URect::new(1, 1, 513, 387)), None);
    assert_eq!(footprint(size, URect::new(0, 0, 514, 1)), None);
    assert_eq!(footprint(size, URect::default()), None);
}

// Independent CPU check of the readback contract. Each job supplies the
// point offset within its bound page and a separate posed-centre offset.
#[test]
fn owner_is_local_to_the_draw_even_at_reverse_z_zero() {
    let locate = |hit: DepthOwner, params: [u32; 8]| {
        if hit.depth < 0. {
            return None;
        }
        let item = hit.owner.checked_sub(1)?;
        let local = item >> 1;
        Some((
            params[0].checked_add(local)?,
            params[4].checked_add(local)?,
            item & 1,
        ))
    };
    let params = [12, 0, 0, 0, 80, 0, 0, 0];
    let raw = [0u32, 7, 0, 8, (-1f32).to_bits(), 7, 0, 0];
    let samples: &[DepthOwner] = bytemuck::cast_slice(&raw);
    assert_eq!(samples.len(), 4);
    assert_eq!(locate(samples[0], params), Some((15, 83, 0)));
    assert_eq!(locate(samples[1], params), Some((15, 83, 1)));
    assert_eq!(locate(samples[2], params), None);
    assert_eq!(locate(samples[3], params), None);
    let mut moved = params;
    moved[4] = 96;
    assert_eq!(locate(samples[0], moved), Some((15, 99, 0)));
    moved[0] = u32::MAX;
    assert_eq!(locate(samples[0], moved), None);
}
