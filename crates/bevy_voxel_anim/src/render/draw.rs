//! Bind the character and point data and submit the surface and outline together.
use super::{BillboardBuffers, VoxelBindGroups, characters, shared_index_buffer};
#[cfg(feature = "experimental-compute-skinning")]
use super::{indirect, skinning};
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
        render_phase::{PhaseItem, RenderCommand, RenderCommandResult, TrackedRenderPass},
        storage::GpuShaderBuffer,
    },
};

#[cfg(not(feature = "experimental-compute-skinning"))]
pub(super) type DrawBillboard = (
    bevy::render::render_phase::SetItemPipeline,
    BillboardCommands,
);
#[cfg(feature = "experimental-compute-skinning")]
pub(super) type DrawBillboard = BillboardCommands;

type BillboardCommands = (
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    DrawCharacter,
);

pub(super) struct DrawCharacter;

#[derive(SystemParam)]
pub(super) struct DrawBindings<'w> {
    direct: Res<'w, VoxelBindGroups>,
    audit: Res<'w, super::status::Audit>,
    #[cfg(feature = "experimental-compute-skinning")]
    skinning: skinning::DrawState<'w>,
    #[cfg(feature = "experimental-compute-skinning")]
    indirect: Res<'w, indirect::DrawGroups>,
    #[cfg(feature = "experimental-multi-draw")]
    gpu: Option<Res<'w, indirect::gpu::Commands>>,
}

#[derive(bevy::ecs::query::QueryData)]
pub(super) struct DrawView {
    entity: Entity,
    capture: Option<Read<BillboardCapture>>,
    #[cfg(feature = "experimental-compute-skinning")]
    no_indirect: Has<bevy::render::view::NoIndirectDrawing>,
}

#[cfg(feature = "experimental-multi-draw")]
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
        #[cfg(feature = "experimental-multi-draw")]
        if submit_gpu(view.entity, counts, groups.gpu, pass) {
            return RenderCommandResult::Success;
        }
        #[cfg(feature = "experimental-compute-skinning")]
        let candidate = if counts.is_some_and(super::status::Counts::indirect) && !view.no_indirect
        {
            let run = groups
                .indirect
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
        #[cfg(feature = "experimental-compute-skinning")]
        // Until compaction succeeds the CPU bin may include slots skipped by the GPU.
        let Some((group, posed_pipeline)) = groups.skinning.select(
            draw,
            pass,
            (page, poses.buffer.id()),
            group,
            counts.is_some_and(super::status::Counts::gpu),
        ) else {
            return RenderCommandResult::Skip;
        };
        pass.set_bind_group(3, group, &[]);
        pass.set_bind_group(2, character.group, &[]);
        pass.set_index_buffer(buffer.slice(..), format);
        #[cfg(feature = "experimental-compute-skinning")]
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
        #[cfg(feature = "experimental-compute-skinning")]
        trace!(
            "Direct voxel draw view={:?} main={:?} slot={} index_count={count}",
            view.entity,
            draw.main_entity(),
            character.instances.start / 2
        );
        #[cfg(feature = "experimental-compute-skinning")]
        let path = if posed_pipeline.is_some() {
            crate::VoxelPath::ComputeDirect
        } else {
            crate::VoxelPath::VertexDirect
        };
        #[cfg(not(feature = "experimental-compute-skinning"))]
        let path = crate::VoxelPath::VertexDirect;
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
