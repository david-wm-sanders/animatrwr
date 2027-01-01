//! Candidate multi-draw runs in the exact order of Bevy's opaque non-mesh draws.
//! Only the first item submits a run. The remaining phase items check its result.
pub(super) mod gpu;
pub(super) mod hybrid;
pub(crate) mod standard;

use super::skinning::DrawState;
use crate::BillboardCapture;
use crate::render::{
    DrawBillboard,
    instances::{self, CloudInstanceTable},
    shared_index_buffer::SharedIndexBuffer,
};
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    platform::collections::HashMap,
    prelude::*,
    render::{
        GpuResourceAppExt,
        render_phase::{DrawFunctions, TrackedRenderPass, ViewBinnedRenderPhases},
        render_resource::{
            BindGroupId, Buffer, BufferId, BufferUsages, DownlevelFlags, DrawIndexedIndirectArgs,
            IndexFormat, RawBufferVec, RenderPipelineId,
        },
        renderer::{RenderAdapter, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
        settings::WgpuFeatures,
        sync_world::MainEntity,
        view::{ExtractedView, NoIndirectDrawing},
    },
};
use core::{
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<DrawGroups>().add_systems(
        RenderGraph,
        (prepare, upload).chain().in_set(RenderGraphSystems::Begin),
    );
}

/// CPU-counted multi-draw can work without GPU count support. In that case
/// wgpu may lower a batch to individual indirect calls.
use crate::VoxelIndirectSupport as MultiDrawSupport;

impl MultiDrawSupport {
    pub(super) fn detect(flags: DownlevelFlags, enabled: WgpuFeatures) -> Self {
        // A non-zero first instance selects the instance row and its centre offset.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DrawKey {
    pub(super) view: Entity,
    pub(super) pipeline: RenderPipelineId,
    pub(super) indices: BufferId,
    pub(super) format: IndexFormat,
    pub(super) instance_group: BindGroupId,
    // Canonical binding for the point page, posed centres and slot offsets.
    pub(super) posed: BindGroupId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Member {
    pub(super) main: MainEntity,
    pub(super) slot: u32,
    pub(super) index_count: u32,
}

// A render command only has shared access to its resources. Record success
// per run so a skipped leader cannot suppress the remaining direct draws.
struct Run {
    key: DrawKey,
    range: Range<usize>,
    submitted: AtomicBool,
}

pub(super) struct Group<'a> {
    run: &'a Run,
    members: &'a [Member],
    buffer: &'a Buffer,
    pub(super) compact: Option<&'a hybrid::Ready>,
    count: u32,
}

impl<'a> Group<'a> {
    pub(super) fn record(&self, counts: &super::status::Counts) {
        counts.record(crate::VoxelPath::ComputeIndirect, self.count);
        if self.compact.is_some() {
            counts.record_compacted(self.count);
        }
    }

    pub(super) fn covered(&self) -> bool {
        self.run.submitted.load(Ordering::Relaxed)
    }

    pub(super) fn leads(&self, main: MainEntity, key: DrawKey) -> bool {
        self.run.key == key && self.members[0].main == main
    }

    pub(super) fn submit(
        &self,
        pass: &mut TrackedRenderPass<'a>,
        capture: Option<&BillboardCapture>,
    ) {
        let offset = (self.run.range.start * ARGUMENT_BYTES) as u64;
        pass.multi_draw_indexed_indirect(self.buffer, offset, self.count);
        self.record_submission(capture);
        trace!(
            "Submitted voxel multi-draw view={:?} offset={offset} count={}",
            self.run.key.view, self.count
        );
    }

    fn record_submission(&self, capture: Option<&BillboardCapture>) {
        self.run.submitted.store(true, Ordering::Relaxed);
        if let Some(capture) = capture {
            for member in self.members {
                capture.record(member.main.id());
            }
        }
    }
}

#[derive(Resource)]
pub(super) struct DrawGroups {
    support: MultiDrawSupport,
    runs: Vec<Run>,
    by_draw: HashMap<(Entity, MainEntity), usize>,
    members: Vec<Member>,
    arguments: RawBufferVec<DrawIndexedIndirectArgs>,
    compact: Option<hybrid::Ready>,
    #[cfg(test)]
    pub(super) atlas_view: Option<Entity>,
}

const ARGUMENT_BYTES: usize = size_of::<DrawIndexedIndirectArgs>();
const _: () = assert!(ARGUMENT_BYTES == 20);

impl FromWorld for DrawGroups {
    fn from_world(world: &mut World) -> Self {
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
        Self::new(multi_draw)
    }
}

impl DrawGroups {
    fn new(support: MultiDrawSupport) -> Self {
        let mut usage = BufferUsages::INDIRECT;
        if cfg!(test) {
            usage |= BufferUsages::COPY_SRC;
        }
        let mut arguments = RawBufferVec::new(usage);
        arguments.set_label(Some("voxel indexed draw arguments"));
        Self {
            support,
            runs: Vec::new(),
            by_draw: HashMap::default(),
            members: Vec::new(),
            arguments,
            compact: None,
            #[cfg(test)]
            atlas_view: None,
        }
    }
}

impl Member {
    fn argument(&self) -> Option<DrawIndexedIndirectArgs> {
        // SharedIndexBuffer::prefix checked the six indices per point against
        // the current allocation. Use the same layer range as draw_indexed.
        let layers = instances::draw_instances(self.slot)?;
        Some(DrawIndexedIndirectArgs {
            index_count: self.index_count,
            instance_count: layers.end - layers.start,
            first_index: 0,
            base_vertex: 0,
            first_instance: layers.start,
        })
    }
}

impl DrawGroups {
    // The headless atlas trial takes a complete single view before High
    // builds a shared visibility mask. Preserve the opaque phase's tie order.
    #[cfg(test)]
    pub(super) fn atlas_runs(&self, camera: Entity) -> Option<Vec<&[Member]>> {
        self.runs
            .iter()
            .map(|run| (run.key.view == camera).then(|| &self.members[run.range.clone()]))
            .collect()
    }

    #[cfg(test)]
    pub(super) fn divert_to_atlas(&mut self, camera: Entity) {
        self.atlas_view = Some(camera);
        self.members.clear();
        self.runs.clear();
    }

    pub(super) fn lookup(&self, view: Entity, main: MainEntity) -> Option<Group<'_>> {
        let run = self.runs.get(*self.by_draw.get(&(view, main))?)?;
        let members = self.members.get(run.range.clone())?;
        let buffer = self
            .compact
            .as_ref()
            .map(|c| &c.commands)
            .or_else(|| self.arguments.buffer());
        Some(Group {
            run,
            members,
            buffer: buffer?,
            compact: self.compact.as_ref(),
            count: u32::try_from(members.len()).ok()?,
        })
    }

    // Each run addresses the same half-open range in members and arguments.
    // GPU capacity can exceed this frame's length after a view disappears.
    fn index_runs(&mut self, max_bytes: u64) -> Option<usize> {
        let mut cursor = 0;
        self.by_draw.clear();
        let bytes = self.members.len().checked_mul(ARGUMENT_BYTES)?;
        if bytes as u64 > max_bytes {
            return None;
        }
        for (index, run) in self.runs.iter_mut().enumerate() {
            *run.submitted.get_mut() = false;
            let key = &run.key;
            let range = &run.range;
            let members = self.members.get(range.clone())?;
            if members.is_empty() || range.start != cursor {
                return None;
            }
            let count = u32::try_from(members.len()).ok()?;
            let offset = range.start * ARGUMENT_BYTES;
            for member in members {
                if self
                    .by_draw
                    .insert((key.view, member.main), index)
                    .is_some()
                {
                    return None;
                }
            }
            cursor = range.end;
            trace!("Voxel draw group {key:?} offset={offset} count={count} members={members:?}");
        }
        (cursor == self.members.len()).then_some(bytes)
    }

    fn encode(&mut self, max_bytes: u64) -> Option<usize> {
        self.arguments.clear();
        let bytes = self.index_runs(max_bytes)?;
        for member in &self.members {
            self.arguments.push(member.argument()?);
        }
        Some(bytes)
    }

    fn upload(&mut self, device: &RenderDevice, queue: &RenderQueue) {
        let Some(bytes) = self.encode(device.limits().max_buffer_size) else {
            // A partial list must never suppress a direct draw.
            self.arguments.clear();
            self.by_draw.clear();
            self.runs.clear();
            self.members.clear();
            warn_once!("Invalid or oversized voxel draw arguments, retaining direct draws");
            return;
        };
        if bytes > 0 {
            self.arguments.write_buffer(device, queue);
            trace!("Uploaded {bytes} bytes of voxel indexed draw arguments");
        }
    }

    // Never join across bins, even if a different draw function between them
    // uses none of our resources. A missing or direct-only item also ends a run.
    fn append_bin(&mut self, items: impl Iterator<Item = Option<(DrawKey, Member)>>) {
        let mut contiguous = false;
        for item in items {
            let Some((key, member)) = item else {
                contiguous = false;
                continue;
            };
            let index = self.members.len();
            self.members.push(member);
            if contiguous
                && let Some(run) = self.runs.last_mut()
                && run.key == key
            {
                run.range.end += 1;
            } else {
                self.runs.push(Run {
                    key,
                    range: index..index + 1,
                    submitted: AtomicBool::new(false),
                });
            }
            contiguous = true;
        }
    }
}

fn prepare(
    phases: Res<ViewBinnedRenderPhases<Opaque3d>>,
    functions: Res<DrawFunctions<Opaque3d>>,
    views: Query<(Entity, &ExtractedView, Has<NoIndirectDrawing>)>,
    state: DrawState,
    geometry: (Res<CloudInstanceTable>, Res<SharedIndexBuffer>),
    mut groups: ResMut<DrawGroups>,
    surfaces: Res<super::surface::Surfaces>,
) {
    let (table, indices) = geometry;
    groups.members.clear();
    groups.runs.clear();
    #[cfg(test)]
    {
        groups.atlas_view = None;
    }
    if !state.has_batches() {
        return;
    }
    let draw = functions.read().id::<DrawBillboard>();
    for (view, camera, no_indirect) in &views {
        if groups.support.for_view(no_indirect) == MultiDrawSupport::DirectOnly {
            continue;
        }
        let Some(phase) = phases.get(&camera.retained_view_entity) else {
            continue;
        };
        // Mirror BinnedRenderPhase::render_non_meshes. Visibility, dispatch
        // and slot order can all differ from the depth-tie order here.
        for ((batch, _), bin) in &phase.non_mesh_items {
            if batch.draw_function != draw {
                continue;
            }
            let Some(pipeline) = state.posed_pipeline(batch.pipeline) else {
                continue;
            };
            groups.append_bin(bin.entities.iter().map(|(&main, &entity)| {
                // Exclude private and hidden draws before both indirect
                // batching and High's visibility/occluder dispatch.
                if surfaces.diverts(view, entity) {
                    return None;
                }
                let posed = state.posed_draw(entity)?;
                let instance = table.draw(entity)?;
                let (buffer, format, index_count) = indices.prefix(posed.point_count)?;
                let key = DrawKey {
                    view,
                    pipeline,
                    indices: buffer.id(),
                    format,
                    instance_group: instance.group.id(),
                    posed: posed.binding,
                };
                Some((
                    key,
                    Member {
                        main,
                        slot: posed.slot,
                        index_count,
                    },
                ))
            }));
        }
    }
}

fn upload(mut groups: ResMut<DrawGroups>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    groups.upload(&device, &queue);
}

#[cfg(test)]
mod tests;
