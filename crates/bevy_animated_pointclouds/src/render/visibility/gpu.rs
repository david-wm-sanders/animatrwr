use super::{Bounds, Candidates};
use crate::{
    BillboardDraw, VoxelBindGroups,
    render::upload::Uploads,
    render::{
        compute::{ComputeEncoder, upload_changed},
        instances::{self, CloudInstanceTable},
        shared_index_buffer::SharedIndexBuffer,
        skinning,
    },
};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferId,
            BufferUsages, CachedComputePipelineId, ComputePipelineDescriptor, ComputePipelineId,
            PipelineCache, RawBufferVec, ShaderStages,
            binding_types::{storage_buffer, storage_buffer_read_only},
        },
        renderer::{RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
        view::RenderVisibleEntities,
    },
};

/// Slot masks produced by GPU visibility testing. Each bit
/// corresponds to a character row, independent of pose and point sharing.
#[derive(Resource)]
pub struct VoxelVisibilityMasks {
    kernel: Option<CachedComputePipelineId>,
    layout: BindGroupLayoutDescriptor,
    bounds: RawBufferVec<Bounds>,
    planes: RawBufferVec<Vec4>,
    eligible: RawBufferVec<u32>,
    output: RawBufferVec<u32>,
    reference: Vec<u32>,
    direct: Vec<u32>,
    previous: Previous,
    revision: u64,
    capacity_exceeded: bool,
}

impl FromWorld for VoxelVisibilityMasks {
    fn from_world(world: &mut World) -> Self {
        let shader = (skinning::device_limit(world) > 0).then(|| {
            world
                .resource::<AssetServer>()
                .load("embedded://bevy_animated_pointclouds/voxel_visibility.wesl")
        });
        Self::new(world.resource::<PipelineCache>(), shader)
    }
}

impl VoxelVisibilityMasks {
    fn new(cache: &PipelineCache, shader: Option<Handle<Shader>>) -> Self {
        let layout = BindGroupLayoutDescriptor::new(
            "voxel visibility",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    storage_buffer_read_only::<[Vec4; 4]>(false),
                    storage_buffer_read_only::<Vec4>(false),
                    storage_buffer_read_only::<u32>(false),
                    storage_buffer::<u32>(false),
                ),
            ),
        );
        let kernel = shader.map(|shader| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some("voxel visibility".into()),
                layout: vec![layout.clone()],
                shader,
                ..default()
            })
        });
        Self {
            kernel,
            layout,
            bounds: RawBufferVec::new(BufferUsages::STORAGE),
            planes: RawBufferVec::new(BufferUsages::STORAGE),
            eligible: RawBufferVec::new(BufferUsages::STORAGE),
            output: RawBufferVec::new(
                BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            ),
            reference: Vec::new(),
            direct: Vec::new(),
            previous: Previous::default(),
            revision: 0,
            capacity_exceeded: false,
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Sources<'w, 's> {
    candidates: Res<'w, Candidates>,
    table: Res<'w, CloudInstanceTable>,
    indices: Res<'w, SharedIndexBuffer>,
    views: Query<
        'w,
        's,
        (
            &'static RenderVisibleEntities,
            Has<bevy::render::view::NoIndirectDrawing>,
        ),
    >,
    audit: Res<'w, crate::render::status::Audit>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    uploads: Res<'w, Uploads>,
    groups: Res<'w, VoxelBindGroups>,
}

impl VoxelVisibilityMasks {
    /// GPU buffer, matching CPU reference words and words per mask. The first
    /// mask is the union, followed by one mask per camera in extraction order.
    /// Only the prefix matching the reference length belongs to this frame.
    /// Treat the buffer as read-only. Unchanged views can reuse its contents.
    pub fn comparison(&self) -> Option<(&Buffer, &[u32], usize)> {
        self.previous.recorded?;
        Some((
            self.output.buffer()?,
            &self.reference,
            *self.eligible.values().get(1)? as usize,
        ))
    }

    /// Pair with the buffer ID. A new recording can overwrite the same buffer.
    pub(in crate::render) fn revision(&self) -> u64 {
        self.revision
    }

    fn collect(&mut self, src: &Sources) -> Option<(u32, u32)> {
        let candidates = &src.candidates;
        let views = u32::try_from(candidates.views.len()).ok()?;
        if views == 0 {
            return None;
        }
        self.bounds.clear();
        self.planes.clear();
        for (&entity, candidate) in &candidates.draws {
            let (slot, ..) = src.table.ready_row(entity)?;
            let buffers = &candidate.buffers;
            src.indices.prefix(buffers.points.point_count())?;
            instances::draw_instances(slot)?;
            let page = src.uploads.ready_page(&buffers.points, &src.pages)?;
            let pose = src.pages.get(&buffers.poses)?;
            src.groups.get(page, pose.buffer.id())?;
            let rows = self.bounds.values_mut();
            let slot = slot as usize;
            if slot >= rows.len() {
                rows.resize(slot + 1, Bounds::default());
            }
            rows[slot] = candidate.bounds;
        }
        // Always clear at least one word so an empty frame can be verified.
        let slots = u32::try_from(self.bounds.len()).ok()?;
        let words = slots.div_ceil(32).max(1);
        let entries = words.checked_mul(views)?;
        self.eligible.clear();
        self.eligible.push(slots);
        self.eligible.push(words);
        self.eligible
            .values_mut()
            .resize(entries.checked_add(2)? as usize, 0);
        self.direct.clear();
        self.direct.resize(words as usize, 0);
        self.reference.clear();
        self.reference
            .resize(entries.checked_add(words)? as usize, 0);
        for (i, view) in candidates.views.iter().enumerate() {
            let start = i * words as usize;
            self.planes.values_mut().extend_from_slice(&view.planes);
            for &entity in &view.eligible {
                let slot = src.table.slot(entity)?;
                self.eligible.values_mut()[2 + start + slot as usize / 32] |= 1 << (slot % 32);
            }
            let (visible, disabled) = src.views.get(view.camera).ok()?;
            if let Some(class) = visible.get::<BillboardDraw>() {
                for (&entity, _) in class.iter_visible() {
                    let slot = src.table.slot(entity)?;
                    // A CPU draw outside the prepared candidate set cannot
                    // safely index a centre range, even if the row exists.
                    if slot >= slots || !candidates.draws.contains_key(&entity) {
                        return None;
                    }
                    let word = slot as usize / 32;
                    if disabled
                        || src.audit.indirect_support() != crate::VoxelIndirectSupport::Native
                    {
                        self.direct[word] |= 1 << (slot % 32);
                    }
                    self.reference[word] |= 1 << (slot % 32);
                    self.reference[start + words as usize + word] |= 1 << (slot % 32);
                }
            }
        }
        Some((slots.div_ceil(64), views))
    }

    fn dispatch(
        &mut self,
        (groups, views): (u32, u32),
        required_words: usize,
        cache: &PipelineCache,
        device: &RenderDevice,
        queue: &RenderQueue,
        commands: &mut ComputeEncoder,
    ) -> Option<()> {
        let pipeline = cache.get_compute_pipeline(self.kernel?)?;
        let limits = device.limits();
        let max = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        if groups.max(views) > limits.max_compute_workgroups_per_dimension
            || [
                size_of_val(self.bounds.values().as_slice()),
                size_of_val(self.planes.values().as_slice()),
                size_of_val(self.eligible.values().as_slice()),
                size_of_val(self.reference.as_slice()),
            ]
            .iter()
            .any(|&n| n as u64 > max)
        {
            self.capacity_exceeded = true;
            return None;
        }
        self.output.reserve(self.reference.len(), device);
        let output = self.output.buffer()?;
        let key = (pipeline.id(), output.id());
        // Keep the standalone CPU-path probe independent. Masked skinning
        // always supplies at least one union word, even for an empty view.
        if required_words != 0 && self.previous.recorded == Some(key) && self.previous.matches(self)
        {
            return Some(());
        }
        let encoder = commands.begin(device);
        // Only CPU-selected views such as F12 seed the union.
        let required = &self.direct[..required_words];
        if required.iter().any(|&word| word != 0) {
            queue.write_buffer(output, 0, bytemuck::cast_slice(required));
            encoder.clear_buffer(output, size_of_val(required) as u64, None);
        } else {
            encoder.clear_buffer(output, 0, None);
        }
        if groups > 0 {
            // Empty views record a result without uploading any inputs.
            // A standalone diagnostic may also have replaced the GPU data.
            if self.previous.bounds.is_empty()
                || self.previous.required.is_empty()
                || required_words == 0
            {
                self.previous.bounds.clear();
                self.previous.planes.clear();
                self.previous.eligible.clear();
            }
            let bounds = upload_changed(&mut self.bounds, &self.previous.bounds, device, queue);
            let planes = upload_changed(&mut self.planes, &self.previous.planes, device, queue);
            let eligible =
                upload_changed(&mut self.eligible, &self.previous.eligible, device, queue);
            trace!(
                "GPU voxel visibility uploads bounds={bounds} planes={planes} eligible={eligible}"
            );
            let bindings = device.create_bind_group(
                "voxel visibility",
                &cache.get_bind_group_layout(&self.layout),
                &BindGroupEntries::sequential((
                    self.bounds.buffer()?.as_entire_binding(),
                    self.planes.buffer()?.as_entire_binding(),
                    self.eligible.buffer()?.as_entire_binding(),
                    output.as_entire_binding(),
                )),
            );
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bindings, &[]);
            pass.dispatch_workgroups(groups, views, 1);
        }
        if required_words != 0 {
            self.previous.bounds.clone_from(self.bounds.values());
            self.previous.planes.clone_from(self.planes.values());
            self.previous.eligible.clone_from(self.eligible.values());
            self.previous.required.clone_from(&self.direct);
        } else {
            self.previous.required.clear();
        }
        self.previous.recorded = Some(key);
        self.revision = self.revision.wrapping_add(1);
        Some(())
    }
}

// Compare actual shader inputs. CPU frustum results alone cannot tell
// whether a paused camera exposed another slot on the GPU.
#[derive(Default)]
struct Previous {
    recorded: Option<(ComputePipelineId, BufferId)>,
    bounds: Vec<Bounds>,
    planes: Vec<Vec4>,
    eligible: Vec<u32>,
    required: Vec<u32>,
}

impl Previous {
    fn matches(&self, masks: &VoxelVisibilityMasks) -> bool {
        self.bounds == *masks.bounds.values()
            && self.planes == *masks.planes.values()
            && self.eligible == *masks.eligible.values()
            && self.required == masks.direct
    }
}

pub(super) fn prepare(
    mut masks: ResMut<VoxelVisibilityMasks>,
    sources: Sources,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    (mask, mut pending): (
        Option<ResMut<skinning::SkinningMask>>,
        Option<ResMut<ComputeEncoder>>,
    ),
) {
    masks.capacity_exceeded = false;
    let grid = masks.collect(&sources);
    let words = if mask.is_some() && grid.is_some() {
        masks.eligible.values()[1] as usize
    } else {
        0
    };
    let revision = masks.revision;
    let result = ComputeEncoder::record(pending.as_deref_mut(), &queue, |commands| {
        masks.dispatch(grid?, words, &cache, &device, &queue, commands)
    });
    if result.is_none() {
        masks.previous.recorded = None;
    }
    if let Some(mut mask) = mask {
        mask.issue = masks
            .capacity_exceeded
            .then_some(crate::VoxelRenderIssue::Capacity);
        mask.changed = masks.revision != revision;
        mask.buffer = result.and_then(|()| masks.output.buffer().cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::tests::{new_device, read_buffer};
    use bevy::camera::primitives::Aabb;

    fn two_camera_inputs(masks: &mut VoxelVisibilityMasks) -> u32 {
        // The first camera keeps x > 0, the other keeps x < 0. On-plane
        // contact is excluded, even when the bounding sphere overlaps.
        for plane in [Vec4::X, -Vec4::X] {
            masks.planes.values_mut().extend_from_slice(&[plane; 5]);
        }
        masks.bounds.values_mut().resize(66, Bounds::default());
        let aabb = Aabb::from_min_max(-Vec3::ONE, Vec3::ONE);
        for (slot, x) in [(0, -1.), (1, -0.999), (31, -1.001), (32, 1.), (65, 0.)] {
            masks.bounds.values_mut()[slot] = Bounds::new(
                &GlobalTransform::from_translation(Vec3::X * x),
                Some(&aabb),
                None,
                false,
            );
        }
        // A frozen draw without a box is eligible only on the second camera.
        masks.bounds.values_mut()[64] = Bounds::new(&GlobalTransform::default(), None, None, true);
        let first = 3 | (1 << 31);
        masks
            .eligible
            .values_mut()
            .extend([66, 3, first, 1, 2, first, 1, 3]);
        masks.reference.resize(9, 0);
        first
    }

    #[test]
    #[ignore = "requires a compute-capable graphics adapter"]
    fn edge_contacts_sparse_slots_and_empty_reuse() {
        let gpu = new_device();
        let mut cache = PipelineCache::new(gpu.0.clone(), true);
        let shader = Handle::default();
        cache.set_shader(
            shader.id(),
            Shader::from_wesl(
                include_str!("../../voxel_visibility.wesl"),
                "embedded://bevy_animated_pointclouds/voxel_visibility.wesl",
            ),
        );
        let mut masks = VoxelVisibilityMasks::new(&cache, Some(shader));
        cache.process_queue();
        let first = two_camera_inputs(&mut masks);
        let mut commands = ComputeEncoder::default();
        masks
            .dispatch((2, 2), 0, &cache, &gpu.0, &gpu.1, &mut commands)
            .unwrap();
        commands.submit(&gpu.1);
        let data = read_buffer(&gpu, masks.output.buffer().unwrap());
        assert_eq!(
            &bytemuck::cast_slice::<u8, u32>(&data)[..9],
            &[first, 1, 3, 2, 1, 2, first, 0, 3]
        );
        // A CPU-only requirement adds a slot to the union without leaking
        // into the individual camera masks. A subsequent clear removes it.
        masks.direct = vec![1 << 5, 0, 0];
        masks
            .dispatch((2, 2), 3, &cache, &gpu.0, &gpu.1, &mut commands)
            .unwrap();
        commands.submit(&gpu.1);
        let data = read_buffer(&gpu, masks.output.buffer().unwrap());
        assert_eq!(
            &bytemuck::cast_slice::<u8, u32>(&data)[..9],
            &[first | (1 << 5), 1, 3, 2, 1, 2, first, 0, 3]
        );
        // Changing a single input must refresh the mask on that frame.
        let check = |masks: &mut VoxelVisibilityMasks, views, expected: &[u32]| {
            let mut encoder = ComputeEncoder::default();
            let before = masks.revision();
            masks
                .dispatch((2, views), 3, &cache, &gpu.0, &gpu.1, &mut encoder)
                .unwrap();
            assert_eq!(masks.revision(), before + 1);
            encoder.submit(&gpu.1);
            let data = read_buffer(&gpu, masks.output.buffer().unwrap());
            assert_eq!(
                &bytemuck::cast_slice::<u8, u32>(&data)[..expected.len()],
                expected
            );

            masks
                .dispatch((2, views), 3, &cache, &gpu.0, &gpu.1, &mut encoder)
                .unwrap();
            assert_eq!(masks.revision(), before + 1);
            let mut pending = bevy::render::renderer::PendingCommandBuffers::default();
            encoder.enqueue(&mut pending);
            assert!(pending.is_empty());
        };
        masks.direct.fill(0);
        check(&mut masks, 2, &[first, 1, 3, 2, 1, 2, first, 0, 3]);
        // Remove the second camera, then change layer eligibility, bounds
        // and a frustum plane without changing the retained buffer sizes.
        masks.planes.values_mut().truncate(5);
        masks.eligible.values_mut().truncate(5);
        masks.reference.truncate(6);
        check(&mut masks, 1, &[2, 1, 2, 2, 1, 2]);
        masks.eligible.values_mut()[2] &= !2;
        check(&mut masks, 1, &[0, 1, 2, 0, 1, 2]);
        masks.bounds.values_mut()[0].sphere.x = 0.;
        check(&mut masks, 1, &[1, 1, 2, 1, 1, 2]);
        masks.planes.values_mut()[0].w = -1.;
        check(&mut masks, 1, &[0, 1, 0, 0, 1, 0]);
        masks.output.reserve(64, &gpu.0);
        check(&mut masks, 1, &[0, 1, 0, 0, 1, 0]);

        // An empty view changes its planes but never dispatches the kernel.
        // Re-entering with those same planes must still upload them.
        let bounds = std::mem::take(masks.bounds.values_mut());
        let eligible = std::mem::replace(masks.eligible.values_mut(), vec![0, 1, 0]);
        masks.planes.values_mut()[0].w = 0.;
        masks.direct.truncate(1);
        masks.reference.truncate(2);
        masks
            .dispatch((0, 1), 1, &cache, &gpu.0, &gpu.1, &mut commands)
            .unwrap();
        commands.submit(&gpu.1);
        *masks.bounds.values_mut() = bounds;
        *masks.eligible.values_mut() = eligible;
        masks.direct.resize(3, 0);
        masks.reference.resize(6, 0);
        check(&mut masks, 1, &[1, 1, 2, 1, 1, 2]);
        masks
            .dispatch((0, 1), 0, &cache, &gpu.0, &gpu.1, &mut commands)
            .unwrap();
        commands.submit(&gpu.1);
        assert!(
            read_buffer(&gpu, masks.output.buffer().unwrap())
                .iter()
                .all(|&b| b == 0)
        );
    }
}
