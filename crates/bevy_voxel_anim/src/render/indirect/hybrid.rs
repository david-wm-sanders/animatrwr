//! Benchmark only. Use the CPU-counted runs, but let compute write each
//! member's index count and the original point numbers behind that prefix.
use super::{DrawGroups, DrawState, Member};
use crate::render::{
    Character,
    characters::CharacterTable,
    diagnostics::{
        compaction::{self, Compaction, Job},
        visibility,
    },
    skinning::SkinningScratch,
};
use bevy::{
    prelude::*,
    render::{
        GpuResourceAppExt,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer,
            BufferDescriptor, BufferUsages, CachedRenderPipelineId, ComputePipeline, PipelineCache,
            RenderPipeline, ShaderStages, binding_types::storage_buffer_read_only,
        },
        renderer::{
            PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue,
        },
        view::ExtractedView,
    },
};
use std::ops::Range;

pub(in crate::render) fn register(app: &mut SubApp) {
    // Replace the CPU argument upload. With no compacted pipeline ready the
    // strict benchmark reports missing draws rather than timing a fallback.
    app.init_gpu_resource::<DrawGroups>()
        .init_gpu_resource::<Hybrid>()
        .add_systems(
            RenderGraph,
            (super::prepare, dispatch)
                .chain()
                .in_set(RenderGraphSystems::Begin)
                .before(RenderGraphSystems::Render),
        );
}

pub(in crate::render) struct Ready {
    pub(in crate::render) pipeline: RenderPipeline,
    pub(in crate::render) rows: BindGroup,
    pub(super) commands: Buffer,
}

#[derive(Resource)]
struct Hybrid {
    layout: BindGroupLayoutDescriptor,
    variant: Option<(CachedRenderPipelineId, CachedRenderPipelineId)>,
    visible: ComputePipeline,
    compact: ComputePipeline,
    jobs: Vec<Job>,
    buffers: Option<Compaction>,
    scratch: Option<Buffer>,
}

impl FromWorld for Hybrid {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        Self {
            layout: BindGroupLayoutDescriptor::new(
                "Compacted character points",
                &BindGroupLayoutEntries::with_indices(
                    ShaderStages::VERTEX,
                    (
                        (0, storage_buffer_read_only::<Character>(false)),
                        (3, storage_buffer_read_only::<u32>(false)),
                    ),
                ),
            ),
            variant: None,
            visible: visibility::pipeline(device),
            compact: compaction::pipeline(device),
            jobs: Vec::new(),
            buffers: None,
            scratch: None,
        }
    }
}

impl Hybrid {
    fn variant(
        &mut self,
        cache: &PipelineCache,
        base: CachedRenderPipelineId,
    ) -> Option<RenderPipeline> {
        if self.variant.is_none_or(|(old, _)| old != base) {
            let mut desc = cache.get_render_pipeline_descriptor(base).clone();
            assert_eq!(desc.multisample.count, 4, "compaction needs 4x MSAA");
            desc.layout[2] = self.layout.clone();
            desc.vertex.shader_defs.push("COMPACTED_POINTS".into());
            desc.label = Some("Compacted voxel billboards".into());
            self.variant = Some((base, cache.queue_render_pipeline(desc)));
        }
        cache.get_render_pipeline(self.variant?.1).cloned()
    }

    fn prepare_buffers(
        &mut self,
        device: &RenderDevice,
        queue: &RenderQueue,
        size: UVec2,
        members: &[Member],
        ranges: &[Range<u32>],
    ) {
        let (capacity, words) = plan(&mut self.jobs, size, members, ranges);
        if let Some(buffers) = &mut self.buffers {
            buffers.refresh(device, queue, &self.jobs, capacity);
        } else {
            self.buffers = Some(Compaction::new(device, &self.jobs, capacity));
        }
        let bytes = u64::from(words) * 4;
        if self.scratch.as_ref().is_none_or(|b| b.size() < bytes) {
            self.scratch = Some(device.create_buffer(&BufferDescriptor {
                label: Some("Nearest depths and per-character point masks"),
                size: bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
    }
}

// The job order must be identical to the opaque draw order. Centre offsets
// follow slot order instead, and each mask starts at a fresh word.
fn plan(
    jobs: &mut Vec<Job>,
    size: UVec2,
    members: &[Member],
    ranges: &[Range<u32>],
) -> (usize, u32) {
    jobs.clear();
    let mut words = size.x * size.y * 4;
    let mut capacity = 0;
    for member in members {
        let span = &ranges[member.slot as usize];
        let count = member.index_count / 6;
        assert_eq!(span.end - span.start, count);
        jobs.push(Job {
            slot: member.slot,
            count,
            centre_start: span.start,
            coverage_start: 0,
            mask_start: words,
        });
        words += count.div_ceil(32);
        capacity = capacity.max(span.end);
    }
    (capacity as usize, words)
}

fn dispatch(
    mut groups: ResMut<DrawGroups>,
    mut hybrid: ResMut<Hybrid>,
    state: DrawState,
    views: Query<&ExtractedView>,
    (table, skinning): (Res<CharacterTable>, Res<SkinningScratch>),
    (device, queue, cache): (Res<RenderDevice>, Res<RenderQueue>, Res<PipelineCache>),
    mut pending: ResMut<PendingCommandBuffers>,
) {
    groups.compact = None;
    groups.by_draw.clear();
    let Some(key) = groups.runs.first().map(|r| r.key) else {
        return;
    };
    assert!(
        groups
            .runs
            .iter()
            .all(|r| r.key.view == key.view && r.key.pipeline == key.pipeline),
        "point compaction is limited to one LAB BENCH camera and pipeline"
    );
    let Ok(view) = views.get(key.view) else {
        return;
    };
    let Some(base) = state.posed_id(key.pipeline) else {
        return;
    };
    let Some(pipeline) = hybrid.variant(&cache, base) else {
        return;
    };
    let Some((centres, ranges)) = skinning.posed_centres() else {
        return;
    };
    let Some(rows) = table.probe_buffer() else {
        return;
    };
    if groups.index_runs(device.limits().max_buffer_size).is_none() {
        groups.by_draw.clear();
        return;
    }
    let hybrid = hybrid.into_inner();
    hybrid.prepare_buffers(&device, &queue, view.viewport.zw(), &groups.members, ranges);
    let (Some(scratch), Some(compact)) = (&hybrid.scratch, &hybrid.buffers) else {
        return;
    };
    let mut enc = device.create_command_encoder(&default());
    enc.clear_buffer(scratch, 0, None);
    visibility::Dispatch {
        device: &device,
        view,
        rows,
        centres,
        scratch,
        compact,
    }
    .record(&mut enc, &hybrid.visible, &hybrid.jobs);
    compact.dispatch(&device, &mut enc, &hybrid.compact, scratch);
    pending.push_encoder(enc, "voxel visibility and compaction");
    groups.compact = Some(Ready {
        pipeline,
        rows: device.create_bind_group(
            "Compacted character points",
            &cache.get_bind_group_layout(&hybrid.layout),
            &BindGroupEntries::with_indices((
                (0, rows.as_entire_binding()),
                (3, compact.remap.as_entire_binding()),
            )),
        ),
        commands: compact.commands.clone(),
    });
}

#[test]
fn point_masks_follow_draw_order_and_rebuild_after_a_shrink() {
    let member = |slot, points: u32| Member {
        main: Entity::from_bits(1).into(),
        slot,
        index_count: points * 6,
    };
    let mut jobs = Vec::new();
    let spans = [0..31, 0..0, 31..64];
    let size = UVec2::new(8, 4);
    assert_eq!(
        plan(&mut jobs, size, &[member(2, 33), member(0, 31)], &spans),
        (64, 131)
    );
    assert_eq!((jobs[0].centre_start, jobs[0].mask_start), (31, 128));
    assert_eq!((jobs[1].centre_start, jobs[1].mask_start), (0, 130));
    assert_eq!(plan(&mut jobs, size, &[member(0, 31)], &spans), (31, 129));
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].mask_start, 128);
}
