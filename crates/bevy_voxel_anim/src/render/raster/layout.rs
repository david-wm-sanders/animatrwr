//! Budget the visible opaque batch before allocation. The extra
//! header is a shared list for footprints spanning more than 64 tiles.
use super::{VoxelRasterIssue as Issue, pipelines::Slot};
use bevy::{
    prelude::*,
    render::render_resource::{BufferId, WgpuLimits},
};
use std::collections::HashSet;

pub(super) const CHUNK: u32 = 2048;
// Matches visit_actor in atlas.wesl. Larger footprints use a single
// entry in the last bin. Even a full list must fit in a u32 prefix sum.
const MAX_REFERENCES: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    pub tiles: UVec2,
    pub points: u32,
    pub actors: u32,
    pub jobs: u32,
    pub ranges: u32,
    pub blocks: u32,
}

impl Layout {
    pub fn new(size: UVec2, counts: &[u32], limits: &WgpuLimits) -> Result<Self, Issue> {
        // Each member starts fresh jobs even for a partly filled final chunk.
        let actors = u32::try_from(counts.len()).map_err(|_| Issue::Extent)?;
        let mut points = 0_u32;
        let mut jobs = 0;
        let mut ranges = 0;
        for &count in counts {
            if count == 0 {
                return Err(Issue::Subject);
            }
            points = points.checked_add(count).ok_or(Issue::Extent)?;
            jobs += count.div_ceil(CHUNK);
            ranges += count.div_ceil(128);
        }
        if points == 0
            || points > u32::MAX / MAX_REFERENCES
            || size.min_element() == 0
            || size.y > u32::from(u16::MAX)
            || size.max_element() > limits.max_texture_dimension_2d.min(u32::MAX / 256)
            || u64::from(size.x) * u64::from(size.y) > u64::from(u32::MAX) / 4
        {
            return Err(Issue::Extent);
        }
        let tiles = size.map(|n| n.div_ceil(8));
        let blocks = (tiles.element_product() + 1).div_ceil(256);

        if tiles.max_element().max(blocks).max(ranges).max(4)
            > limits.max_compute_workgroups_per_dimension
        {
            return Err(Issue::Dispatch);
        }
        Ok(Self {
            tiles,
            points,
            actors,
            jobs,
            ranges,
            blocks,
        })
    }

    pub fn project(&self) -> UVec3 {
        UVec3::new(self.points.div_ceil(128), 1, 1)
    }

    pub fn buffers(self, size: UVec2) -> [(Slot, u64); 20] {
        use Slot::{
            Centres, Cursors, Draw, DrawSize, Headers, Ids, Jobs, Output, Paint, Ranges, Raw,
            Records, Rect, Region, Scene, Sources, Status, Sums, Table,
        };
        let n = u64::from(self.points);
        let tiles = u64::from(self.tiles.element_product());
        let plane = u64::from(size.element_product()) * 16;
        [
            (Rect, 16),
            (Slot::Opacity, 4),
            (DrawSize, 8),
            (Draw, 208),
            (Region, 32),
            (Paint, u64::from(self.actors) * 20),
            (Table, u64::from(self.actors) * 208),
            (Ranges, u64::from(self.ranges) * 8),
            (Sources, n * 8),
            (Jobs, u64::from(self.jobs) * 16),
            (Centres, n * 16),
            (Records, n * 24),
            (Cursors, (tiles + 1) * 4),
            (Headers, (tiles + 1) * 8),
            (Sums, u64::from(self.blocks) * 4),
            (Status, 4),
            (Ids, n * u64::from(MAX_REFERENCES) * 4),
            (Scene, plane),
            (Raw, tiles * 2048),
            (Output, tiles * 2048),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reservation {
    pub layout: Layout,
    pub size: UVec2,
    pub target: UVec2,
    pub inputs: [(BufferId, u64); 2],
    private: u64,
}

impl Reservation {
    pub fn estimate(
        rect: UVec4,
        target: UVec2,
        counts: &[u32],
        inputs: [(BufferId, u64); 2],
        limits: &WgpuLimits,
    ) -> Result<Self, Issue> {
        let size = rect.zw();
        if target.max_element() > limits.max_texture_dimension_2d
            || size.cmpgt(target).any()
            || rect.xy().cmpgt(target - size).any()
        {
            return Err(Issue::Extent);
        }
        let layout = Layout::new(size, counts, limits)?;
        let limit = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        if inputs.iter().any(|(_, bytes)| *bytes > limit) {
            return Err(Issue::Binding);
        }
        // Two resolved colours, 4x RGBA16F, 4x depth and SDR output.
        let camera = (u64::from(target.x) * u64::from(target.y))
            .checked_mul(68)
            .ok_or(Issue::Budget)?;
        let private = layout
            .buffers(size)
            .into_iter()
            .try_fold(camera, |sum, (_, bytes)| {
                if bytes > limit {
                    return Err(Issue::Binding);
                }
                sum.checked_add(bytes).ok_or(Issue::Budget)
            })?;
        Ok(Self {
            layout,
            size,
            target,
            inputs,
            private,
        })
    }
}

pub(super) fn charge(views: impl Iterator<Item = Reservation>, limit: u64) -> Result<u64, Issue> {
    let mut seen = HashSet::new();
    let mut sum = 0_u64;
    for view in views {
        sum = sum.checked_add(view.private).ok_or(Issue::Budget)?;
        for (id, bytes) in view.inputs {
            if seen.insert(id) {
                sum = sum.checked_add(bytes).ok_or(Issue::Budget)?;
            }
        }
        if sum > limit {
            return Err(Issue::Budget);
        }
    }
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_ranges_include_every_partial_job() {
        let mut limits = WgpuLimits::default();
        let size = UVec2::splat(8);
        let counts = [1, 128, 129, 2049];
        let layout = Layout::new(size, &counts, &limits).unwrap();
        assert_eq!(
            (layout.points, layout.actors, layout.jobs, layout.ranges),
            (2307, 4, 5, 21)
        );
        assert_eq!(Layout::new(size, &[1, 0], &limits), Err(Issue::Subject));
        assert_eq!(
            Layout::new(size, &[u32::MAX, 1], &limits),
            Err(Issue::Extent)
        );
        limits.max_compute_workgroups_per_dimension = 20;
        assert_eq!(Layout::new(size, &counts, &limits), Err(Issue::Dispatch));
    }
    #[test]
    fn stage_eight_scale_is_checked_before_allocating_tile_lists() {
        let size = UVec2::new(1920, 1080);
        let limits = WgpuLimits {
            max_compute_workgroups_per_dimension: 65_535,
            ..default()
        };
        for (actors, points, ranges) in [(50, 200_000, 78_150), (5000, 2000, 80_000)] {
            let counts = vec![points; actors];
            let smaller = Layout::new(size, &counts[..actors / 10], &limits).unwrap();
            assert_eq!(smaller.points, 1_000_000);
            assert_eq!(smaller.ranges * 10, ranges);
            assert_eq!(Layout::new(size, &counts, &limits), Err(Issue::Dispatch));
        }
    }
    #[test]
    fn bounded_lists_and_shared_pages() {
        let limits = WgpuLimits {
            max_storage_buffer_binding_size: 1 << 30,
            max_buffer_size: 1 << 30,
            ..default()
        };
        let rect = UVec4::new(16, 8, 3840, 2160);
        let target = UVec2::new(3904, 2176);
        let pages = [(BufferId::new(), 15384), (BufferId::new(), 1088)];
        let a = Reservation::estimate(rect, target, &[1923], pages, &limits).unwrap();
        let peak = charge([a, a].into_iter(), u64::MAX).unwrap();
        assert_eq!(peak, 2 * a.private + 15384 + 1088);
        assert_eq!(charge([a, a].into_iter(), peak - 1), Err(Issue::Budget));
        assert_eq!(charge([a, a].into_iter(), peak), Ok(peak));
        assert!(Reservation::estimate(rect, rect.zw(), &[1923], pages, &limits).is_err());
        let small = WgpuLimits {
            max_storage_buffer_binding_size: 3840 * 2160 * 32 - 1,
            ..limits
        };
        assert_eq!(
            Reservation::estimate(rect, target, &[1923], pages, &small).unwrap_err(),
            Issue::Binding
        );
        let partial = Layout::new(UVec2::new(128, 128), &[1], &small).unwrap();
        assert_eq!(partial.blocks, 2);
    }
}
