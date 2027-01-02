//! Stable GPU compaction for the voxel bin of each opaque view.
//! Keep Bevy's persistent CPU bin as a fallback and ordering reference.
use super::{ARGUMENT_BYTES, DrawBillboard, DrawState, MultiDrawSupport};
use crate::render::{
    compute::{ComputeEncoder, upload_changed},
    dither,
    instances::{self, CloudInstanceTable},
    shared_index_buffer::SharedIndexBuffer,
    visibility::{Candidates, VoxelVisibilityMasks},
};
use bevy::{
    core_pipeline::core_3d::{Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey},
    ecs::{entity::EntityHashMap, system::SystemParam},
    prelude::*,
    render::{
        GpuResourceAppExt,
        render_phase::{DrawFunctions, NonMeshEntities, TrackedRenderPass, ViewBinnedRenderPhases},
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer,
            BufferId, BufferUsages, CachedComputePipelineId, ComputePipelineDescriptor,
            ComputePipelineId, IndexFormat, PipelineCache, RawBufferVec, RenderPipeline,
            ShaderStages,
            binding_types::{storage_buffer, storage_buffer_read_only},
        },
        renderer::{
            PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue,
        },
        sync_world::MainEntity,
        view::{ExtractedView, NoIndirectDrawing, RetainedViewEntity},
    },
};
use core::ops::Range;

type Bin = (Opaque3dBatchSetKey, Opaque3dBinKey);

pub(in crate::render) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<ComputeEncoder>()
        .init_gpu_resource::<Commands>()
        .add_systems(
            RenderGraph,
            (
                (prepare, enqueue_compute)
                    .chain()
                    .in_set(RenderGraphSystems::Begin)
                    .before(RenderGraphSystems::Render),
                restore.in_set(RenderGraphSystems::Finish),
            ),
        );
}

// Run even when there are no indirect groups or compaction is unavailable.
// Direct cameras can still need the visibility and skinning passes.
fn enqueue_compute(
    mut commands: ResMut<ComputeEncoder>,
    mut pending: ResMut<PendingCommandBuffers>,
) {
    // Bevy finishes encoders in parallel but submits them in insertion order.
    // Queue this before the camera driver appends any dependent draws.
    commands.enqueue(&mut pending);
}

struct View {
    id: RetainedViewEntity,
    key: Bin,
    original: Option<NonMeshEntities>,
    pipeline: RenderPipeline,
    instance_group: BindGroup,
    indices: Buffer,
    format: IndexFormat,
    runs: Range<usize>,
}

/// A single command buffer and a separate count buffer cover every camera.
/// Each run owns a disjoint slice sized for its worst-case visibility.
#[derive(Resource)]
pub(in crate::render) struct Commands {
    layout: BindGroupLayoutDescriptor,
    kernel: Option<CachedComputePipelineId>,
    views: EntityHashMap<View>,
    bindings: Vec<BindGroup>,
    runs: RawBufferVec<UVec4>,
    members: RawBufferVec<UVec2>,
    arguments: RawBufferVec<[u32; 5]>,
    counts: RawBufferVec<u32>,
    previous: Previous,
}

// Compaction produces slot and index arguments, not bindings. Recollect
// the live pipelines, buffers and bind groups even when these bytes match.
#[derive(Default)]
struct Previous {
    recorded: Option<Recording>,
    runs: Vec<UVec4>,
    members: Vec<UVec2>,
}

#[derive(PartialEq, Eq)]
struct Recording {
    kernel: ComputePipelineId,
    mask: BufferId,
    revision: u64,
    arguments: BufferId,
    counts: BufferId,
}

impl FromWorld for Commands {
    fn from_world(world: &mut World) -> Self {
        let flags = world
            .resource::<bevy::render::renderer::RenderAdapter>()
            .get_downlevel_capabilities()
            .flags;
        let support = MultiDrawSupport::detect(flags, world.resource::<RenderDevice>().features());
        let shader = (support == MultiDrawSupport::Native
            && crate::render::skinning::device_limit(world) > 0)
            .then(|| {
                world
                    .resource::<AssetServer>()
                    .load("embedded://bevy_animated_pointclouds/voxel_commands.wesl")
            });
        Self::new(world.resource::<PipelineCache>(), shader)
    }
}

impl Commands {
    fn new(cache: &PipelineCache, shader: Option<Handle<Shader>>) -> Self {
        let layout = BindGroupLayoutDescriptor::new(
            "voxel command compaction",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    storage_buffer_read_only::<u32>(false),
                    storage_buffer_read_only::<UVec4>(false),
                    storage_buffer_read_only::<UVec2>(false),
                    storage_buffer::<[u32; 5]>(false),
                    storage_buffer::<u32>(false),
                ),
            ),
        );
        let kernel = shader.map(|shader| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some("compact voxel commands".into()),
                layout: vec![layout.clone()],
                shader,
                ..default()
            })
        });
        let mut usage = BufferUsages::STORAGE | BufferUsages::INDIRECT;
        if cfg!(test) {
            usage |= BufferUsages::COPY_SRC;
        }
        Self {
            layout,
            kernel,
            views: default(),
            bindings: default(),
            runs: RawBufferVec::new(BufferUsages::STORAGE),
            members: RawBufferVec::new(BufferUsages::STORAGE),
            arguments: RawBufferVec::new(usage),
            counts: RawBufferVec::new(usage | BufferUsages::COPY_DST),
            previous: Previous::default(),
        }
    }

    fn dispatch(
        &mut self,
        (mask, revision): (&Buffer, u64),
        cache: &PipelineCache,
        device: &RenderDevice,
        queue: &RenderQueue,
        commands: &mut ComputeEncoder,
    ) -> Option<()> {
        let kernel = cache.get_compute_pipeline(self.kernel?)?;
        let limits = device.limits();
        let max = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        let count = u32::try_from(self.runs.len()).ok()?;
        if count == 0
            || count > limits.max_compute_workgroups_per_dimension
            || self.members.len() as u64 > max / ARGUMENT_BYTES as u64
            || self.runs.len() as u64 > max / size_of::<UVec4>() as u64
        {
            return None;
        }
        self.arguments.reserve(self.members.len(), device);
        self.counts.reserve(self.runs.len(), device);
        let arguments = self.arguments.buffer()?;
        let counts = self.counts.buffer()?;
        let recording = Recording {
            kernel: kernel.id(),
            mask: mask.id(),
            revision,
            arguments: arguments.id(),
            counts: counts.id(),
        };
        if self.previous.recorded.as_ref() == Some(&recording)
            && self.previous.runs == *self.runs.values()
            && self.previous.members == *self.members.values()
        {
            return Some(());
        }
        let runs = upload_changed(&mut self.runs, &self.previous.runs, device, queue);
        let members = upload_changed(&mut self.members, &self.previous.members, device, queue);
        let bindings = device.create_bind_group(
            "compact voxel commands",
            &cache.get_bind_group_layout(&self.layout),
            &BindGroupEntries::sequential((
                mask.as_entire_binding(),
                self.runs.buffer()?.as_entire_binding(),
                self.members.buffer()?.as_entire_binding(),
                arguments.as_entire_binding(),
                counts.as_entire_binding(),
            )),
        );
        let encoder = commands.begin(device);
        encoder.clear_buffer(counts, 0, None);
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(kernel);
            pass.set_bind_group(0, &bindings, &[]);
            pass.dispatch_workgroups(count, 1, 1);
        }
        self.previous.recorded = Some(recording);
        self.previous.runs.clone_from(self.runs.values());
        self.previous.members.clone_from(self.members.values());
        trace!(
            "GPU voxel upload candidates={} runs={} bytes={}",
            self.members.len(),
            count,
            members + runs
        );
        Some(())
    }

    pub(in crate::render) fn submit<'a>(
        &'a self,
        camera: Entity,
        pass: &mut TrackedRenderPass<'a>,
        fade: Option<&'a dither::CameraFade>,
    ) -> Option<u32> {
        let view = self.views.get(&camera)?;
        let arguments = self.arguments.buffer()?;
        let counts = self.counts.buffer()?;
        let calls = u32::try_from(view.runs.len()).ok()?;
        dither::set_pipeline(pass, &view.pipeline, fade, true);
        pass.set_bind_group(2, &view.instance_group, &[]);
        pass.set_index_buffer(view.indices.slice(..), view.format);
        for index in view.runs.clone() {
            let run = self.runs.values()[index];
            pass.set_bind_group(3, &self.bindings[index], &[]);
            pass.multi_draw_indexed_indirect_count(
                arguments,
                u64::from(run.x) * ARGUMENT_BYTES as u64,
                counts,
                index as u64 * 4,
                run.y,
            );
        }
        Some(calls)
    }
}

#[derive(SystemParam)]
struct Sources<'w, 's> {
    cameras: Query<
        'w,
        's,
        (
            &'static ExtractedView,
            &'static MainEntity,
            Has<NoIndirectDrawing>,
        ),
    >,
    candidates: Res<'w, Candidates>,
    functions: Res<'w, DrawFunctions<Opaque3d>>,
    state: DrawState<'w>,
    table: Res<'w, CloudInstanceTable>,
    indices: Res<'w, SharedIndexBuffer>,
    masks: Res<'w, VoxelVisibilityMasks>,
}

impl Commands {
    fn collect(
        &mut self,
        src: &Sources,
        phases: &ViewBinnedRenderPhases<Opaque3d>,
        reference: &[u32],
        stride: usize,
    ) -> Option<()> {
        let draw_function = src.functions.read().id::<DrawBillboard>();
        for (i, camera) in src.candidates.views.iter().enumerate() {
            let (view, _, direct) = src.cameras.get(camera.camera).ok()?;
            if direct || camera.eligible.is_empty() {
                continue;
            }
            let id = view.retained_view_entity;
            let phase = phases.get(&id)?;
            let pipeline = camera.pipeline?;
            let key = (
                Opaque3dBatchSetKey {
                    draw_function,
                    pipeline,
                    material_bind_group_index: None,
                    lightmap_slab: None,
                    slabs: default(),
                },
                Opaque3dBinKey {
                    asset_id: AssetId::<Mesh>::default().untyped(),
                },
            );
            let old = phase.non_mesh_items.get(&key);
            let word = (i + 1).checked_mul(stride)?;
            let visible = &reference[word..word + stride];
            // Preserve the CPU bin's depth-tie order, then include every
            // remaining eligible candidate. Only the shader selects members.
            let ordered = old
                .into_iter()
                .flat_map(|bin| bin.entities.values().copied());
            let remaining = camera.eligible.iter().copied().filter(|&entity| {
                src.table
                    .slot(entity)
                    .is_some_and(|slot| visible[slot as usize / 32] & (1 << (slot % 32)) == 0)
            });
            let start = self.runs.len();
            let first = self.members.len();
            for entity in ordered.chain(remaining) {
                let posed = src.state.posed_draw(entity)?;
                let (_, _, count) = src.indices.prefix(posed.point_count)?;
                instances::draw_instances(posed.slot)?;
                if self.runs.len() == start || self.bindings.last()?.id() != posed.binding {
                    self.runs.push(UVec4::new(
                        u32::try_from(self.members.len()).ok()?,
                        0,
                        u32::try_from(word).ok()?,
                        0,
                    ));
                    self.bindings.push(src.state.binding(entity)?.clone());
                }
                self.members.push(UVec2::new(posed.slot, count));
                self.runs.values_mut().last_mut()?.y += 1;
            }
            if self.members.len() - first != camera.eligible.len() {
                return None;
            }
            // The index prefix and character table are shared by the whole view.
            let (indices, format, _) = src.indices.prefix(1)?;
            self.views.insert(
                camera.camera,
                View {
                    id,
                    key,
                    original: None,
                    pipeline: src.state.pipeline(pipeline)?.clone(),
                    instance_group: src.table.draw(camera.eligible[0])?.group.clone(),
                    indices: indices.clone(),
                    format,
                    runs: start..self.runs.len(),
                },
            );
        }
        Some(())
    }
}

fn prepare(
    mut gpu: ResMut<Commands>,
    mut commands: ResMut<ComputeEncoder>,
    src: Sources,
    mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    gpu.views.clear();
    gpu.bindings.clear();
    gpu.runs.clear();
    gpu.members.clear();
    let Some((mask, reference, stride)) = src.masks.comparison() else {
        return;
    };
    if !src.state.has_batches() || gpu.kernel.is_none() {
        return;
    }
    if gpu.collect(&src, &phases, reference, stride).is_none()
        || gpu
            .dispatch(
                (mask, src.masks.revision()),
                &cache,
                &device,
                &queue,
                &mut commands,
            )
            .is_none()
    {
        gpu.views.clear();
        return;
    }
    // Bevy normally invokes the draw command once per visible entity.
    // Substitute one trigger per view only after all commands are ready.
    // Even an empty frustum gets an indirect call with a zero GPU count.
    for (&camera, view) in &mut gpu.views {
        if let Some(phase) = phases.get_mut(&view.id)
            && let Ok((_, main, _)) = src.cameras.get(camera)
        {
            let mut entities = bevy::render::sync_world::MainEntityHashMap::default();
            entities.insert(*main, camera);
            view.original = phase
                .non_mesh_items
                .insert(view.key.clone(), NonMeshEntities { entities });
        }
    }
}

fn restore(mut gpu: ResMut<Commands>, mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>) {
    // Preserve the exact map for Bevy's incremental removals next frame.
    for view in gpu.views.values_mut() {
        if let Some(phase) = phases.get_mut(&view.id) {
            if let Some(original) = view.original.take() {
                phase.non_mesh_items.insert(view.key.clone(), original);
            } else {
                phase.non_mesh_items.swap_remove(&view.key);
            }
        }
    }
}

#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/indirect/gpu/fixtures.rs"
));
