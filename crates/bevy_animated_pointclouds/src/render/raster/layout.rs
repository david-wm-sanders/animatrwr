//! Budget fine, regional and global lists before allocating the camera pass.
use super::{VoxelRasterIssue as Issue, pipelines::Slot};
use bevy::{
    prelude::*,
    render::render_resource::{BufferId, WgpuLimits},
};
use std::collections::HashSet;

pub(super) const CHUNK: u32 = 2048;
// Each point selects one tier in atlas.wesl. Both fine and regional
// lists cap its references at 64, so the same u32 prefix bound applies.
pub(super) const MAX_REFERENCES: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    pub regional_bins: u32,
    pub ids: u32,
    pub tiles: UVec2,
    pub points: u32,
    pub actors: u32,
    pub jobs: u32,
    pub ranges: u32,
    pub blocks: u32,
    pub group_limit: u32,
    pub skin_groups: UVec3,
    pub projection_groups: UVec3,
    pub bin_groups: UVec3,
}

// Use the fewest rows, then balance their width to minimise padded groups.
// Logical counts still determine buffer lengths and shader bounds.
pub(super) fn linear_dispatch(groups: u32, limit: u32) -> Result<UVec3, Issue> {
    if groups == 0 || limit == 0 {
        return Err(Issue::Dispatch);
    }
    let rows = groups.div_ceil(limit);
    if rows > limit {
        return Err(Issue::Dispatch);
    }
    Ok(UVec3::new(groups.div_ceil(rows), rows, 1))
}

impl Layout {
    #[cfg(test)]
    pub fn new(size: UVec2, counts: &[u32], limits: &WgpuLimits) -> Result<Self, Issue> {
        Self::for_route(size, counts, limits, super::pipelines::REGIONAL_64)
    }

    pub fn for_route(
        size: UVec2,
        counts: &[u32],
        limits: &WgpuLimits,
        flags: &[&str],
    ) -> Result<Self, Issue> {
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
        #[cfg(test)]
        if flags.contains(&"FINE128") && points > u32::MAX / 128 {
            return Err(Issue::Extent);
        }
        // One region spans 8 x 8 fine tiles, including partial edge regions.
        let regional_bins = if flags.contains(&"REGIONAL") {
            tiles.map(|n| n.div_ceil(8)).element_product()
        } else {
            0
        };
        let blocks = (tiles.element_product() + regional_bins + 1).div_ceil(256);

        let limit = limits.max_compute_workgroups_per_dimension;
        if tiles.max_element().max(blocks).max(4) > limit {
            return Err(Issue::Dispatch);
        }
        Ok(Self {
            regional_bins,
            ids: points * MAX_REFERENCES,
            tiles,
            points,
            actors,
            jobs,
            ranges,
            blocks,
            group_limit: limit,
            skin_groups: linear_dispatch(jobs, limit)?,
            projection_groups: linear_dispatch(ranges, limit)?,
            // Count and scatter traverse the dense ranks across all actors.
            bin_groups: linear_dispatch(points.div_ceil(128), limit)?,
        })
    }

    pub fn buffers(self, size: UVec2) -> [(Slot, u64); 20] {
        use Slot::{
            Centres, ContourRect, Cursors, Headers, Ids, Jobs, Output, Paint, Ranges, Raw, Records,
            Rect, Region, Scene, ShadeRect, Sources, Status, Sums, Table,
        };
        let n = u64::from(self.points);
        let tiles = u64::from(self.tiles.element_product());
        let bins = tiles + u64::from(self.regional_bins) + 1;
        let plane = u64::from(size.element_product()) * 16;
        [
            (Rect, 16),
            (Slot::Opacity, 4),
            (ContourRect, 32),
            (ShadeRect, 16),
            (Region, 32),
            (Paint, u64::from(self.actors) * 20),
            (Table, u64::from(self.actors) * 208),
            (Ranges, u64::from(self.ranges) * 8),
            (Sources, n * 8),
            (Jobs, u64::from(self.jobs) * 16),
            (Centres, if self.jobs == 0 { 0 } else { n * 16 }),
            (Records, n * 24),
            (Cursors, bins * 4),
            (Headers, bins * 8),
            (Sums, u64::from(self.blocks) * 4),
            (Status, 4),
            (Ids, u64::from(self.ids) * 4),
            (Scene, plane),
            (Raw, tiles * 2048),
            (Output, tiles * 2048),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Pages<T> {
    pub points: T,
    pub poses: Option<T>,
}

impl<T> From<[T; 2]> for Pages<T> {
    fn from([points, poses]: [T; 2]) -> Self {
        Self {
            points,
            poses: Some(poses),
        }
    }
}

impl<T> Pages<T> {
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Pages<U> {
        Pages {
            points: f(self.points),
            poses: self.poses.map(f),
        }
    }
    fn iter(&self) -> impl Iterator<Item = &T> {
        std::iter::once(&self.points).chain(self.poses.iter())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reservation {
    pub layout: Layout,
    pub size: UVec2,
    pub target: UVec2,
    pub inputs: Pages<(BufferId, u64)>,
    pub(super) private: u64,
}

impl Reservation {
    #[cfg(test)]
    pub fn estimate(
        rect: UVec4,
        target: UVec2,
        counts: &[u32],
        inputs: [(BufferId, u64); 2],
        limits: &WgpuLimits,
    ) -> Result<Self, Issue> {
        Self::with_layout(
            rect,
            target,
            Layout::new(rect.zw(), counts, limits)?,
            inputs,
            limits,
        )
    }

    pub fn with_layout(
        rect: UVec4,
        target: UVec2,
        layout: Layout,
        inputs: impl Into<Pages<(BufferId, u64)>>,
        limits: &WgpuLimits,
    ) -> Result<Self, Issue> {
        let inputs = inputs.into();
        let size = rect.zw();
        if target.max_element() > limits.max_texture_dimension_2d
            || size.cmpgt(target).any()
            || rect.xy().cmpgt(target - size).any()
        {
            return Err(Issue::Extent);
        }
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

    pub fn validate_inputs(&self, limits: &WgpuLimits) -> Result<(), Issue> {
        let limit = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        if self.inputs.iter().any(|(_, bytes)| *bytes > limit) {
            return Err(Issue::Binding);
        }
        Ok(())
    }

    // Pass zero owns the camera attachments and the three screen planes.
    // Later passes overwrite the planes after presentation or the atlas copy.
    pub fn follower(mut self) -> Self {
        self.private -= u64::from(self.target.element_product()) * 68;
        for (slot, bytes) in self.layout.buffers(self.size) {
            if slot.shared_plane() {
                self.private -= bytes;
            }
        }
        self
    }

    pub fn same_scratch(self, mut previous: Self) -> bool {
        previous.layout.ids = self.layout.ids;
        previous.layout == self.layout
            && previous.size == self.size
            && previous.target == self.target
            && previous.inputs == self.inputs
    }

    // Old reservations are already charged. Only count newly allocated
    // storage when replacing IDs or carrying the pool into a new layout.
    fn additional(mut self, old: Option<Self>, adaptive: bool) -> Self {
        if let Some(previous) = old {
            let bytes = u64::from(self.layout.ids) * 4;
            let same_ids = previous.layout.ids == self.layout.ids;
            if self.same_scratch(previous) {
                self.private = if same_ids {
                    0
                } else {
                    bytes + super::capacity::FEEDBACK_BYTES
                };
            } else if adaptive && same_ids {
                self.private -= bytes + super::capacity::FEEDBACK_BYTES;
            }
        }
        self
    }

    pub fn with_feedback(mut self) -> Self {
        self.private += super::capacity::FEEDBACK_BYTES;
        self
    }

    pub fn admit(
        self,
        old: Option<Self>,
        adaptive: bool,
        held: &[Self],
        budget: u64,
    ) -> Result<Self, Issue> {
        let extra = self.additional(old, adaptive);
        charge(held.iter().copied().chain([extra]), budget)?;
        Ok(extra)
    }
}

pub(super) fn charge(views: impl Iterator<Item = Reservation>, limit: u64) -> Result<u64, Issue> {
    let mut seen = HashSet::new();
    let mut sum = 0_u64;
    for view in views {
        sum = sum.checked_add(view.private).ok_or(Issue::Budget)?;
        for &(id, bytes) in view.inputs.iter() {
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
    fn regional_directory_covers_edge_tiles_without_growing_the_id_pool() {
        let limits = WgpuLimits::default();
        for (size, regions) in [
            (UVec2::splat(64), 1),
            (UVec2::splat(65), 4),
            (UVec2::new(1920, 1080), 510),
            (UVec2::new(2560, 1440), 920),
        ] {
            let layout = Layout::new(size, &[1923], &limits).unwrap();
            let bins = layout.tiles.element_product() + regions + 1;
            assert_eq!(layout.regional_bins, regions);
            assert_eq!(layout.blocks, bins.div_ceil(256));
            assert_eq!(layout.ids, 1923 * 64);
            for (slot, bytes) in layout.buffers(size) {
                match slot {
                    Slot::Headers => assert_eq!(bytes, u64::from(bins) * 8),
                    Slot::Cursors => assert_eq!(bytes, u64::from(bins) * 4),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn linear_dispatch_keeps_one_row_until_the_limit() {
        for groups in [65_534, 65_535] {
            assert_eq!(
                linear_dispatch(groups, 65_535),
                Ok(UVec3::new(groups, 1, 1))
            );
        }
        assert_eq!(
            linear_dispatch(65_536, 65_535),
            Ok(UVec3::new(32_768, 2, 1))
        );
        assert_eq!(
            linear_dispatch(65_537, 65_535),
            Ok(UVec3::new(32_769, 2, 1))
        );
        assert_eq!(linear_dispatch(25, 5), Ok(UVec3::new(5, 5, 1)));
        assert_eq!(linear_dispatch(26, 5), Err(Issue::Dispatch));
        assert_eq!(linear_dispatch(1, 0), Err(Issue::Dispatch));
    }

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
        let split = Layout::new(size, &counts, &limits).unwrap();
        assert_eq!(split.skin_groups, UVec3::new(5, 1, 1));
        assert_eq!(split.projection_groups, UVec3::new(11, 2, 1));
        assert_eq!(split.bin_groups, UVec3::new(19, 1, 1));
        assert!(layout.buffers(size) == split.buffers(size));
        limits.max_compute_workgroups_per_dimension = 4;
        assert_eq!(Layout::new(size, &counts, &limits), Err(Issue::Dispatch));
    }
    #[test]
    fn stage_eight_scale_is_checked_before_allocating_tile_lists() {
        let size = UVec2::new(1920, 1080);
        let limits = WgpuLimits {
            max_compute_workgroups_per_dimension: 65_535,
            max_buffer_size: 4 << 30,
            max_storage_buffer_binding_size: 2 << 30,
            ..default()
        };
        let pages = [(BufferId::new(), 80_000_000), (BufferId::new(), 5_440_000)];
        let rect = UVec4::new(0, 0, size.x, size.y);
        for (actors, points, ranges) in [(50, 200_000, 78_150), (5000, 2000, 80_000)] {
            let counts = vec![points; actors];
            let smaller = Layout::new(size, &counts[..actors / 10], &limits).unwrap();
            assert_eq!(smaller.points, 1_000_000);
            assert_eq!(smaller.ranges * 10, ranges);
            let layout = Layout::new(size, &counts, &limits).unwrap();
            assert_eq!(layout.projection_groups, UVec3::new(ranges / 2, 2, 1));
            assert_eq!(layout.bin_groups, UVec3::new(39_063, 2, 1));
            assert_eq!(layout.skin_groups.y, 1);
            // Dispatch fits, but the worst-case ID list still needs 2.56 GB.
            let estimate = |limits| Reservation::estimate(rect, size, &counts, pages, limits);
            assert_eq!(estimate(&limits), Err(Issue::Binding));
            let wide = WgpuLimits {
                max_storage_buffer_binding_size: 4 << 30,
                ..limits.clone()
            };
            let view = estimate(&wide).unwrap();
            assert_eq!(charge([view].into_iter(), 2 << 30), Err(Issue::Budget));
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
