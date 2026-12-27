//! Decide once per frame whether both private passes can replace the opaque draw.
use super::{Attachments, OWNER, Requests, SurfaceRequest, Surfaces, composite};
use crate::render::{
    BillboardBuffers, BillboardPipeline, characters, shared_index_buffer::SharedIndexBuffer,
    skinning, status,
};
use bevy::{
    core_pipeline::{
        core_3d::{Opaque3d, main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::{Core3d, Core3dSystems},
    },
    ecs::system::SystemParam,
    pbr::{MeshPipelineKey, MeshViewBindGroup, ViewKeyCache, main_transmissive_pass_3d},
    platform::collections::HashMap,
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderSystems,
        diagnostic::RecordDiagnostics,
        render_asset::RenderAssets,
        render_phase::{TrackedRenderPass, ViewBinnedRenderPhases},
        render_resource::{
            BindGroup, Buffer, CachedRenderPipelineId, IndexFormat, LoadOp, Operations,
            PipelineCache, RenderPassColorAttachment, RenderPassDepthStencilAttachment,
            RenderPassDescriptor, RenderPipeline, StoreOp,
        },
        renderer::{RenderContext, ViewQuery},
        storage::GpuShaderBuffer,
        sync_world::MainEntity,
        view::{ExtractedView, ViewDepthStencilTexture, ViewTarget},
    },
};
use core::ops::Range;

struct Pipelines {
    owner: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
}

#[derive(Resource, Default)]
struct Variants(HashMap<MeshPipelineKey, Pipelines>);

/// Keep handles to exactly the pipelines and bindings checked before rendering.
/// An incomplete frame leaves this absent and the ordinary draw in charge.
pub(super) struct Ready {
    pub(super) opacity: Option<f32>,
    pub(super) draw: Entity,
    composite: RenderPipeline,
    group: BindGroup,
    pub(super) raster: Raster,
}

pub(super) struct Raster {
    owner: RenderPipeline,
    rows: BindGroup,
    posed: BindGroup,
    buffer: Buffer,
    format: IndexFormat,
    count: u32,
    instances: Range<u32>,
    #[cfg(test)]
    trial_args: Option<Buffer>,
}

// Two layers per point, plus the reserved empty ID. This bound is independent
// of the (currently stricter) shared index buffer limit.
pub(super) fn encodable(points: u32) -> bool {
    points != 0 && points.checked_mul(2).is_some()
}

#[derive(SystemParam)]
pub(super) struct Inputs<'w, 's> {
    views: Query<'w, 's, (&'static ExtractedView, &'static ViewTarget), With<MeshViewBindGroup>>,
    draws: Query<'w, 's, (&'static BillboardBuffers, &'static MainEntity)>,
    phases: Res<'w, ViewBinnedRenderPhases<Opaque3d>>,
    keys: Res<'w, ViewKeyCache>,
    cache: Res<'w, PipelineCache>,
    billboard: Res<'w, BillboardPipeline>,
    skinning: Res<'w, skinning::Pipelines>,
    table: Res<'w, characters::CharacterTable>,
    prepared: Res<'w, skinning::Prepared>,
    scratch: Res<'w, skinning::SkinningScratch>,
    indices: Res<'w, SharedIndexBuffer>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    composite: composite::Composite<'w>,
}

impl Inputs<'_, '_> {
    fn owner_pipeline(&self, key: MeshPipelineKey) -> CachedRenderPipelineId {
        // Inherit the camera layout, posed-centre indexing, outline bias and
        // reverse-Z GreaterEqual writes from the ordinary billboard pipeline.
        let mut descriptor = self.skinning.posed_descriptor(&self.billboard, key);
        descriptor.label = Some("voxel surface ownership".into());
        descriptor.vertex.shader_defs.push("SURFACE_OWNER".into());
        let Some(fragment) = &mut descriptor.fragment else {
            unreachable!("billboards require a fragment stage")
        };
        fragment.entry_point = Some("surface_fragment".into());
        fragment
            .shader_defs
            .clone_from(&descriptor.vertex.shader_defs);
        fragment.targets = vec![Some(OWNER.into())];
        self.cache.queue_render_pipeline(descriptor)
    }

    fn specialize(&self, key: MeshPipelineKey) -> Pipelines {
        Pipelines {
            owner: self.owner_pipeline(key),
            composite: self
                .cache
                .queue_render_pipeline(self.composite.descriptor(key.target_format())),
        }
    }

    /// Validate the entire view before diverting any member. Recover render
    /// entities from the phase, never from shared pose or point IDs.
    #[cfg(test)]
    pub(super) fn trial_rasters(
        &self,
        camera: Entity,
        pipeline: &mut Option<CachedRenderPipelineId>,
        runs: &[&[crate::render::indirect::Member]],
    ) -> Option<Vec<(Entity, Raster)>> {
        let id = self.views.get(camera).ok()?.0.retained_view_entity;
        let &key = self.keys.get(&id)?;
        if key.msaa_samples() != super::SAMPLES {
            return None;
        }
        let owner = self
            .cache
            .get_render_pipeline(*pipeline.get_or_insert_with(|| self.owner_pipeline(key)))?;
        let mut members = runs.iter().flat_map(|run| run.iter());
        let rasters = self
            .phases
            .get(&id)?
            .non_mesh_items
            .values()
            .flat_map(|bin| bin.entities.iter())
            .filter(|(_, entity)| self.draws.contains(**entity))
            .map(|(&main, &draw)| {
                let member = members.next()?;
                let (buffers, _) = self.draws.get(draw).ok()?;
                let (slot, _, rows) = self.table.ready_row(draw)?;
                if member.main != main || slot != member.slot {
                    return None;
                }
                let raster = self.raster(draw, slot, rows, buffers, owner)?;
                assert_eq!(raster.count, member.index_count);
                Some((draw, raster))
            })
            .collect::<Option<Vec<_>>>()?;
        (members.next().is_none() && !rasters.is_empty()).then_some(rasters)
    }

    fn camera_pipelines<'a>(
        &self,
        camera: Entity,
        variants: &'a mut Variants,
    ) -> Option<&'a Pipelines> {
        let (view, target) = self.views.get(camera).ok()?;
        let id = view.retained_view_entity;
        let &key = self.keys.get(&id)?;
        if key.msaa_samples() != super::SAMPLES
            || key.target_format() != target.main_texture_format()
        {
            return None;
        }
        Some(
            variants
                .0
                .entry(key)
                .or_insert_with(|| self.specialize(key)),
        )
    }

    fn ready(
        &self,
        camera: Entity,
        request: &SurfaceRequest,
        pair: &mut Attachments,
        ids: &Pipelines,
    ) -> Option<Ready> {
        let id = self.views.get(camera).ok()?.0.retained_view_entity;
        let owner = self.cache.get_render_pipeline(ids.owner)?;
        let composite = self.cache.get_render_pipeline(ids.composite)?;

        let draw = request.draw;
        let (buffers, main) = self.draws.get(draw).ok()?;
        let phase = self.phases.get(&id)?;
        if !phase
            .non_mesh_items
            .values()
            .any(|bin| bin.entities.get(main) == Some(&draw))
        {
            return None;
        }
        let (slot, character, rows) = self.table.ready_row(draw)?;
        let raster = self.raster(draw, slot, rows, buffers, owner)?;
        let (centres, ranges) = self.scratch.posed_centres()?;
        let page = &self.pages.get(buffers.points.id())?.buffer;
        let words = composite::parameters(character, request, ranges[slot as usize].start);
        let group = self
            .composite
            .bind(pair, draw, page, centres, words, composite);
        Some(Ready {
            opacity: (request.width == 0.).then_some(request.opacity),
            draw,
            composite: composite.clone(),
            group,
            raster,
        })
    }

    fn raster(
        &self,
        draw: Entity,
        slot: u32,
        rows: &BindGroup,
        buffers: &BillboardBuffers,
        owner: &RenderPipeline,
    ) -> Option<Raster> {
        let (posed, points) = self.prepared.surface_input(draw, slot)?;
        let (_, ranges) = self.scratch.posed_centres()?;
        let range = ranges.get(slot as usize)?;
        if !encodable(points)
            || points as usize != buffers.points.point_count()
            || range.len() != points as usize
        {
            return None;
        }
        let instances = characters::instances(slot)?;
        let (buffer, format, count) = self.indices.prefix(points as usize)?;
        Some(Raster {
            owner: owner.clone(),
            rows: rows.clone(),
            posed: posed.clone(),
            buffer: buffer.clone(),
            format,
            count,
            instances,
            #[cfg(test)]
            trial_args: None,
        })
    }
}

#[cfg(test)]
pub(super) fn freeze_set() -> impl SystemSet {
    bevy::ecs::schedule::IntoSystemSet::into_system_set(freeze)
}

fn freeze(
    mut surfaces: ResMut<Surfaces>,
    mut variants: ResMut<Variants>,
    requests: Res<Requests>,
    inputs: Inputs,
) {
    for (&camera, pending) in &requests.0 {
        let pipelines = inputs.camera_pipelines(camera, &mut variants);
        let Some(pair) = surfaces.views.get_mut(&camera) else {
            continue;
        };
        pair.ready.clear();
        let Some(ids) = pipelines else { continue };
        pair.bindings
            .retain(|draw, _| pending.iter().any(|request| request.draw == *draw));
        for request in pending {
            if let Some(ready) = inputs.ready(camera, request, pair, ids) {
                pair.ready.push(ready);
            }
        }
    }
}

impl Raster {
    // Frozen offscreen trials only. Preserve the character slot in both modes.
    #[cfg(test)]
    pub(super) fn select_layers(&mut self, main_only: bool) {
        self.trial_args = None;
        self.instances.end = self.instances.start + if main_only { 1 } else { 2 };
    }

    #[cfg(test)]
    pub(super) fn draw_colour<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        group: &'a MeshViewBindGroup,
        colour: &'a RenderPipeline,
    ) {
        self.bind(pass, group, colour, &self.rows);
        self.draw_trial(pass);
    }

    #[cfg(test)]
    pub(super) fn prepare_indirect(
        &mut self,
        device: &bevy::render::renderer::RenderDevice,
        main: bool,
    ) {
        use bevy::render::render_resource::{BufferInitDescriptor, BufferUsages};
        let count = self.instances.end - self.instances.start;
        assert_eq!(count, if main { 1 } else { 2 });
        assert!(self.instances.start.is_multiple_of(2));
        let words = [self.count, count, 0, 0, self.instances.start];
        self.trial_args = Some(device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Plan 33 single indexed command"),
            usage: BufferUsages::INDIRECT,
            contents: bytemuck::cast_slice(&words),
        }));
    }

    #[cfg(test)]
    fn draw_trial<'a>(&'a self, pass: &mut TrackedRenderPass<'a>) {
        if let Some(args) = &self.trial_args {
            pass.multi_draw_indexed_indirect(args, 0, 1);
        } else {
            pass.draw_indexed(0..self.count, 0, self.instances.clone());
        }
    }

    pub(super) fn draw_into<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        group: &'a MeshViewBindGroup,
    ) {
        self.bind(pass, group, &self.owner, &self.rows);
        #[cfg(test)]
        self.draw_trial(pass);
        #[cfg(not(test))]
        pass.draw_indexed(0..self.count, 0, self.instances.clone());
    }

    #[cfg(test)]
    pub(super) fn draw_compact<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        group: &'a MeshViewBindGroup,
        compact: &'a crate::render::indirect::hybrid::Ready,
        index: usize,
    ) {
        self.bind(pass, group, &compact.pipeline, &compact.rows);
        let offset = index * size_of::<bevy::render::render_resource::DrawIndexedIndirectArgs>();
        pass.multi_draw_indexed_indirect(&compact.commands, offset as u64, 1);
    }

    fn bind<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        group: &'a MeshViewBindGroup,
        pipeline: &'a RenderPipeline,
        rows: &'a BindGroup,
    ) {
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &group.main, &group.main_offsets);
        pass.set_bind_group(1, &group.binding_array, &[]);
        pass.set_bind_group(2, rows, &[]);
        pass.set_bind_group(3, &self.posed, &[]);
        pass.set_index_buffer(self.buffer.slice(..), self.format);
    }
}

fn capture(
    standard: Option<Res<crate::render::indirect::standard::Standard>>,
    view: ViewQuery<(
        &ViewTarget,
        &ViewDepthStencilTexture,
        Option<&MeshViewBindGroup>,
    )>,
    surfaces: Res<Surfaces>,
    audit: Res<status::Audit>,
    mut ctx: RenderContext,
) {
    let camera = view.entity();
    if standard.as_ref().is_some_and(|s| s.owns(camera)) {
        return;
    }
    let Some(pair) = surfaces.views.get(&camera) else {
        return;
    };
    let (target, depth, group) = view.into_inner();
    let Some(group) = group else {
        return;
    };
    // Blend each independent surface before clearing the shared scratch pair.
    for ready in &pair.ready {
        let colours = [Some(RenderPassColorAttachment {
            view: &pair.owner.default_view,
            resolve_target: None,
            depth_slice: None,
            ops: Operations {
                load: LoadOp::Clear(default()),
                store: StoreOp::Store,
            },
        })];
        let recorder = ctx.diagnostic_recorder();
        let diagnostics = recorder.as_deref();
        let ownership = diagnostics.time_span(ctx.command_encoder(), "surface_ownership");
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("voxel surface ownership"),
            color_attachments: &colours,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &pair.depth.default_view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        ready.raster.draw_into(&mut pass, group);
        drop(pass);
        ownership.end(ctx.command_encoder());
        if let Some(counts) = audit.view(camera) {
            counts.record(crate::VoxelPath::ComputeDirect, 1);
        }
        let blend = diagnostics.time_span(ctx.command_encoder(), "surface_composite");
        composite::blend(&mut ctx, target, depth, &ready.composite, &ready.group);
        blend.end(ctx.command_encoder());
    }
}

pub(super) fn register(render: &mut SubApp) {
    render
        .init_gpu_resource::<Variants>()
        .add_systems(
            Render,
            freeze
                .after(RenderSystems::Prepare)
                .before(RenderSystems::Render),
        )
        .add_systems(
            Core3d,
            capture
                .in_set(Core3dSystems::MainPass)
                .after(main_opaque_pass_3d)
                .before(main_transmissive_pass_3d)
                .before(main_transparent_pass_3d),
        );
}
