//! Bind the character and point data and submit the surface and outline together.
use super::{
    BillboardBuffers, VoxelBindGroups, characters, indirect, shared_index_buffer, skinning,
};
use crate::{BillboardCapture, point_pool::Uploads};
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    ecs::system::{
        SystemParam, SystemParamItem,
        lifetimeless::{Read, SRes},
    },
    pbr::{SetMeshViewBindGroup, SetMeshViewBindingArrayBindGroup},
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_phase::{
            CachedRenderPipelinePhaseItem, PhaseItem, RenderCommand, RenderCommandResult,
            TrackedRenderPass,
        },
        render_resource::PipelineCache,
        storage::GpuShaderBuffer,
    },
};

pub(super) type DrawBillboard = (
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    DrawCharacter,
);

pub(super) struct DrawCharacter;

#[derive(SystemParam)]
pub(super) struct DrawBindings<'w> {
    direct: Res<'w, VoxelBindGroups>,
    audit: Res<'w, super::status::Audit>,
    cache: Res<'w, PipelineCache>,
    skinning: Option<skinning::DrawState<'w>>,
    indirect: Option<Res<'w, indirect::DrawGroups>>,
    gpu: Option<Res<'w, indirect::gpu::Commands>>,
}

#[derive(bevy::ecs::query::QueryData)]
pub(super) struct DrawView {
    entity: Entity,
    capture: Option<Read<BillboardCapture>>,
    no_indirect: Has<bevy::render::view::NoIndirectDrawing>,
}

fn submit_gpu<'w>(
    view: Entity,
    counts: Option<&super::status::Counts>,
    commands: Option<Res<'w, indirect::gpu::Commands>>,
    pass: &mut TrackedRenderPass<'w>,
) -> bool {
    if let Some(counts) = counts.filter(|c| c.gpu())
        && let Some(commands) = commands
        && let Some(calls) = commands.into_inner().submit(view, pass)
    {
        counts.record_gpu(calls);
        return true;
    }
    false
}

impl RenderCommand<Opaque3d> for DrawCharacter {
    type Param = (
        SRes<characters::CharacterTable>,
        SRes<shared_index_buffer::SharedIndexBuffer>,
        SRes<Uploads>,
        DrawBindings<'static>,
        SRes<RenderAssets<GpuShaderBuffer>>,
    );
    type ViewQuery = DrawView;
    type ItemQuery = Read<BillboardBuffers>;

    fn render<'w>(
        draw: &Opaque3d,
        view: DrawViewItem<'w, '_>,
        item: Option<&'w BillboardBuffers>,
        (characters, indices, uploads, groups, pages): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let counts = groups.audit.view(view.entity);
        if submit_gpu(view.entity, counts, groups.gpu, pass) {
            return RenderCommandResult::Success;
        }
        let candidate = if counts.is_some_and(super::status::Counts::indirect)
            && !view.no_indirect
            && let Some(indirect) = groups.indirect
        {
            let run = indirect
                .into_inner()
                .lookup(view.entity, draw.main_entity());
            if let Some(group) = &run
                && group.covered()
            {
                return RenderCommandResult::Success;
            }
            run
        } else {
            None
        };
        let (Some(buffers), Some(character)) = (item, characters.into_inner().draw(draw.entity()))
        else {
            return RenderCommandResult::Skip;
        };
        let (Some(page), Some(poses)) = (
            uploads.ready_page(&buffers.points, &pages),
            pages.get(&buffers.poses),
        ) else {
            return RenderCommandResult::Skip;
        };
        if u64::from(character.pose_slot)
            >= poses.buffer.size() / size_of::<crate::poses::Pose>() as u64
        {
            return RenderCommandResult::Skip;
        }
        let Some((buffer, format, count)) =
            indices.into_inner().prefix(buffers.points.point_count())
        else {
            return RenderCommandResult::Skip;
        };
        let Some(group) = groups.direct.into_inner().get(page, poses.buffer.id()) else {
            return RenderCommandResult::Skip;
        };
        // Until compaction succeeds the CPU bin may include slots skipped by the GPU.
        let id = draw.cached_pipeline();
        let (group, posed_pipeline) = if !counts.is_some_and(super::status::Counts::gpu)
            && let Some(state) = groups.skinning
            && let Some((binding, pipeline)) = state.posed_binding(id, (page, poses.buffer.id()))
        {
            pass.set_render_pipeline(pipeline);
            (binding, Some(pipeline.id()))
        } else {
            let Some(pipeline) = groups.cache.into_inner().get_render_pipeline(id) else {
                return RenderCommandResult::Skip;
            };
            pass.set_render_pipeline(pipeline);
            (group, None)
        };
        pass.set_bind_group(3, group, &[]);
        pass.set_bind_group(2, character.group, &[]);
        pass.set_index_buffer(buffer.slice(..), format);
        if let (Some(run), Some(pipeline)) = (candidate, posed_pipeline) {
            let key = indirect::DrawKey {
                view: view.entity,
                pipeline,
                indices: buffer.id(),
                format,
                characters: character.group.id(),
                posed: group.id(),
            };
            if run.submit(pass, draw.main_entity(), key, view.capture) {
                if let Some(counts) = counts {
                    counts.record(crate::VoxelPath::ComputeIndirect, run.count());
                }
                return RenderCommandResult::Success;
            }
        }
        trace!(
            "Direct voxel draw view={:?} main={:?} slot={} index_count={count}",
            view.entity,
            draw.main_entity(),
            character.instances.start / 2
        );
        let path = if posed_pipeline.is_some() {
            crate::VoxelPath::ComputeDirect
        } else {
            crate::VoxelPath::VertexDirect
        };
        if counts.is_some_and(|counts| !counts.permits(path)) {
            return RenderCommandResult::Skip;
        }
        pass.draw_indexed(0..count, 0, character.instances);
        if let Some(counts) = counts {
            counts.record(path, 1);
        }
        if let Some(capture) = view.capture {
            capture.record(draw.main_entity().id());
        }
        RenderCommandResult::Success
    }
}
