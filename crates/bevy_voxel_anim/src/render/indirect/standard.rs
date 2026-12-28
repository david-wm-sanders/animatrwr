//! High keeps hardware coverage and indirect submission. Only a fully
//! prepared camera takes ownership of the opaque phase and private fades.
mod filter;
use super::{DrawGroups, DrawState, hybrid::Hybrid};
use crate::render::{
    BillboardDraw, characters::CharacterTable, shared_index_buffer::SharedIndexBuffer,
    status::Audit, surface::Surfaces,
};
use bevy::{
    core_pipeline::{
        core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::{Core3d, Core3dSystems},
    },
    ecs::system::SystemParam,
    pbr::{MeshViewBindGroup, ViewKeyCache, main_transmissive_pass_3d},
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

/// Request hardware Standard contours on the compacted indirect viewer camera.
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct VoxelStandardCamera;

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
    camera: Entity,
    opaque: Vec<Draw>,
    private: Vec<(Draw, Buffer)>,
    compact: RenderPipeline,
    ordinary: RenderPipeline,
    filter: filter::Ready,
}

#[derive(Resource, Default)]
pub(in crate::render) struct Standard {
    single: Option<CachedRenderPipelineId>,
    variants: bevy::platform::collections::HashMap<
        (CachedRenderPipelineId, usize),
        CachedRenderPipelineId,
    >,
    filters: Option<filter::Pipelines>,
    scratch: Option<filter::Scratch>,
    frame: Option<Frame>,
    presented: AtomicBool,
    pub(super) requested: Option<Entity>,
}

impl Standard {
    pub(in crate::render) fn owns(&self, id: Entity) -> bool {
        self.frame.as_ref().is_some_and(|f| f.camera == id)
    }
    pub(in crate::render) fn presented(&self) -> Option<Entity> {
        self.frame
            .as_ref()
            .filter(|_| self.presented.load(Relaxed))
            .map(|f| f.camera)
    }
    fn variant(
        &mut self,
        cache: &PipelineCache,
        base: CachedRenderPipelineId,
        hybrid: Option<&Hybrid>,
    ) -> CachedRenderPipelineId {
        let variant = hybrid.map_or(0, |h| h.preview().0 + 1);
        *self.variants.entry((base, variant)).or_insert_with(|| {
            let mut desc = cache.get_render_pipeline_descriptor(base).clone();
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
            cache.queue_render_pipeline(desc)
        })
    }
}

type CameraData = (
    Entity,
    &'static ExtractedView,
    &'static RenderVisibleEntities,
    &'static Msaa,
    &'static ViewDepthStencilTexture,
);
#[derive(SystemParam)]
struct Inputs<'w, 's> {
    outlines: Res<'w, crate::VoxelOutlineSettings>,
    cache: Res<'w, PipelineCache>,
    device: Res<'w, RenderDevice>,
    adapter: Res<'w, RenderAdapter>,
    queue: Res<'w, RenderQueue>,
    server: Res<'w, AssetServer>,
    state: DrawState<'w>,
    rows: Res<'w, CharacterTable>,
    indices: Res<'w, SharedIndexBuffer>,
    groups: Res<'w, DrawGroups>,
    hybrid: Res<'w, Hybrid>,
    surfaces: Res<'w, Surfaces>,
    keys: Res<'w, ViewKeyCache>,
    billboard: Res<'w, crate::render::BillboardPipeline>,
    skin: Res<'w, crate::render::skinning::Pipelines>,
    views: Query<'w, 's, CameraData, (With<VoxelStandardCamera>, With<MeshViewBindGroup>)>,
}

fn prepare(mut standard: ResMut<Standard>, input: Inputs, mut last: Local<Option<bool>>) {
    standard.requested = input.views.single().ok().map(|view| view.0);
    standard.presented.store(false, Relaxed);
    standard.frame = standard.prepare(&input);
    let active = standard.frame.is_some();
    if *last != Some(active) && !input.views.is_empty() {
        if active {
            info!("High Standard hardware contours ready");
        } else {
            warn!("High Standard unavailable or pending, using ordinary billboards");
        }
        *last = Some(active);
    }
    if !active {
        standard.scratch = None;
    }
}

impl Standard {
    fn pipelines(
        &mut self,
        input: &Inputs,
        view: &ExtractedView,
    ) -> Option<(RenderPipeline, RenderPipeline, filter::Ready)> {
        let groups = &input.groups;
        let base = if let Some(run) = groups.runs.first() {
            input.state.posed_id(run.key.pipeline)?
        } else {
            let key = *input.keys.get(&view.retained_view_entity)?;
            *self.single.get_or_insert_with(|| {
                input
                    .cache
                    .queue_render_pipeline(input.skin.posed_descriptor(&input.billboard, key))
            })
        };
        // A freshly queued pipeline has no descriptor in the processed cache yet.
        input.cache.get_render_pipeline(base)?;
        let plain = self.variant(&input.cache, base, None);
        let remap = self.variant(&input.cache, base, Some(&input.hybrid));
        let pipes = self
            .filters
            .get_or_insert_with(|| filter::Pipelines::new(&input.cache, &input.server));
        let filter = pipes.ready(&input.cache)?;
        let ordinary = input.cache.get_render_pipeline(plain)?.clone();
        let compact = input.cache.get_render_pipeline(remap)?.clone();

        Some((ordinary, compact, filter))
    }
    fn prepare(&mut self, input: &Inputs) -> Option<Frame> {
        let (camera, view, visible, msaa, depth) = input.views.single().ok()?;
        let size = view.viewport.zw();
        if msaa.samples() != 4
            || view.target_format != TextureFormat::Rgba16Float
            || view.viewport.xy() != UVec2::ZERO
            || depth.texture().width() != size.x
            || depth.texture().height() != size.y
            || !depth
                .texture()
                .usage()
                .contains(TextureUsages::TEXTURE_BINDING)
            || !filter::supported(&input.adapter, &input.device, size)
        {
            return None;
        }
        let draws = visible.get::<BillboardDraw>()?;
        if !draws.entities_gpu_culling.is_empty() {
            return None;
        }
        let groups = &input.groups;
        if groups.runs.iter().any(|r| r.key.view != camera) {
            return None;
        }
        let (ordinary, compact, filter) = self.pipelines(input, view)?;
        // Resolve the exact ordered membership used by High's remap. An
        // incomplete phase cannot take ownership of the camera.
        let mut by_main = bevy::platform::collections::HashMap::<_, Draw>::default();
        let mut styles = vec![];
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
            if posed.slot != slot || slot >= 65535 || posed.point_count > 65536 {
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
            let style = crate::render::standard::style(view, row, *input.outlines);
            if styles.len() <= slot as usize {
                styles.resize(slot as usize + 1, style);
            }
            styles[slot as usize] = style;
            if let Some((order, alpha)) = fade {
                private.push((order, draw, alpha?));
            } else {
                by_main.insert(main, draw);
            }
        }
        if private.len() > 1
            || styles.is_empty()
            || by_main.len() != groups.members.len()
            || hidden + private.len() + by_main.len() != draws.entities_cpu_culling.len()
        {
            return None;
        }
        let opaque = groups
            .members
            .iter()
            .map(|m| {
                by_main
                    .remove(&m.main)
                    .filter(|d| d.slot == m.slot && d.count == m.index_count)
            })
            .collect::<Option<Vec<_>>>()?;
        private.sort_by_key(|p| p.0);
        let private = private
            .into_iter()
            .map(|(_, d, alpha)| (d, filter::opacity(&input.device, alpha)))
            .collect();
        let scratch = self
            .scratch
            .get_or_insert_with(|| filter::Scratch::new(&input.device, size));
        if scratch.size != size {
            *scratch = filter::Scratch::new(&input.device, size);
        }
        scratch.upload(&input.device, &input.queue, &styles);
        Some(Frame {
            camera,
            opaque,
            private,
            compact,
            ordinary,
            filter,
        })
    }
}

fn compose(
    view: ViewQuery<(
        Entity,
        &ViewTarget,
        &ViewDepthStencilTexture,
        &MeshViewBindGroup,
    )>,
    standard: Res<Standard>,
    groups: Res<DrawGroups>,
    audit: Res<Audit>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (id, target, depth, mesh) = view.into_inner();
    let Some(frame) = standard.frame.as_ref().filter(|f| f.camera == id) else {
        return;
    };
    let Some(scratch) = &standard.scratch else {
        return;
    };
    let counts = audit.view(id);
    if !frame.opaque.is_empty() {
        let mut pass = scratch.begin(&mut ctx);
        if let Some(ready) = &groups.compact {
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
        scratch.present(&mut ctx, &device, target, depth, &frame.filter, None);
    }
    for (draw, alpha) in &frame.private {
        let mut pass = scratch.begin(&mut ctx);
        draw.direct(&mut pass, mesh, &frame.ordinary);
        drop(pass);
        scratch.present(&mut ctx, &device, target, depth, &frame.filter, Some(alpha));
        if let Some(c) = counts {
            c.record(crate::VoxelPath::ComputeDirect, 1);
        }
    }
    standard.presented.store(true, Relaxed);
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
