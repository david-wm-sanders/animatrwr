//! Group visible characters by the GPU buffers they actually address. A frame
//! can use the posed pipeline only after all its groups have been submitted.
pub(super) mod groups;
#[cfg(test)]
mod tests;

use super::{SkinningScratch, characters};
use crate::{
    BillboardBuffers, VoxelBindGroups,
    point_pool::Uploads,
    poses::Pose,
    render::{BillboardPipeline, POSE_SLOT_MASK},
};
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    ecs::{entity::EntityHashMap, system::SystemParam},
    pbr::MeshPipelineKey,
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_asset::{ExtractedAssets, RenderAssets},
        render_phase::{CachedRenderPipelinePhaseItem, TrackedRenderPass},
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer,
            BufferId, BufferInitDescriptor, BufferUsages, CachedComputePipelineId,
            CachedRenderPipelineId, ComputePipelineDescriptor, ComputePipelineId, DownlevelFlags,
            PipelineCache, RenderPipeline, RenderPipelineId, ShaderStages,
            SpecializedRenderPipeline,
            binding_types::{storage_buffer, storage_buffer_read_only},
        },
        renderer::{RenderAdapter, RenderDevice, RenderQueue},
        settings::WgpuFeatures,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
};

type Pair = (BufferId, BufferId);

/// CPU-counted multi-draw can work without GPU count support. In that case
/// wgpu may lower a batch to individual indirect calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::render) enum MultiDrawSupport {
    DirectOnly,
    MayEmulate,
    Native,
}

impl MultiDrawSupport {
    fn detect(flags: DownlevelFlags, enabled: WgpuFeatures) -> Self {
        // A non-zero first instance selects the character row and its centre offset.
        if !flags.contains(DownlevelFlags::INDIRECT_EXECUTION)
            || !enabled.contains(WgpuFeatures::INDIRECT_FIRST_INSTANCE)
        {
            Self::DirectOnly
        } else if enabled.contains(WgpuFeatures::MULTI_DRAW_INDIRECT_COUNT) {
            Self::Native
        } else {
            Self::MayEmulate
        }
    }

    const fn for_view(self, no_indirect: bool) -> Self {
        if no_indirect { Self::DirectOnly } else { self }
    }
}

#[derive(Resource)]
pub(in crate::render) struct Pipelines {
    multi_draw: MultiDrawSupport,
    compute: Option<CachedComputePipelineId>,
    compute_layout: BindGroupLayoutDescriptor,
    draw_layout: BindGroupLayoutDescriptor,
    variants: HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
}

impl FromWorld for Pipelines {
    fn from_world(world: &mut World) -> Self {
        let shader = (super::device_limit(world) > 0).then(|| {
            world
                .resource::<AssetServer>()
                .load("embedded://bevy_voxel_anim/skin_centres.wesl")
        });
        let flags = world
            .resource::<RenderAdapter>()
            .get_downlevel_capabilities()
            .flags;
        let enabled = world.resource::<RenderDevice>().features();
        let multi_draw = MultiDrawSupport::detect(flags, enabled);
        info!(
            "Voxel multi-draw support={multi_draw:?} indirect_execution={} first_instance={} indirect_count={}",
            flags.contains(DownlevelFlags::INDIRECT_EXECUTION),
            enabled.contains(WgpuFeatures::INDIRECT_FIRST_INSTANCE),
            enabled.contains(WgpuFeatures::MULTI_DRAW_INDIRECT_COUNT),
        );
        Self::new(world.resource::<PipelineCache>(), shader, multi_draw)
    }
}

impl Pipelines {
    fn new(
        cache: &PipelineCache,
        shader: Option<Handle<Shader>>,
        multi_draw: MultiDrawSupport,
    ) -> Self {
        let compute_layout = BindGroupLayoutDescriptor::new(
            "voxel centre skinning",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    storage_buffer_read_only::<UVec2>(false),
                    storage_buffer_read_only::<Pose>(false),
                    storage_buffer_read_only::<UVec4>(false),
                    storage_buffer::<Vec4>(false),
                ),
            ),
        );
        let draw_layout = BindGroupLayoutDescriptor::new(
            "voxel posed billboards",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::VERTEX,
                (
                    storage_buffer_read_only::<UVec2>(false),
                    storage_buffer_read_only::<Vec4>(false),
                    storage_buffer_read_only::<u32>(false),
                ),
            ),
        );
        let compute = shader.map(|shader| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some("skin voxel centres".into()),
                layout: vec![compute_layout.clone()],
                shader,
                ..default()
            })
        });
        Self {
            multi_draw,
            compute,
            compute_layout,
            draw_layout,
            variants: default(),
        }
    }

    fn posed_pipeline<'a>(
        &self,
        cache: &'a PipelineCache,
        direct: CachedRenderPipelineId,
    ) -> Option<&'a RenderPipeline> {
        cache.get_render_pipeline(*self.variants.get(&direct)?)
    }

    pub(in crate::render) fn specialize(
        &mut self,
        cache: &PipelineCache,
        direct: CachedRenderPipelineId,
        pipeline: &BillboardPipeline,
        key: MeshPipelineKey,
    ) {
        if self.compute.is_some() {
            self.variants.entry(direct).or_insert_with(|| {
                let mut descriptor = pipeline.specialize(key);
                descriptor.label = Some("voxel posed billboards".into());
                descriptor.layout[3] = self.draw_layout.clone();
                descriptor.vertex.shader_defs.push("POSED_CENTRES".into());
                cache.queue_render_pipeline(descriptor)
            });
        }
    }
}

#[derive(SystemParam)]
pub(in crate::render) struct DrawState<'w> {
    cache: Res<'w, PipelineCache>,
    pipelines: Res<'w, Pipelines>,
    prepared: Res<'w, Prepared>,
}

impl<'w> DrawState<'w> {
    pub(in crate::render) fn select(
        self,
        draw: &Opaque3d,
        pass: &mut TrackedRenderPass<'w>,
        pair: Pair,
        direct: &'w BindGroup,
        no_indirect: bool,
    ) -> Option<(&'w BindGroup, Option<RenderPipelineId>)> {
        let cache = self.cache.into_inner();
        let id = draw.cached_pipeline();
        // Only a submitted or reused batch and the matching view variant
        // can address posed centres. Keep warm-up and fallback draws direct.
        if let Some(batch) = self.prepared.into_inner().batches.get(&pair)
            && let Some(pipeline) = self.pipelines.posed_pipeline(cache, id)
        {
            pass.set_render_pipeline(pipeline);
            trace!("Drawing posed voxel centres");
            let eligible =
                self.pipelines.multi_draw.for_view(no_indirect) != MultiDrawSupport::DirectOnly;
            return Some((&batch.draw, eligible.then_some(pipeline.id())));
        }
        pass.set_render_pipeline(cache.get_render_pipeline(id)?);
        trace!("Drawing with vertex skinning");
        Some((direct, None))
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Input {
    entity: Entity,
    slot: u32,
    pair: Pair,
    sources: (AssetId<ShaderBuffer>, AssetId<ShaderBuffer>),
    allocation: u64,
    // Matches Job in skin_centres.wesl.
    job: UVec4,
}

struct Batch {
    compute: BindGroup,
    draw: BindGroup,
    count: u32,
}

#[derive(Resource, Default)]
pub(super) struct Prepared {
    inputs: Vec<Input>,
    by_entity: EntityHashMap<usize>,
    output: Option<BufferId>,
    kernel: Option<ComputePipelineId>,
    batches: HashMap<Pair, Batch>,
    #[cfg(test)]
    submissions: usize,
}

#[derive(SystemParam)]
pub(super) struct Sources<'w, 's> {
    draws: Query<'w, 's, (Entity, &'static BillboardBuffers)>,
    table: Res<'w, characters::CharacterTable>,
    groups: Res<'w, VoxelBindGroups>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    extracted: Res<'w, ExtractedAssets<GpuShaderBuffer>>,
    uploads: Res<'w, Uploads>,
    scratch: Res<'w, SkinningScratch>,
}

impl Sources<'_, '_> {
    fn collect(&self, inputs: &mut Vec<Input>) -> Option<bool> {
        inputs.clear();
        let mut changed = false;
        for (entity, buffers) in &self.draws {
            let (slot, character) = self.table.row(entity)?;
            let range = self.scratch.ranges.get(slot as usize)?;
            let page = self.uploads.ready_page(&buffers.points, &self.pages)?;
            let poses = &self.pages.get(&buffers.poses)?.buffer;
            self.groups.get(page, poses.id())?;
            let pose = character.packed_pose_palette_bias & POSE_SLOT_MASK;
            if u64::from(pose) >= poses.size() / size_of::<Pose>() as u64
                || range.len() != buffers.points.point_count()
            {
                return None;
            }
            // Bevy can write a new pose into an existing GPU buffer. Extracted
            // assets include those writes even when the buffer ID is unchanged.
            changed |= self.extracted.added.contains(&buffers.poses.id());
            inputs.push(Input {
                entity,
                slot,
                pair: (page, poses.id()),
                sources: (buffers.points.id(), buffers.poses.id()),
                allocation: buffers.points.revision(),
                job: UVec4::new(
                    character.point_offset,
                    range.start,
                    range.end - range.start,
                    pose,
                ),
            });
        }
        Some(changed)
    }
}

#[derive(SystemParam)]
pub(super) struct Gpu<'w> {
    pipelines: Res<'w, Pipelines>,
    cache: Res<'w, PipelineCache>,
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
}

impl Gpu<'_> {
    fn rebuild(
        &self,
        inputs: &[Input],
        sources: &Sources,
        output: &Buffer,
    ) -> Option<HashMap<Pair, Batch>> {
        let mut jobs = HashMap::<Pair, Vec<UVec4>>::default();
        for input in inputs {
            jobs.entry(input.pair).or_default().push(input.job);
        }
        let limits = self.device.limits();
        if jobs
            .values()
            .any(|list| list.len() > limits.max_compute_workgroups_per_dimension as usize)
        {
            return None;
        }
        let offsets: Vec<_> = sources.scratch.ranges.iter().map(|r| r.start).collect();
        let offsets = self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("voxel centre offsets"),
            usage: BufferUsages::STORAGE,
            contents: bytemuck::cast_slice(&offsets),
        });
        let compute = self
            .cache
            .get_bind_group_layout(&self.pipelines.compute_layout);
        let draw_layout = self
            .cache
            .get_bind_group_layout(&self.pipelines.draw_layout);
        // Centres and offsets are common to this rebuild. Only the point page
        // varies in the posed draw binding, even for a separate frozen pose.
        let mut draws = HashMap::<BufferId, BindGroup>::default();
        let mut batches = HashMap::default();
        for input in inputs {
            let Some(list) = jobs.remove(&input.pair) else {
                continue;
            };
            let points = &sources.pages.get(input.sources.0)?.buffer;
            let poses = &sources.pages.get(input.sources.1)?.buffer;
            let work = self.device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("voxel skinning jobs"),
                usage: BufferUsages::STORAGE,
                contents: bytemuck::cast_slice(&list),
            });
            let compute = self.device.create_bind_group(
                "skin voxel centres",
                &compute,
                &BindGroupEntries::sequential((
                    points.as_entire_binding(),
                    poses.as_entire_binding(),
                    work.as_entire_binding(),
                    output.as_entire_binding(),
                )),
            );
            let draw = draws.entry(points.id()).or_insert_with(|| {
                self.device.create_bind_group(
                    "draw voxel centres",
                    &draw_layout,
                    &BindGroupEntries::sequential((
                        points.as_entire_binding(),
                        output.as_entire_binding(),
                        offsets.as_entire_binding(),
                    )),
                )
            });
            batches.insert(
                input.pair,
                Batch {
                    compute,
                    draw: draw.clone(),
                    count: u32::try_from(list.len()).ok()?,
                },
            );
        }
        Some(batches)
    }
}

pub(super) fn run(
    gpu: Gpu,
    sources: Sources,
    mut prepared: ResMut<Prepared>,
    mut current: Local<Vec<Input>>,
) {
    let Some(kernel) = gpu
        .pipelines
        .compute
        .and_then(|id| gpu.cache.get_compute_pipeline(id))
    else {
        *prepared = Prepared::default();
        return;
    };
    let Some(output) = &sources.scratch.buffer else {
        *prepared = Prepared::default();
        return;
    };
    let Some(pose_changed) = sources
        .collect(&mut current)
        .filter(|_| !current.is_empty())
    else {
        *prepared = Prepared::default();
        return;
    };
    if prepared.output != Some(output.id()) || prepared.inputs != *current {
        let Some(batches) = gpu.rebuild(&current, &sources, output) else {
            *prepared = Prepared::default();
            return;
        };
        if cfg!(feature = "experimental-multi-draw") {
            prepared.by_entity.clear();
            prepared.by_entity.extend(
                current
                    .iter()
                    .enumerate()
                    .map(|(i, input)| (input.entity, i)),
            );
        }
        prepared.batches = batches;
        prepared.output = Some(output.id());
        std::mem::swap(&mut prepared.inputs, &mut current);
    } else if !pose_changed && prepared.kernel == Some(kernel.id()) {
        trace!("Reusing posed voxel centres");
        return;
    }

    let mut encoder = gpu.device.create_command_encoder(&default());
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(kernel);
        for batch in prepared.batches.values() {
            pass.set_bind_group(0, &batch.compute, &[]);
            pass.dispatch_workgroups(batch.count, 1, 1);
        }
    }
    // Queue submission flushes pending point and pose writes first. The render
    // schedule submits all camera passes afterwards on the same queue.
    gpu.queue.submit([encoder.finish()]);
    prepared.kernel = Some(kernel.id());
    #[cfg(test)]
    {
        prepared.submissions += 1;
    }
    trace!(
        "Skinned {} voxel characters in {} groups",
        prepared.inputs.len(),
        prepared.batches.len()
    );
}
