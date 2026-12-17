//! Experimentally skin the visible union once before all cameras draw.
mod dispatch;
use super::{BillboardBuffers, characters};
use bevy::{
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderSystems,
        render_resource::{Buffer, BufferDescriptor, BufferUsages, DownlevelFlags, WgpuLimits},
        renderer::{RenderAdapter, RenderDevice, RenderGraph, RenderGraphSystems},
    },
};
use core::ops::Range;
pub(super) use dispatch::{
    DrawState, Pipelines,
    groups::{DrawGroups, DrawKey},
};

const CENTRE_BYTES: u64 = size_of::<Vec4>() as u64;

pub(super) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<SkinningScratch>()
        .init_gpu_resource::<Pipelines>()
        .init_gpu_resource::<dispatch::Prepared>()
        .init_gpu_resource::<DrawGroups>()
        .add_systems(
            Render,
            (prepare, dispatch::run)
                .chain()
                .after(characters::prepare)
                .after(super::bindings::prepare)
                .in_set(RenderSystems::PrepareBindGroups),
        );
    // The compute-only control pays no grouping or argument upload cost.
    if cfg!(feature = "experimental-multi-draw") {
        app.add_systems(
            RenderGraph,
            (dispatch::groups::prepare, dispatch::groups::upload)
                .chain()
                .in_set(RenderGraphSystems::Begin),
        );
    }
}

fn centre_limit(limits: &WgpuLimits, compute: bool) -> u32 {
    // Vertex stage uses characters, points, centres, offsets and Bevy visibility.
    if !compute
        || limits.max_compute_workgroup_size_x < 128
        || limits.max_compute_invocations_per_workgroup < 128
        || limits.max_compute_workgroups_per_dimension == 0
        || limits.max_storage_buffers_per_shader_stage < 5
    {
        return 0;
    }
    let bytes = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size);
    u32::try_from(bytes / CENTRE_BYTES).unwrap_or(u32::MAX)
}

#[derive(Resource)]
struct SkinningScratch {
    limit: u32,
    // Indexed by character slot, never by pose slot or pooled point offset.
    // Empty ranges include culled characters and holes in the character table.
    ranges: Vec<Range<u32>>,
    buffer: Option<Buffer>,
}

fn device_limit(world: &World) -> u32 {
    let limits = world.resource::<RenderDevice>().limits();
    let compute = world
        .resource::<RenderAdapter>()
        .get_downlevel_capabilities()
        .flags
        .contains(DownlevelFlags::COMPUTE_SHADERS);
    centre_limit(&limits, compute)
}

impl FromWorld for SkinningScratch {
    fn from_world(world: &mut World) -> Self {
        let limits = world.resource::<RenderDevice>().limits();
        let limit = device_limit(world);
        info!(
            "Voxel skinning storage_buffers={} max_binding_bytes={} max_buffer_bytes={} workgroup_x={} invocations={} groups_per_dimension={} max_centres={limit}",
            limits.max_storage_buffers_per_shader_stage,
            limits.max_storage_buffer_binding_size,
            limits.max_buffer_size,
            limits.max_compute_workgroup_size_x,
            limits.max_compute_invocations_per_workgroup,
            limits.max_compute_workgroups_per_dimension,
        );
        Self {
            limit,
            ranges: Vec::new(),
            buffer: None,
        }
    }
}

// Collect counts first so extraction order and the number of cameras cannot
// change offsets. Each frame owns a fresh mapping even if the buffer survives.
fn map_ranges(
    ranges: &mut Vec<Range<u32>>,
    visible: impl Iterator<Item = (u32, usize)>,
    limit: u32,
) -> Option<u32> {
    ranges.clear();
    for (slot, count) in visible {
        if count == 0 {
            continue;
        }
        let slot = slot as usize;
        if slot >= ranges.len() {
            ranges.resize(slot + 1, 0..0);
        }
        ranges[slot] = 0..u32::try_from(count).ok()?;
    }
    let mut total = 0u32;
    for range in ranges {
        let count = range.end;
        if count > 0 {
            let start = total;
            total = total.checked_add(count)?;
            if total > limit {
                return None;
            }
            *range = start..total;
        }
    }
    Some(total)
}

impl SkinningScratch {
    fn update(&mut self, device: &RenderDevice, visible: impl Iterator<Item = (u32, usize)>) {
        if self.limit == 0 {
            return;
        }
        let Some(required) = map_ranges(&mut self.ranges, visible, self.limit) else {
            // An oversized union must never expose a partially mapped frame.
            self.ranges.clear();
            warn_once!("Voxel skinning scratch exceeds device capacity, retaining vertex skinning");
            return;
        };
        let capacity = self.buffer.as_ref().map_or(0, |b| b.size() / CENTRE_BYTES);
        if u64::from(required) <= capacity {
            return;
        }
        // Fit the first grid exactly. Leave headroom on subsequent growth.
        let next = u64::from(required)
            .max(capacity + capacity / 2)
            .min(u64::from(self.limit));
        let mut usage = BufferUsages::STORAGE;
        if cfg!(test) {
            usage |= BufferUsages::COPY_SRC;
        }
        self.buffer = Some(device.create_buffer(&BufferDescriptor {
            label: Some("voxel posed centres"),
            size: next * CENTRE_BYTES,
            usage,
            mapped_at_creation: false,
        }));
        debug!("Voxel skinning scratch required={required} capacity={next} previous={capacity}");
    }
}

fn prepare(
    mut scratch: ResMut<SkinningScratch>,
    device: Res<RenderDevice>,
    table: Res<characters::CharacterTable>,
    draws: Query<(Entity, &BillboardBuffers)>,
) {
    // extract_billboards inserts buffers only for valid, globally visible
    // render entities. The persistent character table also contains hidden rows.
    scratch.update(
        &device,
        draws.iter().filter_map(|(entity, buffers)| {
            let (slot, _) = table.row(entity)?;
            Some((slot, buffers.points.point_count()))
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::{
        PointPool,
        tests::{new_device, point},
    };
    use bevy::{
        ecs::system::RunSystemOnce,
        render::{init_gpu_resource, storage::ShaderBuffer},
    };

    #[test]
    fn limits_require_compute_storage_and_a_complete_centre() {
        let mut limits = WgpuLimits {
            max_storage_buffer_binding_size: 47,
            max_buffer_size: 80,
            ..default()
        };
        assert_eq!(CENTRE_BYTES, 16);
        assert_eq!(centre_limit(&limits, true), 2);
        assert_eq!(centre_limit(&limits, false), 0);
        limits.max_buffer_size = 15;
        assert_eq!(centre_limit(&limits, true), 0);
        limits.max_buffer_size = 31;
        assert_eq!(centre_limit(&limits, true), 1);
        limits.max_storage_buffers_per_shader_stage = 4;
        assert_eq!(centre_limit(&limits, true), 0);
        limits.max_storage_buffers_per_shader_stage = 5;
        limits.max_compute_invocations_per_workgroup = 0;
        assert_eq!(centre_limit(&limits, true), 0);
    }

    #[test]
    fn ranges_follow_visible_slots_across_views_holes_and_reuse() {
        let mut ranges = vec![];
        let views = [(3, 2), (1, 5), (0, 0), (1, 5), (4, 3)];
        assert_eq!(map_ranges(&mut ranges, views.into_iter(), 10), Some(10));
        assert_eq!(ranges, [0..0, 0..5, 0..0, 5..7, 7..10]);
        assert_eq!(
            map_ranges(&mut ranges, views.into_iter().rev(), 10),
            Some(10)
        );
        assert_eq!(ranges, [0..0, 0..5, 0..0, 5..7, 7..10]);
        assert_eq!(map_ranges(&mut ranges, [(1, 2)].into_iter(), 10), Some(2));
        assert_eq!(ranges, [0..0, 0..2]);
        assert_eq!(map_ranges(&mut ranges, [(4, 0)].into_iter(), 10), Some(0));
        assert!(ranges.is_empty());
        assert_eq!(map_ranges(&mut ranges, views.into_iter(), 9), None);
        let overflow = [(0, u32::MAX as usize), (1, 1)];
        assert_eq!(
            map_ranges(&mut ranges, overflow.into_iter(), u32::MAX),
            None
        );
    }

    #[test]
    #[ignore = "requires compute and a storage binding large enough for 562,443 centres"]
    fn gpu_scratch_separates_shared_models_and_replaces_buffers() {
        let gpu = new_device();
        let device = &gpu.0;
        let mut world = World::new();
        world.insert_resource(device.clone());
        world.insert_resource(gpu.3.clone());
        init_gpu_resource::<SkinningScratch>(&mut world);
        let mut scratch = world.resource_mut::<SkinningScratch>();
        let limits = device.limits();
        eprintln!(
            "{:?} {:?} max_centres={} {limits:?}",
            gpu.2.name, gpu.2.backend, scratch.limit
        );
        assert!(scratch.limit >= 562_443);
        scratch.update(device, std::iter::empty());
        assert!(scratch.buffer.is_none());
        scratch.update(device, [(0, 562_442)].into_iter());
        let first = scratch.buffer.clone().unwrap();
        assert_eq!(first.size(), 562_442 * CENTRE_BYTES);
        assert!(first.usage().contains(BufferUsages::STORAGE));
        scratch.update(device, [(0, 42)].into_iter());
        assert_eq!(scratch.buffer.as_ref().unwrap().id(), first.id());

        // Force growth right up to a non-power-of-two device limit.
        scratch.limit = 562_443;
        scratch.update(device, [(0, 562_442), (1, 1)].into_iter());
        let grown = scratch.buffer.clone().unwrap();
        assert_ne!(grown.id(), first.id());
        assert_eq!(grown.size(), 562_443 * CENTRE_BYTES);
        scratch.update(device, [(0, 562_442), (1, 2)].into_iter());
        assert!(scratch.ranges.is_empty());
        assert_eq!(scratch.buffer.as_ref().unwrap().id(), grown.id());

        // Simulate render startup after device loss, then prepare the same
        // immutable allocation in two visible characters and one hidden row.
        init_gpu_resource::<SkinningScratch>(&mut world);
        assert!(world.resource::<SkinningScratch>().buffer.is_none());
        let mut assets = Assets::default();
        let points = PointPool::default()
            .allocate(&[point(0); 3], &mut assets)
            .unwrap();
        let mut table = characters::CharacterTable::default();
        for _ in 0..2 {
            let entity = world
                .spawn(BillboardBuffers {
                    points: points.clone(),
                    poses: assets.add(ShaderBuffer::from(vec![
                        [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
                    ])),
                })
                .id();
            table.request(entity, default());
        }
        table.request(world.spawn_empty().id(), default());
        table.sync(3);
        world.insert_resource(table);
        world.run_system_once(prepare).unwrap();
        let scratch = world.resource::<SkinningScratch>();
        assert_eq!(scratch.buffer.as_ref().unwrap().size(), 6 * CENTRE_BYTES);
        let used: Vec<_> = scratch
            .ranges
            .iter()
            .filter(|r| r.start != r.end)
            .cloned()
            .collect();
        assert_eq!(used, [0..3, 3..6]);
    }
}
