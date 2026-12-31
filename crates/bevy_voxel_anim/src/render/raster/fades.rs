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
    Bindings, FragmentProvider, Gather, OitScene, ProviderView, ResolveShader, Standalone,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Resource, Default)]
pub(in crate::render) struct Pool {
    pipeline: Option<RenderPipeline>,
    pub(super) charged: u64,
    pub(in crate::render) rejected: EntityHashMap<Issue>,
}

// A vertical strip is one GPU copy regardless of its height. Keep the
// narrower horizontal bounds for shader rejection and mesh binning.
#[derive(Debug)]
struct Strip {
    draw: Entity,
    alpha: f32,
    source: u64,
    offset: u64,
    bytes: u64,
}

#[derive(Default)]
struct Plan {
    strips: Vec<Strip>,
    rows: Vec<[u32; 6]>,
    bounds: Option<URect>,
    bytes: u64,
}

impl Plan {
    fn push(&mut self, draw: Entity, alpha: f32, rect: URect, width: u32) -> Result<(), Issue> {
        let stride = u64::from(width.div_ceil(8)) * 2048;
        let first = rect.min.y / 8;
        let bytes = u64::from(rect.max.y.div_ceil(8) - first) * stride;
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
            source: u64::from(first) * stride,
            offset,
            bytes,
        });
        self.bounds = Some(self.bounds.map_or(rect, |r| r.union(rect)));
        Ok(())
    }
}

#[derive(Component)]
pub(in crate::render) struct Pages {
    pipeline: RenderPipeline,
    strips: Vec<Strip>,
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
        encoder.copy_buffer_to_buffer(output, s.source, &self.hits, s.offset, s.bytes);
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
        for (id, view, camera, settings, msaa, visible, high, capture, manual) in &cameras {
            if capture || manual || !(high || requests.cameras.get(&id) == Some(&true)) {
                continue;
            }
            let Some(mixed) = scene.mixed(view, visible) else {
                continue;
            };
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
                check_camera(camera, view, settings, *msaa)?;
                if view.viewport.xy() != UVec2::ZERO
                    || camera.physical_target_size != Some(view.viewport.zw())
                {
                    return Err(Issue::Camera);
                }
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

impl Pool {
    fn allocate(
        &mut self,
        device: &RenderDevice,
        queue: &RenderQueue,
        plan: Plan,
        old: Option<&Pages>,
        budget: u64,
    ) -> Result<(Pages, ProviderView), Issue> {
        let mut provider = ProviderView::new::<Pages>(device).map_err(|_| Issue::Binding)?;
        provider.set_bounds(plan.bounds);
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
                pipeline: self
                    .pipeline
                    .get_or_insert_with(|| pipeline(device))
                    .clone(),
                strips: plan.strips,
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
    const GATHER: Gather = |world, id, _, layout| bind(world, id, layout);
    const STANDALONE: Standalone = standalone;

    fn shader() -> String {
        include_str!("fades.wgsl").into()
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
    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Composite fading actors"),
        color_attachments: &[Some(target.get_color_attachment())],
        ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &*scene, &[]);
    pass.set_bind_group(1, &*actors, &[]);
    pass.draw(0..3, 0..1);
}

fn pipeline(device: &RenderDevice) -> RenderPipeline {
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Standard fade ordering"),
        source: ShaderSource::Wgsl(ResolveShader::Mixed(&Pages::shader()).source()),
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
    let source = ResolveShader::Mixed(&Pages::shader()).source();
    let module = naga::front::wgsl::parse_str(&source).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
