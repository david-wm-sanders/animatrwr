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
    surfaces: Option<Res<'w, super::surface::Surfaces>>,
    indirect: Option<Res<'w, indirect::DrawGroups>>,
    gpu: Option<Res<'w, indirect::gpu::Commands>>,
}

#[derive(bevy::ecs::query::QueryData)]
pub(super) struct DrawView {
    entity: Entity,
    capture: Option<Read<BillboardCapture>>,
    no_indirect: Has<bevy::render::view::NoIndirectDrawing>,
}

impl<'w> DrawBindings<'w> {
    // Leave the cached phase entry and skinning job intact when a private
    // pass or a GPU-built batch handles this draw.
    fn handled_elsewhere(
        &mut self,
        view: Entity,
        draw: Entity,
        pass: &mut TrackedRenderPass<'w>,
    ) -> bool {
        #[cfg(test)]
        if self
            .indirect
            .as_deref()
            .is_some_and(|groups| groups.atlas_view == Some(view))
        {
            return true;
        }
        if self
            .surfaces
            .as_deref()
            .is_some_and(|s| s.diverts(view, draw))
        {
            return true;
        }
        if let Some(commands) = self.gpu.take()
            && let Some(counts) = self.audit.view(view).filter(|c| c.gpu())
            && let Some(calls) = commands.into_inner().submit(view, pass)
        {
            counts.record_gpu(calls);
            return true;
        }
        false
    }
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
        (characters, indices, uploads, mut groups, pages): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        if groups.handled_elsewhere(view.entity, draw.entity(), pass) {
            return RenderCommandResult::Success;
        }
        let counts = groups.audit.view(view.entity);
        let candidate = groups
            .indirect
            .filter(|_| !view.no_indirect && counts.is_some_and(super::status::Counts::indirect))
            .and_then(|groups| groups.into_inner().lookup(view.entity, draw.main_entity()));
        if candidate.as_ref().is_some_and(indirect::Group::covered) {
            return RenderCommandResult::Success;
        }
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
        let (group, pipeline, posed_pipeline) = if !counts.is_some_and(super::status::Counts::gpu)
            && let Some(state) = groups.skinning
            && let Some((binding, pipeline)) = state.posed_binding(id, (page, poses.buffer.id()))
        {
            (binding, pipeline, Some(pipeline.id()))
        } else {
            let Some(pipeline) = groups.cache.into_inner().get_render_pipeline(id) else {
                return RenderCommandResult::Skip;
            };
            (group, pipeline, None)
        };
        // Only bind a remap for a validated indirect leader. A direct
        // fallback draws the entire model and needs the original layout.
        let candidate = candidate.filter(|run| {
            posed_pipeline.is_some_and(|pipeline| {
                run.leads(
                    draw.main_entity(),
                    indirect::DrawKey {
                        view: view.entity,
                        pipeline,
                        indices: buffer.id(),
                        format,
                        characters: character.group.id(),
                        posed: group.id(),
                    },
                )
            })
        });
        let rows = character.group;
        let (pipeline, rows) = candidate
            .as_ref()
            .and_then(|run| run.compact)
            .map_or((pipeline, rows), |c| (&c.pipeline, &c.rows));
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(3, group, &[]);
        pass.set_bind_group(2, rows, &[]);
        pass.set_index_buffer(buffer.slice(..), format);
        if let Some(run) = candidate {
            run.submit(pass, view.capture);
            if let Some(counts) = counts {
                run.record(counts);
            }
            return RenderCommandResult::Success;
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
