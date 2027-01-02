//! Group 3. One immutable binding per pair of resident GPU buffers.
use super::{BillboardBuffers, BillboardPipeline};
use crate::point_buffer::VoxelPoint8;
use bevy::{
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupId, BindGroupLayoutDescriptor,
            BindGroupLayoutEntries, BufferId, BufferUsages, PipelineCache, ShaderStages,
            binding_types::storage_buffer_read_only,
        },
        renderer::RenderDevice,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
};
use bevy_animated_pointclouds::draw::Pose;

pub(super) fn layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "voxel points and poses",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX,
            (
                storage_buffer_read_only::<VoxelPoint8>(false),
                storage_buffer_read_only::<Pose>(false),
            ),
        ),
    )
}

/// Group 3 always requires both pages for this layout, including pose slot zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Voxel8Matrix17Sources {
    points: AssetId<ShaderBuffer>,
    poses: AssetId<ShaderBuffer>,
}
type Buffers = (BufferId, BufferId);

struct Prepared {
    group: BindGroup,
    used: bool,
}

/// Render-world group 3 cache. GPU buffer IDs change when a page or pose table grows.
/// Entries hold GPU groups and IDs. They do not extend asset handle lifetimes.
#[derive(Resource, Default)]
pub struct VoxelBindGroups {
    // Retain groups for temporarily hidden pairs, but only build for visible draws.
    requested: HashMap<Voxel8Matrix17Sources, bool>,
    groups: HashMap<Buffers, Prepared>,
    created: u64,
}

impl VoxelBindGroups {
    /// Number of distinct prepared point page and pose table pairs.
    pub fn len(&self) -> usize {
        self.groups.len()
    }

    /// True when this device has no prepared voxel storage bindings.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Cumulative group creations for this render device.
    pub fn created(&self) -> u64 {
        self.created
    }

    /// Inspect the current group without extending its lifetime.
    pub fn binding_id(&self, points: BufferId, poses: BufferId) -> Option<BindGroupId> {
        self.get(points, poses).map(BindGroup::id)
    }

    pub(super) fn request(&mut self, draw: &BillboardBuffers, visible: bool) {
        *self
            .requested
            .entry(Voxel8Matrix17Sources {
                points: draw.points.id(),
                poses: draw.poses.id(),
            })
            .or_default() |= visible;
    }

    pub(super) fn get(&self, points: BufferId, poses: BufferId) -> Option<&BindGroup> {
        Some(&self.groups.get(&(points, poses))?.group)
    }

    pub(super) fn refresh(
        &mut self,
        assets: &RenderAssets<GpuShaderBuffer>,
        device: &RenderDevice,
        layout: &bevy::render::render_resource::BindGroupLayout,
    ) {
        for (sources, visible) in self.requested.drain() {
            let (Some(points), Some(poses)) =
                (assets.get(sources.points), assets.get(sources.poses))
            else {
                continue;
            };
            let (points, poses) = (&points.buffer, &poses.buffer);
            let key = (points.id(), poses.id());
            if let Some(entry) = self.groups.get_mut(&key) {
                entry.used = true;
                continue;
            }
            if !visible
                || points.size() < size_of::<VoxelPoint8>() as u64
                || poses.size() < size_of::<Pose>() as u64
                || !points.usage().contains(BufferUsages::STORAGE)
                || !poses.usage().contains(BufferUsages::STORAGE)
            {
                continue;
            }
            let group = device.create_bind_group(
                "voxel points and poses",
                layout,
                &BindGroupEntries::sequential((
                    points.as_entire_binding(),
                    poses.as_entire_binding(),
                )),
            );
            self.groups.insert(key, Prepared { group, used: true });
            self.created += 1;
        }
        // Missing, replaced and released buffers lose their groups this frame.
        self.groups
            .retain(|_, entry| std::mem::take(&mut entry.used));
    }
}

pub(super) fn prepare(
    mut groups: ResMut<VoxelBindGroups>,
    assets: Res<RenderAssets<GpuShaderBuffer>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    pipeline: Res<BillboardPipeline>,
) {
    groups.refresh(
        &assets,
        &device,
        &cache.get_bind_group_layout(&pipeline.storage),
    );
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_bindings_follow_live_pairs_across_culling_and_device_replacement() {
    use crate::point_pool::{
        PointPool,
        tests::{new_device, point, prepare as upload},
    };
    let mut pool = PointPool::default();
    pool.configure_renderer(16, 16);
    let mut assets = Assets::default();
    let mut allocate = || pool.allocate(&[point(1)], &mut assets).unwrap();
    let [first, next, spill] = [allocate(), allocate(), allocate()];
    assert_eq!(first.id(), next.id());
    assert_ne!(first.id(), spill.id());
    let mut poses = || {
        assets.add(ShaderBuffer::from(vec![
            [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
        ]))
    };
    let live = BillboardBuffers {
        points: first,
        poses: poses(),
    };
    let adjacent = BillboardBuffers {
        points: next,
        ..live.clone()
    };
    let second = BillboardBuffers {
        points: spill,
        ..live.clone()
    };
    let frozen = BillboardBuffers {
        poses: poses(),
        ..live.clone()
    };
    let mut last_device = None;
    for _ in 0..2 {
        let gpu = new_device();
        let layout = gpu
            .0
            .create_bind_group_layout("test voxel storage", &layout().entries);
        let mut groups = VoxelBindGroups::default();
        let mut pages = RenderAssets::default();
        for id in [
            live.points.id(),
            second.points.id(),
            live.poses.id(),
            frozen.poses.id(),
        ] {
            upload(&gpu, &mut pages, &assets, id);
        }
        let frame = |groups: &mut VoxelBindGroups,
                     pages: &RenderAssets<GpuShaderBuffer>,
                     draws: &[&BillboardBuffers],
                     visible| {
            for draw in draws {
                groups.request(draw, visible);
            }
            groups.refresh(pages, &gpu.0, &layout);
        };
        frame(&mut groups, &pages, &[&live], false);
        assert!(groups.is_empty());
        frame(
            &mut groups,
            &pages,
            &[&live, &adjacent, &second, &frozen],
            true,
        );
        assert_eq!((groups.len(), groups.created()), (3, 3));
        let page = pages.get(live.points.id()).unwrap().buffer.id();
        let pose = pages.get(&live.poses).unwrap().buffer.id();
        let id = groups.binding_id(page, pose).unwrap();
        assert_ne!(last_device.replace(id), Some(id));
        // Drop the capture and second page. Keep the original pair while culled.
        frame(&mut groups, &pages, &[&live], false);
        assert_eq!(groups.len(), 1);
        frame(&mut groups, &pages, &[&live], true);
        assert_eq!(groups.binding_id(page, pose), Some(id));
        assert_eq!(groups.created(), 3);
        for source in [live.points.id(), live.poses.id()] {
            let removed = pages.remove(source).unwrap();
            frame(&mut groups, &pages, &[&live], true);
            assert!(groups.is_empty());
            pages.insert(source, removed);
            frame(&mut groups, &pages, &[&live], true);
            assert_eq!(groups.len(), 1);
        }
        frame(&mut groups, &pages, &[], true);
        assert!(groups.is_empty());
    }
}
