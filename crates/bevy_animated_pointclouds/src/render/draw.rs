//! Bind the instance and point data and submit the surface and outline together.
use super::{
    BillboardBuffers, VoxelBindGroups, dither, indirect, instances, shared_index_buffer, skinning,
};
use crate::{BillboardCapture, render::upload::Uploads};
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
        render_resource::{BindGroup, BufferId, CachedRenderPipelineId, PipelineCache},
        storage::GpuShaderBuffer,
    },
};

pub(super) type DrawBillboard = (
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    DrawCloudInstance,
);

pub(super) struct DrawCloudInstance;

pub(super) type Source<'a> = (
    usize,
    (BufferId, Option<BufferId>),
    &'a BindGroup,
    CachedRenderPipelineId,
);

pub(super) fn animated_source<'a>(
    buffers: &BillboardBuffers,
    slot: u32,
    id: CachedRenderPipelineId,
    uploads: &Uploads,
    pages: &RenderAssets<GpuShaderBuffer>,
    groups: &'a VoxelBindGroups,
) -> Option<Source<'a>> {
    let page = uploads.ready_page(&buffers.points, pages)?;
    let poses = &pages.get(&buffers.poses)?.buffer;
    if u64::from(slot) >= poses.size() / size_of::<bevy_animated_pointclouds::draw::Pose>() as u64 {
        return None;
    }
    Some((
        buffers.points.point_count(),
        (page, Some(poses.id())),
        groups.get(page, poses.id())?,
        id,
    ))
}

#[derive(SystemParam)]
pub(super) struct DrawBindings<'w> {
    standard: Option<Res<'w, indirect::standard::Standard>>,
    #[cfg(feature = "static-cloud")]
    statics: Option<Res<'w, super::static_draw::Bindings>>,
    direct: Res<'w, VoxelBindGroups>,
    audit: Res<'w, super::status::Audit>,
    cache: Res<'w, PipelineCache>,
    skinning: Option<skinning::DrawState<'w>>,
    surfaces: Option<Res<'w, super::surface::Surfaces>>,
    indirect: Option<Res<'w, indirect::DrawGroups>>,
    gpu: Option<Res<'w, indirect::gpu::Commands>>,
    dithers: Option<Res<'w, dither::Views>>,
}

#[derive(bevy::ecs::query::QueryData)]
pub(super) struct DrawView {
    entity: Entity,
    capture: Option<Read<BillboardCapture>>,
    no_indirect: Has<bevy::render::view::NoIndirectDrawing>,
    #[cfg(feature = "visibility-probe")]
    main_only: Has<super::diagnostics::MainOnlyBillboards>,
}

impl<'w> DrawBindings<'w> {
    fn fade(&mut self, view: Entity) -> Option<&'w dither::CameraFade> {
        self.dithers.take()?.into_inner().get(view)
    }

    // Leave the cached phase entry and skinning job intact when a private
    // pass or a GPU-built batch handles this draw.
    fn handled_elsewhere(
        &mut self,
        view: Entity,
        draw: Entity,
        fade: Option<&'w dither::CameraFade>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> bool {
        #[cfg(feature = "static-cloud")]
        if self
            .statics
            .as_ref()
            .is_some_and(|s| s.blocked.contains_key(&view))
        {
            return true;
        }
        if self.standard.as_ref().is_some_and(|s| s.owns(view)) {
            return true;
        }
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
            && let Some(calls) = commands.into_inner().submit(view, pass, fade)
        {
            counts.record_gpu(calls);
            return true;
        }
        false
    }
}

impl RenderCommand<Opaque3d> for DrawCloudInstance {
    type Param = (
        SRes<instances::CloudInstanceTable>,
        SRes<shared_index_buffer::SharedIndexBuffer>,
        SRes<Uploads>,
        DrawBindings<'static>,
        SRes<RenderAssets<GpuShaderBuffer>>,
    );
    type ViewQuery = DrawView;
    type ItemQuery = Option<Read<BillboardBuffers>>;

    fn render<'w>(
        draw: &Opaque3d,
        view: DrawViewItem<'w, '_>,
        item: Option<Option<&'w BillboardBuffers>>,
        (table, indices, uploads, mut groups, pages): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let fade = groups.fade(view.entity);
        if groups.handled_elsewhere(view.entity, draw.entity(), fade, pass) {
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
        let Some(binding) = table.into_inner().draw(draw.entity()) else {
            return RenderCommandResult::Skip;
        };
        let id = draw.cached_pipeline();
        let animated = item.flatten();
        let source = animated.and_then(|b| {
            animated_source(
                b,
                binding.pose_slot,
                id,
                &uploads,
                &pages,
                groups.direct.into_inner(),
            )
        });
        #[cfg(feature = "static-cloud")]
        let source = source.or_else(|| groups.statics?.into_inner().draw(draw.entity(), id));
        let Some((points, pair, group, direct_id)) = source else {
            return RenderCommandResult::Skip;
        };
        let Some((buffer, format, count)) = indices.into_inner().prefix(points) else {
            return RenderCommandResult::Skip;
        };
        let (group, pipeline, posed_pipeline) = if !counts.is_some_and(super::status::Counts::gpu)
            && !view.capture.is_some_and(|capture| capture.vertex_only)
            && let Some(state) = groups.skinning
            && let Some((binding, pipeline)) = state.posed_binding(id, pair)
        {
            (binding, pipeline, Some(pipeline.id()))
        } else {
            let Some(pipeline) = groups.cache.into_inner().get_render_pipeline(direct_id) else {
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
                        instance_group: binding.group.id(),
                        posed: group.id(),
                    },
                )
            })
        });
        let rows = binding.group;
        let (pipeline, rows) = candidate
            .as_ref()
            .and_then(|run| run.compact)
            .map_or((pipeline, rows), |c| (&c.pipeline, &c.rows));
        dither::set_pipeline(
            pass,
            pipeline,
            fade.filter(|_| animated.is_some()),
            posed_pipeline.is_some(),
        );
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
        let path = if posed_pipeline.is_some() {
            crate::VoxelPath::ComputeDirect
        } else {
            crate::VoxelPath::VertexDirect
        };
        if counts.is_some_and(|counts| !counts.permits(path)) {
            return RenderCommandResult::Skip;
        }
        view.draw_direct(pass, count, binding.instances, draw.main_entity().id());
        if let Some(counts) = counts {
            counts.record(path, 1);
        }
        if let Some(capture) = view.capture {
            capture.record(draw.main_entity().id());
        }
        RenderCommandResult::Success
    }
}

impl DrawViewItem<'_, '_> {
    fn draw_direct(
        &self,
        pass: &mut TrackedRenderPass<'_>,
        count: u32,
        instances: std::ops::Range<u32>,
        instance: Entity,
    ) {
        #[cfg(feature = "visibility-probe")]
        let instances = if self.main_only {
            main_layer(instances)
        } else {
            instances
        };
        trace!(
            "Direct voxel draw view={:?} main={instance:?} slot={} index_count={count} instances={instances:?}",
            self.entity,
            instances.start / 2
        );
        pass.draw_indexed(0..count, 0, instances);
    }
}

// Preserve the instance slot in the upper bits of the instance index.
// Only the first (even) instance expands the main billboard.
#[cfg(feature = "visibility-probe")]
fn main_layer(layers: std::ops::Range<u32>) -> std::ops::Range<u32> {
    debug_assert_eq!(layers.start & 1, 0);
    debug_assert_eq!(layers.len(), 2);
    layers.start..layers.start + 1
}

#[cfg(all(test, feature = "visibility-probe"))]
#[test]
fn main_only_preserves_slot_and_removes_the_odd_instance() {
    for slot in [0, 1, 274, (u32::MAX / 2) - 1] {
        let main = main_layer(instances::draw_instances(slot).unwrap());
        assert_eq!(main.len(), 1);
        assert_eq!(main.start >> 1, slot);
        assert_eq!(main.start & 1, 0);
    }
}
