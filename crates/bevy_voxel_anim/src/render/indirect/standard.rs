//! High keeps hardware coverage and indirect submission. Only a fully
//! prepared camera takes ownership of the opaque phase and private fades.
mod filter;
use super::{DrawGroups, DrawState, hybrid::Hybrid};
use crate::render::{
    BillboardDraw,
    glow::Surface,
    instances::CloudInstanceTable,
    raster::fades::{Pages, Pool},
    shared_index_buffer::SharedIndexBuffer,
    standard::ViewColour,
    status::Audit,
    surface::Surfaces,
};
use bevy::{
    core_pipeline::{
        core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::{Core3d, Core3dSystems},
    },
    ecs::system::SystemParam,
    pbr::{MeshPipelineKey, MeshViewBindGroup, ViewKeyCache, main_transmissive_pass_3d},
    prelude::*,
    render::{
        GpuResourceAppExt,
        extract_component::ExtractComponent,
        render_resource::{
            BindGroup, Buffer, CachedRenderPipelineId, IndexFormat, PipelineCache, RenderPipeline,
            TextureFormat, TextureUsages,
        },
        renderer::{
            RenderAdapter, RenderContext, RenderDevice, RenderGraph, RenderGraphSystems,
            RenderQueue, ViewQuery,
        },
        view::{ExtractedView, RenderVisibleEntities, ViewDepthStencilTexture, ViewTarget},
    },
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Request hardware Standard contours on the indirect view or a direct photo camera.
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct VoxelStandardCamera;

// Standard packs (slot + 1) above the local point number. Zero means
// uncovered. The shared quad index format is independent of this encoding.
const MAX_POINTS: u32 = u16::MAX as u32 + 1;
fn owner_fits(slot: u32, count: usize) -> bool {
    slot < u32::from(u16::MAX) && (1..=MAX_POINTS as usize).contains(&count)
}

#[test]
fn standard_owner_limits_are_independent_of_index_width() {
    for n in [1, 16_384, 16_385, 65_536] {
        assert!(owner_fits(65_534, n));
    }
    assert!(!owner_fits(0, 0));
    assert!(!owner_fits(0, 65_537));
    assert!(!owner_fits(65_535, 1));
}

impl VoxelStandardCamera {
    /// Maximum number of points in a single direct hardware Standard capture.
    pub fn capture_limit(adapter: &RenderAdapter, device: &RenderDevice) -> usize {
        crate::render::skinning::adapter_limit(adapter, device).min(MAX_POINTS) as usize
    }

    /// Check hardware attachment and filter limits before allocating a capture target.
    /// A successful check still requires a ready pipeline and valid subjects.
    pub fn supports_size(adapter: &RenderAdapter, device: &RenderDevice, size: UVec2) -> bool {
        filter::supported(adapter, device, size)
    }
}

pub(in crate::render) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<Standard>()
        .add_systems(
            RenderGraph,
            prepare
                .in_set(RenderGraphSystems::Begin)
                .after(super::prepare)
                .before(super::hybrid::dispatch),
        )
        .add_systems(
            Core3d,
            compose
                .in_set(Core3dSystems::MainPass)
                .after(main_opaque_pass_3d)
                .before(main_transmissive_pass_3d)
                .before(main_transparent_pass_3d),
        );
}

struct Draw {
    posed: BindGroup,
    rows: BindGroup,
    buffer: Buffer,
    format: IndexFormat,
    count: u32,
    slot: u32,
}

struct Frame {
    selection: crate::render::glow::Owners,
    direct: bool,
    opaque: Vec<Draw>,
    private: Vec<(Entity, Draw)>,
    solo_opacity: Option<Buffer>,
    compact: RenderPipeline,
    ordinary: RenderPipeline,
    filter: filter::Ready,
}

#[derive(Default)]
struct CameraState {
    glow: Option<crate::render::glow::Pass>,
    scratch: Option<filter::Scratch>,
    frame: Option<Frame>,
    presented: AtomicBool,
}

#[derive(Resource, Default)]
pub(in crate::render) struct Standard {
    variants:
        bevy::platform::collections::HashMap<(MeshPipelineKey, usize), CachedRenderPipelineId>,
    #[cfg(test)]
    pub(in crate::render) full_private: bool,
    filters: Option<filter::Pipelines>,
    cameras: bevy::ecs::entity::EntityHashMap<CameraState>,
    pub(super) requested: Option<Entity>,
}

impl Standard {
    #[cfg(test)]
    pub(in crate::render) fn samples(
        &self,
        id: Entity,
    ) -> (UVec2, [&bevy::render::render_resource::TextureView; 3]) {
        self.cameras[&id].scratch.as_ref().unwrap().samples()
    }

    pub(in crate::render) fn owns(&self, id: Entity) -> bool {
        self.cameras.get(&id).is_some_and(|c| c.frame.is_some())
    }
    pub(in crate::render) fn presented(&self, id: Entity) -> bool {
        self.cameras
            .get(&id)
            .is_some_and(|c| c.presented.load(Relaxed))
    }
    fn variant(
        &mut self,
        input: &Inputs,
        key: MeshPipelineKey,
        hybrid: Option<&Hybrid>,
    ) -> CachedRenderPipelineId {
        let variant = hybrid.map_or(0, |h| h.preview().0 + 1);
        *self.variants.entry((key, variant)).or_insert_with(|| {
            let mut desc = input.skin.posed_descriptor(&input.billboard, key);
            if let Some(h) = hybrid {
                desc.layout[2] = h.layout.clone();
                desc.vertex.shader_defs.push("COMPACTED_POINTS".into());
                if let Some(flag) = h.preview().1 {
                    desc.vertex.shader_defs.push(flag.into());
                }
            }
            desc.vertex.shader_defs.push("STANDARD_OWNER".into());
            let Some(frag) = desc.fragment.as_mut() else {
                unreachable!()
            };
            frag.entry_point = Some("standard_fragment".into());
            frag.shader_defs.clone_from(&desc.vertex.shader_defs);
            frag.targets = vec![Some(TextureFormat::R32Uint.into()); 2];
            desc.label = Some("Standard hardware point owners".into());
            input.cache.queue_render_pipeline(desc)
        })
    }
}

type CameraData = (
    Entity,
    &'static ExtractedView,
    &'static RenderVisibleEntities,
    &'static Msaa,
    &'static ViewDepthStencilTexture,
    Has<bevy::render::view::NoIndirectDrawing>,
    Option<&'static crate::BillboardCapture>,
);
#[derive(SystemParam)]
struct Inputs<'w, 's> {
    pages: Query<'w, 's, &'static Pages>,
    pool: Res<'w, Pool>,
    selection: Res<'w, crate::render::glow::Selection>,
    outlines: Res<'w, crate::VoxelOutlineSettings>,
    cache: Res<'w, PipelineCache>,
    device: Res<'w, RenderDevice>,
    adapter: Res<'w, RenderAdapter>,
    queue: Res<'w, RenderQueue>,
    server: Res<'w, AssetServer>,
    state: DrawState<'w>,
    rows: Res<'w, CloudInstanceTable>,
    indices: Res<'w, SharedIndexBuffer>,
    groups: Res<'w, DrawGroups>,
    hybrid: Res<'w, Hybrid>,
    fades: Res<'w, crate::render::surface::Requests>,
    surfaces: Res<'w, Surfaces>,
    keys: Res<'w, ViewKeyCache>,
    billboard: Res<'w, crate::render::BillboardPipeline>,
    skin: Res<'w, crate::render::skinning::Pipelines>,
    #[cfg(feature = "static-cloud")]
    statics: Option<Res<'w, crate::render::static_draw::Bindings>>,
    views: Query<'w, 's, CameraData, (With<VoxelStandardCamera>, With<MeshViewBindGroup>)>,
}

impl Inputs<'_, '_> {
    fn blocked(&self, camera: Entity) -> bool {
        #[cfg(feature = "static-cloud")]
        if self
            .statics
            .as_ref()
            .is_some_and(|s| s.blocked.contains_key(&camera))
        {
            return true;
        }
        self.pool.rejected.contains_key(&camera)
    }
}

fn prepare(mut standard: ResMut<Standard>, input: Inputs, mut last: Local<Option<bool>>) {
    // Only the live view can consume the shared remap. F12 draws its single
    // frozen subject directly, with independent attachments and no F7 tint.
    let mut indirect = input.views.iter().filter(|v| !v.5);
    standard.requested = indirect
        .next()
        .filter(|_| indirect.next().is_none())
        .map(|v| v.0);
    let mut cameras = std::mem::take(&mut standard.cameras);
    cameras.retain(|id, _| input.views.contains(*id));
    for view in &input.views {
        let camera = cameras.entry(view.0).or_default();
        camera.presented.store(false, Relaxed);
        let extracted = view.1;
        camera.frame = standard.prepare(&input, view, &mut camera.scratch);
        let pages = input.pages.get(view.0).ok();
        camera.glow = input.selection.prepare(
            camera.glow.take(),
            extracted,
            camera.frame.as_ref().map_or_default(|f| f.selection),
            true,
            pages,
            (&input.device, &input.queue, &input.server, &input.cache),
        );
        if let (Some(glow), Some(frame)) = (&mut camera.glow, &camera.frame) {
            glow.order(frame.private.iter().map(|d| d.0));
        }
        if let (Some(frame), Some(scratch)) = (&camera.frame, &mut camera.scratch) {
            let regions = frame.private.iter().map(|(draw, _)| {
                #[cfg(test)]
                if standard.full_private {
                    return URect::from_corners(UVec2::ZERO, extracted.viewport.zw());
                }
                crate::render::standard::private_contours(
                    extracted,
                    *draw,
                    &input.fades,
                    camera.glow.as_ref(),
                )
            });
            let regions = regions
                .enumerate()
                .map(|(i, r)| (r, pages.map_or_default(|p| p.page(i))));
            scratch.windows(regions, &input.device, &input.queue);
        }
        if camera.frame.is_none() {
            camera.scratch = None;
        }
    }
    standard.cameras = cameras;
    let active = standard.requested.is_some_and(|id| standard.owns(id));
    if *last != Some(active) && standard.requested.is_some() {
        if active {
            info!("High Standard hardware contours ready");
        } else {
            warn!("High Standard unavailable or pending, using ordinary billboards");
        }
        *last = Some(active);
    }
}

impl Standard {
    fn scratch<'a>(
        slot: &'a mut Option<filter::Scratch>,
        size: UVec2,
        device: &RenderDevice,
    ) -> &'a mut filter::Scratch {
        if slot.as_ref().is_some_and(|s| s.size != size) {
            *slot = None;
        }
        slot.get_or_insert_with(|| filter::Scratch::new(device, size))
    }

    fn pipelines(
        &mut self,
        input: &Inputs,
        view: &ExtractedView,
    ) -> Option<(RenderPipeline, RenderPipeline, filter::Ready)> {
        // Warm both owners from the view key. A solo fade empties the opaque
        // runs but still uses the same posed layout and Standard contours.
        let key = *input.keys.get(&view.retained_view_entity)?;
        let plain = self.variant(input, key, None);
        let remap = self.variant(input, key, Some(&input.hybrid));
        let pipes = self
            .filters
            .get_or_insert_with(|| filter::Pipelines::new(&input.cache, &input.server));
        let filter = pipes.ready(&input.cache)?;
        let ordinary = input.cache.get_render_pipeline(plain)?.clone();
        let compact = input.cache.get_render_pipeline(remap)?.clone();

        Some((ordinary, compact, filter))
    }
    fn supported(
        input: &Inputs,
        view: &ExtractedView,
        msaa: Msaa,
        depth: &ViewDepthStencilTexture,
    ) -> bool {
        let size = view.viewport.zw();
        msaa.samples() == 4
            && view.target_format == TextureFormat::Rgba16Float
            && view.viewport.xy() == UVec2::ZERO
            && depth.texture().width() == size.x
            && depth.texture().height() == size.y
            && depth
                .texture()
                .usage()
                .contains(TextureUsages::TEXTURE_BINDING)
            && filter::supported(&input.adapter, &input.device, size)
    }

    fn prepare(
        &mut self,
        input: &Inputs,
        (camera, view, visible, msaa, depth, direct, capture): bevy::ecs::query::QueryItem<
            '_,
            '_,
            CameraData,
        >,
        scratch: &mut Option<filter::Scratch>,
    ) -> Option<Frame> {
        let size = view.viewport.zw();
        if input.blocked(camera) || !Self::supported(input, view, *msaa, depth) {
            return None;
        }
        let draws = visible.get::<BillboardDraw>()?;
        if !draws.entities_gpu_culling.is_empty() {
            return None;
        }
        let groups = &input.groups;
        if direct {
            if capture.is_none() || draws.entities_cpu_culling.len() != 1 {
                return None;
            }
        } else if self.requested != Some(camera) || groups.runs.iter().any(|r| r.key.view != camera)
        {
            return None;
        }
        let outlines = capture.and_then(|c| c.outlines).unwrap_or(*input.outlines);
        let (ordinary, compact, filter) = self.pipelines(input, view)?;
        // Resolve the exact ordered membership used by High's remap. An
        // incomplete phase cannot take ownership of the camera.
        let mut by_main = bevy::platform::collections::HashMap::<_, Draw>::default();
        let mut styles = vec![];
        let mut selection = default();
        let mut private = Vec::new();
        let mut hidden = 0;
        for &(entity, main) in &draws.entities_cpu_culling {
            let fade = input.surfaces.standard_fade(camera, entity);
            if input.surfaces.diverts(camera, entity) && fade.is_none() {
                hidden += 1;
                continue;
            }
            let (slot, row, rows) = input.rows.ready_row(entity)?;
            let posed = input.state.posed_draw(entity)?;
            if posed.slot != slot || !owner_fits(slot, posed.point_count) {
                return None;
            }
            let (buffer, format, count) = input.indices.prefix(posed.point_count)?;
            let draw = Draw {
                posed: input.state.binding(entity)?.clone(),
                rows: rows.clone(),
                buffer: buffer.clone(),
                format,
                count,
                slot,
            };
            let style = crate::render::standard::style(view, row, outlines);
            if styles.len() <= slot as usize {
                styles.resize(slot as usize + 1, style);
            }
            styles[slot as usize] = style;
            let surface = if let Some((_, alpha)) = fade {
                let alpha = alpha?;
                private.push((main, entity, draw, alpha));
                Surface::Fading(alpha)
            } else {
                by_main.insert(main, draw);
                Surface::Opaque(slot)
            };
            if let Some(photo) = capture {
                selection = crate::render::glow::Owners::photograph(photo, slot);
            } else {
                input.selection.consider(&mut selection, entity, surface);
            }
        }
        let pages = input.pages.get(camera).ok();
        if (private.len() > 1 && pages.is_none())
            || styles.is_empty()
            || (!direct && by_main.len() != groups.members.len())
            || hidden + private.len() + by_main.len() != draws.entities_cpu_culling.len()
        {
            return None;
        }
        let opaque = ordered_draws(groups, by_main, direct)?;
        private.sort_by_key(|p| p.0);
        if pages.is_some_and(|p| !p.matches(private.iter().map(|d| (d.1, d.3)))) {
            return None;
        }
        let solo_opacity = private
            .first()
            .filter(|_| pages.is_none())
            .map(|d| filter::opacity(&input.device, d.3));
        let private = private.into_iter().map(|(_, id, d, _)| (id, d)).collect();
        selection.mark(&mut styles);
        Self::scratch(scratch, size, &input.device).upload(&input.device, &input.queue, &styles);
        Some(Frame {
            selection,
            direct,
            opaque,
            private,
            solo_opacity,
            compact,
            ordinary,
            filter,
        })
    }
}

fn ordered_draws(
    groups: &DrawGroups,
    mut by_main: bevy::platform::collections::HashMap<bevy::render::sync_world::MainEntity, Draw>,
    direct: bool,
) -> Option<Vec<Draw>> {
    if direct {
        return Some(by_main.into_values().collect());
    }
    groups
        .members
        .iter()
        .map(|m| {
            by_main
                .remove(&m.main)
                .filter(|d| d.slot == m.slot && d.count == m.index_count)
        })
        .collect()
}

type Presentation = (
    Entity,
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static MeshViewBindGroup,
    &'static RenderVisibleEntities,
    Option<&'static crate::BillboardCapture>,
    Option<&'static Pages>,
);

#[cfg(feature = "visibility-probe")]
use bevy::render::diagnostic::RecordDiagnostics;

fn compose(
    view: ViewQuery<Presentation>,
    standard: Res<Standard>,
    #[cfg(test)] unfiltered: Option<Res<crate::render::diagnostics::UnfilteredStandard>>,
    groups: Res<DrawGroups>,
    audit: Res<Audit>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (id, target, depth, mesh, visible, capture, pages) = view.into_inner();
    let Some(state) = standard.cameras.get(&id) else {
        return;
    };
    let (Some(frame), Some(scratch)) = (&state.frame, &state.scratch) else {
        return;
    };
    let counts = audit.view(id);
    let colour = ViewColour::new(target, state.glow.as_ref(), !frame.private.is_empty());
    let halos = |ctx: &mut RenderContext, private, ink: &Buffer| {
        if let Some(glow) = &state.glow {
            let source = crate::render::glow::Source::Hardware(&scratch.depth);
            glow.record(ctx, &device, &colour, depth, (ink, source), private);
        }
    };
    if !frame.opaque.is_empty() {
        let compact = !frame.direct;
        #[cfg(test)]
        let compact = compact && unfiltered.is_none();
        #[cfg(feature = "visibility-probe")]
        let recorder = ctx.diagnostic_recorder();
        #[cfg(feature = "visibility-probe")]
        let diagnostics = recorder.as_deref();
        #[cfg(feature = "visibility-probe")]
        let draw = diagnostics.time_span(ctx.command_encoder(), "standard_draw");
        let mut pass = scratch.begin(&mut ctx);
        if let Some(ready) = groups.compact.as_ref().filter(|_| compact) {
            for run in &groups.runs {
                let d = &frame.opaque[run.range.start];
                d.bind(&mut pass, mesh, &frame.compact, &ready.rows);
                let n = u32::try_from(run.range.len()).unwrap_or(u32::MAX);
                pass.multi_draw_indexed_indirect(
                    &ready.commands,
                    (run.range.start * super::ARGUMENT_BYTES) as u64,
                    n,
                );
                if let Some(c) = counts {
                    c.record(crate::VoxelPath::ComputeIndirect, n);
                    c.record_compacted(n);
                }
            }
        } else {
            for draw in &frame.opaque {
                draw.direct(&mut pass, mesh, &frame.ordinary);
                if let Some(c) = counts {
                    c.record(crate::VoxelPath::ComputeDirect, 1);
                }
            }
        }
        drop(pass);
        #[cfg(feature = "visibility-probe")]
        draw.end(ctx.command_encoder());
        #[cfg(feature = "visibility-probe")]
        let filter = diagnostics.time_span(ctx.command_encoder(), "standard_filter");
        let output = &scratch.output;
        scratch.filter(&mut ctx, &device, depth, &frame.filter, None, output);
        #[cfg(feature = "visibility-probe")]
        filter.end(ctx.command_encoder());
        #[cfg(feature = "visibility-probe")]
        let present = diagnostics.time_span(ctx.command_encoder(), "standard_present");
        scratch.present(&mut ctx, &device, &colour, depth, &frame.filter, None);
        #[cfg(feature = "visibility-probe")]
        present.end(ctx.command_encoder());
        halos(&mut ctx, None, &scratch.output);
    }
    for (i, (draw_id, draw)) in frame.private.iter().enumerate() {
        let mut pass = scratch.begin(&mut ctx);
        draw.direct(&mut pass, mesh, &frame.ordinary);
        drop(pass);
        let ink = pages.map_or(&scratch.output, |p| p.output(&scratch.output));
        scratch.filter(&mut ctx, &device, depth, &frame.filter, Some(i), ink);
        halos(&mut ctx, Some(*draw_id), ink);
        if let Some(pages) = pages {
            #[cfg(test)]
            pages.copy_if_requested(ctx.command_encoder(), i, &scratch.output);
            pages.finish(i);
        } else {
            scratch.present(
                &mut ctx,
                &device,
                &colour,
                depth,
                &frame.filter,
                frame.solo_opacity.as_ref(),
            );
        }
        if let Some(c) = counts {
            c.record(crate::VoxelPath::ComputeDirect, 1);
        }
    }
    state.presented.store(true, Relaxed);
    if let Some(capture) = capture {
        capture.record_surface(visible, state.glow.is_some());
    }
}

use bevy::render::render_phase::TrackedRenderPass;
impl Draw {
    fn bind<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        mesh: &'a MeshViewBindGroup,
        pipeline: &'a RenderPipeline,
        rows: &'a BindGroup,
    ) {
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &mesh.main, &mesh.main_offsets);
        pass.set_bind_group(1, &mesh.binding_array, &[]);
        pass.set_bind_group(2, rows, &[]);
        pass.set_bind_group(3, &self.posed, &[]);
        pass.set_index_buffer(self.buffer.slice(..), self.format);
    }
    fn direct<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        mesh: &'a MeshViewBindGroup,
        pipeline: &'a RenderPipeline,
    ) {
        self.bind(pass, mesh, pipeline, &self.rows);
        let first = self.slot * 2;
        pass.draw_indexed(0..self.count, 0, first..first + 1);
    }
}
