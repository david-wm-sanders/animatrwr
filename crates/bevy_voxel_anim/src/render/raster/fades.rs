//! One opt-in provider per view. Both Standard producers publish the same
//! tile layout. The compositor either draws it directly or merges it with
//! participating meshes, never both. No extra pass for a solitary fade.
#[cfg(test)]
mod tests;
use super::{BillboardDraw, Issue, Requests, Views, check_camera, layout};
use crate::render::surface;
use bevy::{
    ecs::entity::{EntityHashMap, EntityHashSet},
    prelude::*,
    render::{
        camera::ExtractedCamera,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayout, BlendState, Buffer, BufferDescriptor,
            BufferUsages, ColorTargetState, CommandEncoder, MultisampleState, RawFragmentState,
            RawRenderPipelineDescriptor, RawVertexState, RenderPassDescriptor, RenderPipeline,
            ShaderModuleDescriptor, ShaderSource, TextureFormat,
        },
        renderer::{RenderDevice, RenderQueue},
        view::{ExtractedView, RenderVisibleEntities, ViewDepthStencilTexture, ViewTarget},
    },
};
use bevy_msaa_oit::experimental::{
    Bindings, FragmentProvider, Gather, OitScene, ProviderView, QueueReplay, ResolveShader,
    Standalone,
};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Resource, Default)]
pub(in crate::render) struct Pool {
    #[cfg(test)]
    trace: Option<Arc<tests::profile::Trace>>,
    pipeline: Option<Arc<OnceLock<RenderPipeline>>>,
    pub(super) charged: u64,
    pub(in crate::render) rejected: EntityHashMap<Issue>,
}

// Copy only the actor's conservative rectangle of 8 × 8 tiles. Merge
// contiguous rows when they cover the entire source width.
#[derive(Debug)]
struct Strip {
    draw: Entity,
    alpha: f32,
    source: u64,
    offset: u64,
    row_bytes: u64,
    stride: u64,
    rows: u32,
}

#[derive(Default)]
struct Plan {
    strips: Vec<Strip>,
    rows: Vec<[u32; 6]>,
    regions: Vec<URect>,
    bytes: u64,
}

impl Plan {
    fn push(&mut self, draw: Entity, alpha: f32, rect: URect, width: u32) -> Result<(), Issue> {
        let stride = u64::from(width.div_ceil(8)) * 2048;
        let first = rect.min / 8;
        let tiles = rect.max.map(|v| v.div_ceil(8)) - first;
        let row_bytes = u64::from(tiles.x) * 2048;
        let bytes = u64::from(tiles.y) * row_bytes;
        let offset = self.bytes;
        self.bytes = offset.checked_add(bytes).ok_or(Issue::Budget)?;
        u32::try_from(self.bytes / 8).map_err(|_| Issue::Binding)?;
        self.rows.push([
            rect.min.x,
            rect.min.y,
            rect.max.x,
            rect.max.y,
            u32::try_from(offset / 8).map_err(|_| Issue::Binding)?,
            alpha.to_bits(),
        ]);
        self.strips.push(Strip {
            draw,
            alpha,
            source: u64::from(first.y) * stride + u64::from(first.x) * 2048,
            offset,
            stride,
            row_bytes: if row_bytes == stride {
                bytes
            } else {
                row_bytes
            },
            rows: if row_bytes == stride { 1 } else { tiles.y },
        });
        self.regions.push(rect);
        Ok(())
    }
}

// Split the union into disjoint bands. Drawing overlapping scissors would
// blend the same MSAA samples twice. The glow pass owns its separate halo.
fn disjoint(rects: &[URect]) -> Vec<URect> {
    let mut edges: Vec<_> = rects.iter().flat_map(|r| [r.min.y, r.max.y]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut result: Vec<URect> = Vec::new();
    let mut intervals = Vec::new();
    for span in edges.windows(2) {
        let (top, bottom) = (span[0], span[1]);
        intervals.clear();
        intervals.extend(
            rects
                .iter()
                .filter(|r| r.min.y <= top && r.max.y >= bottom)
                .map(|r| (r.min.x, r.max.x)),
        );
        intervals.sort_unstable();
        for &(left, right) in &intervals {
            if let Some(last) = result.last_mut()
                && last.min.y == top
                && left <= last.max.x
            {
                last.max.x = last.max.x.max(right);
            } else {
                result.push(URect::new(left, top, right, bottom));
            }
        }
    }
    result
}

#[derive(Component)]
pub(in crate::render) struct Pages {
    #[cfg(test)]
    trace: Option<Arc<tests::profile::Trace>>,
    #[cfg(test)]
    bounds: Vec<URect>,
    pipeline: RenderPipeline,
    strips: Vec<Strip>,
    regions: Vec<URect>,
    hits: Buffer,
    rows: Buffer,
    // High can still reject its opaque batch after mesh preparation.
    // Never expose a previous frame's winners to the mixed callback.
    empty: Buffer,
    published: AtomicBool,
}

impl Pages {
    pub(in crate::render) fn matches(&self, actors: impl Iterator<Item = (Entity, f32)>) -> bool {
        self.strips
            .iter()
            .map(|s| (s.draw, s.alpha.to_bits()))
            .eq(actors.map(|(id, alpha)| (id, alpha.to_bits())))
    }

    pub(in crate::render) fn save(
        &self,
        encoder: &mut CommandEncoder,
        index: usize,
        output: &Buffer,
    ) {
        let s = &self.strips[index];
        #[cfg(test)]
        let start = self.trace.as_ref().map(|t| t.begin_copy(encoder));
        for row in 0..u64::from(s.rows) {
            encoder.copy_buffer_to_buffer(
                output,
                s.source + row * s.stride,
                &self.hits,
                s.offset + row * s.row_bytes,
                s.row_bytes,
            );
        }
        #[cfg(test)]
        if let (Some(trace), Some(start)) = (&self.trace, start) {
            trace.end_copy(encoder, start);
        }
        if index + 1 == self.strips.len() {
            self.published.store(true, Relaxed);
        }
    }

    fn bytes(&self) -> u64 {
        self.hits.size() + self.rows.size() + self.empty.size()
    }
}

type CameraInput = (
    Entity,
    &'static ExtractedView,
    &'static ExtractedCamera,
    &'static Camera3d,
    &'static Msaa,
    &'static RenderVisibleEntities,
    Has<crate::VoxelStandardCamera>,
    Has<crate::BillboardCapture>,
    Has<crate::VoxelSurfaceOpacity>,
);

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Inputs<'w> {
    requests: Res<'w, Requests>,
    scene: Option<Res<'w, OitScene>>,
    fades: Option<Res<'w, surface::Requests>>,
    views: Res<'w, Views>,
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
}

pub(super) fn prepare(
    mut commands: Commands,
    inputs: Inputs,
    cameras: Query<CameraInput>,
    existing: Query<(Entity, Option<&Pages>), With<ProviderView>>,
    mut pool: ResMut<Pool>,
) {
    let Inputs {
        requests,
        scene,
        fades,
        views,
        device,
        queue,
    } = inputs;
    pool.rejected.clear();
    pool.charged = existing
        .iter()
        .filter_map(|(_, p)| p.map(Pages::bytes))
        .sum();
    let mut keep = EntityHashSet::default();
    if let (Some(scene), Some(fades)) = (scene, fades) {
        // High has one live indirect remap. Do not reserve unused winners
        // when multiple live High cameras must use ordinary draws.
        let high_count = cameras.iter().filter(|c| c.6 && !c.7).take(2).count();
        for (id, view, camera, settings, msaa, visible, high, capture, manual) in &cameras {
            if capture
                || manual
                || !fades.requested(id)
                || (high && high_count > 1)
                || !(high || requests.cameras.get(&id) == Some(&true))
            {
                continue;
            }
            let Some(mixed) = scene.mixed(view, visible) else {
                continue;
            };
            if pool.pipeline.is_none() && check_view(camera, view, settings, *msaa).is_ok() {
                pool.prewarm(&device);
            }
            let Some(draws) = visible.get::<BillboardDraw>() else {
                continue;
            };
            let factors: EntityHashMap<_> = fades
                .factors(id)
                .filter(|&(_, a)| a > 0. && a < 1.)
                .collect();
            if factors.is_empty() {
                continue;
            }
            let mut actors: Vec<_> = draws
                .entities_cpu_culling
                .iter()
                .filter_map(|&(draw, main)| Some((main, draw, *factors.get(&draw)?)))
                .collect();
            if actors.is_empty() || (!mixed && actors.len() == 1) {
                continue;
            }
            actors.sort_unstable_by_key(|a| a.0);
            let old = match existing.get(id) {
                Ok((_, None)) => continue, // Another provider owns this view.
                Ok((_, pages)) => pages,
                Err(_) => None,
            };
            let prepare = || {
                check_view(camera, view, settings, *msaa)?;
                let mut plan = Plan::default();
                for (_, draw, alpha) in actors {
                    plan.push(draw, alpha, fades.projected(draw, view), view.viewport.z)?;
                }
                let available = if high {
                    // High has no compute raster budget. Cap the trial pool at one binding.
                    device.limits().max_storage_buffer_binding_size
                } else {
                    let used = layout::charge(
                        views
                            .states
                            .values()
                            .flat_map(|l| &l.passes)
                            .map(|p| p.reservation),
                        requests.budget,
                    )?;
                    requests.budget.saturating_sub(used)
                };
                pool.allocate(&device, &queue, plan, old, available)
            };
            match prepare() {
                Ok(bundle) => {
                    commands.entity(id).insert(bundle);
                    keep.insert(id);
                }
                Err(reason) => {
                    warn_once!("Standard fade ordering rejected for {id:?}: {reason:?}");
                    pool.rejected.insert(id, reason);
                }
            }
        }
    }
    for (id, pages) in &existing {
        if pages.is_some() && !keep.contains(&id) {
            commands.entity(id).remove::<(Pages, ProviderView)>();
        }
    }
}

fn check_view(
    camera: &ExtractedCamera,
    view: &ExtractedView,
    settings: &Camera3d,
    msaa: Msaa,
) -> Result<(), Issue> {
    check_camera(camera, view, settings, msaa)?;
    if view.viewport.xy() != UVec2::ZERO || camera.physical_target_size != Some(view.viewport.zw())
    {
        return Err(Issue::Camera);
    }
    Ok(())
}

impl Pool {
    // Follow Bevy's native threaded pipeline compilation policy. A camera can
    // stay outside the fade band forever without allocating winner pages.
    fn prewarm(&mut self, device: &RenderDevice) {
        if !bevy::tasks::cfg::multi_threaded!()
            || cfg!(target_os = "macos")
            || ProviderView::new::<Pages>(device).is_err()
        {
            return;
        }
        let slot = Arc::clone(self.pipeline.get_or_insert_default());
        let device = device.clone();
        bevy::tasks::AsyncComputeTaskPool::get()
            .spawn(async move {
                slot.get_or_init(|| pipeline(&device));
            })
            .detach();
    }

    fn allocate(
        &mut self,
        device: &RenderDevice,
        queue: &RenderQueue,
        plan: Plan,
        old: Option<&Pages>,
        budget: u64,
    ) -> Result<(Pages, ProviderView), Issue> {
        let mut provider = ProviderView::new::<Pages>(device).map_err(|_| Issue::Binding)?;
        let regions = disjoint(&plan.regions);
        provider.set_regions(regions.clone());
        let limits = device.limits();
        let data = bytemuck::cast_slice(&plan.rows);
        let sizes = [plan.bytes, data.len() as u64, 24];
        let previous = old.map(|p| [&p.hits, &p.rows, &p.empty]);
        let reuse = |i: usize| {
            previous
                .map(|buffers| buffers[i])
                .filter(|b| b.size() == sizes[i])
        };
        let mut charge = self.charged;
        for (i, bytes) in sizes.into_iter().enumerate() {
            if bytes == 0
                || bytes
                    > limits
                        .max_storage_buffer_binding_size
                        .min(limits.max_buffer_size)
            {
                return Err(Issue::Binding);
            }
            if reuse(i).is_none() {
                charge = charge.checked_add(bytes).ok_or(Issue::Budget)?;
            }
        }
        if charge > budget {
            return Err(Issue::Budget);
        }
        self.charged = charge;
        let buffer = |i, label| {
            reuse(i).cloned().unwrap_or_else(|| {
                device.create_buffer(&BufferDescriptor {
                    label: Some(label),
                    size: sizes[i],
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            })
        };
        let rows = buffer(1, "Fade descriptors");
        queue.write_buffer(&rows, 0, data);
        Ok((
            Pages {
                // An immediate overlap may beat the worker. Initialise once
                // on either thread and preserve the very first ordered frame.
                pipeline: self
                    .pipeline
                    .get_or_insert_default()
                    .get_or_init(|| pipeline(device))
                    .clone(),
                strips: plan.strips,
                #[cfg(test)]
                trace: self.trace.clone(),
                #[cfg(test)]
                bounds: plan.regions,
                regions,
                hits: buffer(0, "Independent fade surfaces"),
                rows,
                empty: buffer(2, "Empty fade bounds"),
                published: AtomicBool::new(false),
            },
            provider,
        ))
    }
}

impl FragmentProvider for Pages {
    const BINDINGS: Bindings = Bindings {
        last: 1,
        storage: 2,
    };
    const CPU_REPLAY: QueueReplay = QueueReplay::Eight;
    const GATHER: Gather = |world, id, _, layout| bind(world, id, layout);
    const STANDALONE: Standalone = standalone;

    fn shader() -> String {
        concat!(
            include_str!("fades.wgsl"),
            r"
fn next_mesh(cursor: ptr<function, Cursor>) -> Key {
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, arrayLength(&actors));
}
fn mesh_colour(key: Key) -> vec4f { return pool[key.address].rgba; }
"
        )
        .into()
    }
}

fn bind(world: &World, id: Entity, layout: &BindGroupLayout) -> BindGroup {
    let Some(pages) = world.get::<Pages>(id) else {
        unreachable!("OIT verifies the provider component before recording")
    };
    let rows = if pages.published.load(Relaxed) {
        if let Some(layers) = world.resource::<Views>().active(id) {
            for actor in layers.passes.iter().rev().take(layers.partial) {
                actor.composed.store(1, Relaxed);
            }
        }
        &pages.rows
    } else {
        &pages.empty
    };
    world.resource::<RenderDevice>().create_bind_group(
        "Standard OIT surfaces",
        layout,
        &BindGroupEntries::sequential((pages.hits.as_entire_binding(), rows.as_entire_binding())),
    )
}

fn standalone(world: &World, id: Entity, encoder: &mut CommandEncoder) {
    let (Some(pages), Some(target), Some(depth)) = (
        world.get::<Pages>(id),
        world.get::<ViewTarget>(id),
        world.get::<ViewDepthStencilTexture>(id),
    ) else {
        return;
    };
    if !pages.published.load(Relaxed) {
        return;
    }
    let pipeline = &pages.pipeline;
    let scene = world.resource::<RenderDevice>().create_bind_group(
        "Standard OIT scene",
        &pipeline.get_bind_group_layout(0).into(),
        &BindGroupEntries::with_indices(((1, &depth.attachment.texture.default_view),)),
    );
    let actors = bind(world, id, &pipeline.get_bind_group_layout(1).into());
    #[cfg(test)]
    if let Some(trace) = &pages.trace {
        trace.stamp(encoder);
    }
    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Composite fading actors"),
        color_attachments: &[Some(target.get_color_attachment())],
        ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &*scene, &[]);
    pass.set_bind_group(1, &*actors, &[]);
    for region in &pages.regions {
        pass.set_scissor_rect(region.min.x, region.min.y, region.width(), region.height());
        pass.draw(0..3, 0..1);
    }
    #[cfg(test)]
    if let Some(trace) = &pages.trace {
        drop(pass);
        trace.stamp(encoder);
    }
}

// Keep the fragment entry independent of compute-only mesh storage.
fn standalone_shader() -> String {
    let input = concat!(
        include_str!("fades.wgsl"),
        r"
fn next_mesh(cursor: ptr<function, Cursor>) -> Key { return NO_KEY; }
fn mesh_colour(key: Key) -> vec4f { return vec4f(0.); }
"
    );
    ResolveShader::mixed_source(input, 128, Pages::CPU_REPLAY)
}

fn pipeline(device: &RenderDevice) -> RenderPipeline {
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Standard fade ordering"),
        source: ShaderSource::Wgsl(standalone_shader().into()),
    });
    device.create_render_pipeline(&RawRenderPipelineDescriptor {
        label: Some("Standard fade ordering"),
        layout: None,
        vertex: RawVertexState {
            module: &module,
            entry_point: Some("fullscreen"),
            buffers: &[],
            compilation_options: default(),
        },
        fragment: Some(RawFragmentState {
            module: &module,
            entry_point: Some("standalone"),
            compilation_options: default(),
            targets: &[Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: default(),
            })],
        }),
        primitive: default(),
        depth_stencil: None,
        multisample: MultisampleState {
            count: 4,
            ..default()
        },
        multiview_mask: None,
        cache: None,
    })
}

#[test]
fn validate_standalone_and_mixed_entries() {
    for source in [
        standalone_shader(),
        ResolveShader::mixed_source(&Pages::shader(), 128, Pages::CPU_REPLAY),
    ] {
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}
