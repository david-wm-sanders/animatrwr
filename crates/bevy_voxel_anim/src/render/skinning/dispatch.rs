//! Group visible characters by the GPU buffers they actually address. A frame
//! can use the posed pipeline only after all its groups have been recorded.
#[cfg(test)]
mod tests;

use super::{SkinningScratch, instances};
use crate::{
    VoxelBindGroups,
    point_buffer::VoxelPoint8,
    point_pool::Uploads,
    poses::Pose,
    render::{BillboardPipeline, POSE_SLOT_MASK, compute::ComputeEncoder},
};
use bevy::{
    ecs::{entity::EntityHashMap, system::SystemParam},
    pbr::MeshPipelineKey,
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_asset::{ExtractedAssets, RenderAssets},
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupId, BindGroupLayoutDescriptor,
            BindGroupLayoutEntries, Buffer, BufferId, BufferInitDescriptor, BufferUsages,
            CachedComputePipelineId, CachedRenderPipelineId, ComputePipelineDescriptor,
            ComputePipelineId, DynamicBindGroupEntries, DynamicBindGroupLayoutEntries,
            PipelineCache, RenderPipeline, RenderPipelineDescriptor, RenderPipelineId,
            ShaderStages, SpecializedRenderPipeline,
            binding_types::{storage_buffer, storage_buffer_read_only},
        },
        renderer::{RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
};

type Pair = (BufferId, BufferId);

#[derive(Resource)]
pub(in crate::render) struct Pipelines {
    compute: Option<CachedComputePipelineId>,
    compute_layout: BindGroupLayoutDescriptor,
    draw_layout: BindGroupLayoutDescriptor,
    variants: HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
}

impl FromWorld for Pipelines {
    fn from_world(world: &mut World) -> Self {
        let request = world.resource::<crate::VoxelRenderPreferences>();
        let shader = (super::device_limit(world) > 0).then(|| {
            world
                .resource::<AssetServer>()
                .load("embedded://bevy_voxel_anim/skin_centres.wesl")
        });
        Self::new(
            world.resource::<PipelineCache>(),
            shader,
            request.gpu_visibility(),
        )
    }
}

impl Pipelines {
    fn new(cache: &PipelineCache, shader: Option<Handle<Shader>>, masked: bool) -> Self {
        let jobs = if masked {
            storage_buffer_read_only::<[u32; 5]>(false)
        } else {
            storage_buffer_read_only::<UVec4>(false)
        };
        let mut entries = DynamicBindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                storage_buffer_read_only::<VoxelPoint8>(false),
                storage_buffer_read_only::<Pose>(false),
                jobs,
                storage_buffer::<Vec4>(false),
            ),
        );
        let mut shader_defs = Vec::new();
        if masked {
            entries = entries.extend_sequential((storage_buffer_read_only::<u32>(false),));
            shader_defs.push("MASKED_SKINNING".into());
        }
        let compute_layout = BindGroupLayoutDescriptor::new("voxel centre skinning", &entries);
        let draw_layout = BindGroupLayoutDescriptor::new(
            "voxel posed billboards",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::VERTEX,
                (
                    storage_buffer_read_only::<VoxelPoint8>(false),
                    storage_buffer_read_only::<Vec4>(false),
                    storage_buffer_read_only::<u32>(false),
                ),
            ),
        );
        let compute = shader.map(|shader| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some("skin voxel centres".into()),
                layout: vec![compute_layout.clone()],
                shader_defs,
                shader,
                ..default()
            })
        });
        Self {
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

    pub(in crate::render) fn posed_descriptor(
        &self,
        pipeline: &BillboardPipeline,
        key: MeshPipelineKey,
    ) -> RenderPipelineDescriptor {
        let mut descriptor = pipeline.specialize(key);
        descriptor.label = Some("voxel posed billboards".into());
        descriptor.layout[3] = self.draw_layout.clone();
        descriptor.vertex.shader_defs.push("POSED_CENTRES".into());
        descriptor
    }

    pub(in crate::render) fn specialize(
        &mut self,
        cache: &PipelineCache,
        direct: CachedRenderPipelineId,
        pipeline: &BillboardPipeline,
        key: MeshPipelineKey,
    ) {
        if self.compute.is_some() && !self.variants.contains_key(&direct) {
            let id = cache.queue_render_pipeline(self.posed_descriptor(pipeline, key));
            self.variants.insert(direct, id);
        }
    }
}

#[derive(SystemParam)]
pub(in crate::render) struct DrawState<'w> {
    cache: Res<'w, PipelineCache>,
    pipelines: Res<'w, Pipelines>,
    prepared: Res<'w, Prepared>,
}

/// Draw metadata for a validated input in the current batch.
pub(in crate::render) struct PosedDraw {
    pub(in crate::render) slot: u32,
    pub(in crate::render) point_count: usize,
    pub(in crate::render) binding: BindGroupId,
}

impl<'w> DrawState<'w> {
    /// Compute/direct prepares batches by buffer pair without the indirect
    /// path's per-entity lookup. The probe replays those same batches.
    #[cfg(feature = "visibility-probe")]
    pub(in crate::render) fn probe_binding(&self, pair: Pair) -> Option<&BindGroup> {
        Some(&self.prepared.batches.get(&pair)?.draw)
    }

    /// Let the opt-in replay clone the actual posed layout and shader definitions.
    #[cfg(feature = "visibility-probe")]
    pub(in crate::render) fn probe_variant(
        &self,
        direct: CachedRenderPipelineId,
    ) -> Option<CachedRenderPipelineId> {
        self.pipelines.variants.get(&direct).copied()
    }

    pub(in crate::render) fn posed_id(
        &self,
        pipeline: RenderPipelineId,
    ) -> Option<CachedRenderPipelineId> {
        self.pipelines.variants.values().copied().find(|id| {
            self.cache
                .get_render_pipeline(*id)
                .is_some_and(|p| p.id() == pipeline)
        })
    }

    pub(in crate::render) fn has_batches(&self) -> bool {
        !self.prepared.batches.is_empty()
    }

    pub(in crate::render) fn posed_pipeline(
        &self,
        direct: CachedRenderPipelineId,
    ) -> Option<RenderPipelineId> {
        Some(self.pipelines.posed_pipeline(&self.cache, direct)?.id())
    }

    pub(in crate::render) fn pipeline(
        &self,
        direct: CachedRenderPipelineId,
    ) -> Option<&RenderPipeline> {
        self.pipelines.posed_pipeline(&self.cache, direct)
    }

    pub(in crate::render) fn binding(&self, entity: Entity) -> Option<&BindGroup> {
        let input = self
            .prepared
            .inputs
            .get(*self.prepared.by_entity.get(&entity)?)?;
        Some(&self.prepared.batches.get(&input.pair)?.draw)
    }

    pub(in crate::render) fn posed_draw(&self, entity: Entity) -> Option<PosedDraw> {
        let input = self
            .prepared
            .inputs
            .get(*self.prepared.by_entity.get(&entity)?)?;
        Some(PosedDraw {
            slot: input.slot,
            point_count: input.job.z as usize,
            binding: self.prepared.batches.get(&input.pair)?.draw.id(),
        })
    }

    pub(in crate::render) fn posed_binding(
        self,
        direct: CachedRenderPipelineId,
        pair: Pair,
    ) -> Option<(&'w BindGroup, &'w RenderPipeline)> {
        let batch = self.prepared.into_inner().batches.get(&pair)?;
        let pipeline = self
            .pipelines
            .posed_pipeline(self.cache.into_inner(), direct)?;
        Some((&batch.draw, pipeline))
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
pub(in crate::render) struct Prepared {
    pub(in crate::render) work: crate::VoxelSkinningWork,
    pub(in crate::render) issue: Option<crate::VoxelRenderIssue>,
    inputs: Vec<Input>,
    by_entity: EntityHashMap<usize>,
    output: Option<BufferId>,
    mask: Option<BufferId>,
    kernel: Option<ComputePipelineId>,
    batches: HashMap<Pair, Batch>,
    #[cfg(test)]
    submissions: usize,
}

impl Prepared {
    /// The direct path has no indirect entity table. Look up just the selected
    /// draw among this frame's validated jobs, even if several share a model.
    pub(in crate::render) fn surface_input(
        &self,
        entity: Entity,
        slot: u32,
    ) -> Option<(&BindGroup, u32)> {
        let input = self
            .inputs
            .iter()
            .find(|i| i.entity == entity && i.slot == slot)?;
        Some((&self.batches.get(&input.pair)?.draw, input.job.z))
    }
}

#[derive(SystemParam)]
pub(super) struct Sources<'w, 's> {
    draws: super::Draws<'w, 's>,
    table: Res<'w, instances::CloudInstanceTable>,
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
        for (entity, buffers) in self.draws.iter() {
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
        if self.draws.mask.is_some() {
            inputs.sort_unstable_by_key(|input| input.slot);
        }
        Some(changed)
    }
}

#[derive(SystemParam)]
pub(super) struct Gpu<'w> {
    request: Res<'w, crate::VoxelRenderPreferences>,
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
        mask: Option<&Buffer>,
    ) -> Option<HashMap<Pair, Batch>> {
        let mut jobs = HashMap::<Pair, Vec<u32>>::default();
        let words = if mask.is_some() { 5 } else { 4 };
        for input in inputs {
            let list = jobs.entry(input.pair).or_default();
            list.extend(input.job.to_array());
            if mask.is_some() {
                list.push(input.slot);
            }
        }
        let limits = self.device.limits();
        let max_bytes = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        if jobs.values().any(|list| {
            list.len() / words > limits.max_compute_workgroups_per_dimension as usize
                || size_of_val(list.as_slice()) as u64 > max_bytes
        }) || sources.scratch.ranges.len() as u64 * size_of::<u32>() as u64 > max_bytes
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
            let mut entries = DynamicBindGroupEntries::sequential((
                points.as_entire_binding(),
                poses.as_entire_binding(),
                work.as_entire_binding(),
                output.as_entire_binding(),
            ));
            if let Some(mask) = mask {
                entries = entries.extend_sequential((mask.as_entire_binding(),));
            }
            let compute = self
                .device
                .create_bind_group("skin voxel centres", &compute, &entries);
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
                    count: u32::try_from(list.len() / words).ok()?,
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
    mut pending: Option<ResMut<ComputeEncoder>>,
) {
    let Some(kernel) = gpu
        .pipelines
        .compute
        .and_then(|id| gpu.cache.get_compute_pipeline(id))
    else {
        *prepared = Prepared::default();
        return;
    };
    let visibility = sources.draws.mask.as_deref();
    let mask = visibility.and_then(|m| m.buffer.as_ref());
    if let Some(unavailable) = visibility.filter(|_| mask.is_none()) {
        *prepared = Prepared {
            issue: unavailable.issue,
            ..default()
        };
        return;
    }
    if sources.scratch.overflow {
        *prepared = Prepared {
            issue: Some(crate::VoxelRenderIssue::Capacity),
            ..default()
        };
        return;
    }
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
    let mask_id = mask.map(Buffer::id);
    if prepared.output != Some(output.id())
        || prepared.mask != mask_id
        || prepared.inputs != *current
    {
        let Some(batches) = gpu.rebuild(&current, &sources, output, mask) else {
            *prepared = Prepared {
                issue: Some(crate::VoxelRenderIssue::Capacity),
                ..default()
            };
            return;
        };
        if matches!(
            gpu.request.path(),
            crate::VoxelPath::ComputeIndirect | crate::VoxelPath::GpuIndirect
        ) {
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
        prepared.mask = mask_id;
        std::mem::swap(&mut prepared.inputs, &mut current);
    } else if !pose_changed
        && !visibility.is_some_and(|m| m.changed)
        && prepared.kernel == Some(kernel.id())
    {
        prepared.work = crate::VoxelSkinningWork::Reused;
        trace!("Reusing posed voxel centres");
        return;
    }

    ComputeEncoder::record(pending.as_deref_mut(), &gpu.queue, |commands| {
        let mut pass = commands.begin(&gpu.device).begin_compute_pass(&default());
        pass.set_pipeline(kernel);
        for batch in prepared.batches.values() {
            pass.set_bind_group(0, &batch.compute, &[]);
            pass.dispatch_workgroups(batch.count, 1, 1);
        }
    });
    prepared.kernel = Some(kernel.id());
    prepared.work = crate::VoxelSkinningWork::Dispatched(prepared.batches.len());
    prepared.issue = None;
    #[cfg(test)]
    {
        prepared.submissions += 1;
    }
    trace!(
        "Dispatched {} voxel candidates in {} groups",
        prepared.inputs.len(),
        prepared.batches.len()
    );
}
