//! Optional selection halo shared by the two Standard producers.
use bevy::{
    camera::primitives::Aabb,
    prelude::*,
    render::{
        Extract,
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource,
            BlendState, Buffer, BufferDescriptor, BufferUsages, CachedComputePipelineId,
            CachedRenderPipelineId, ColorTargetState, CompareFunction, ComputePassDescriptor,
            ComputePipeline, ComputePipelineDescriptor, DepthStencilState, FragmentState,
            MultisampleState, PipelineCache, RenderPassDescriptor, RenderPipeline,
            RenderPipelineDescriptor, ShaderStages, StoreOp, TextureFormat, TextureSampleType,
            TextureView, VertexState,
            binding_types::{
                storage_buffer, storage_buffer_read_only, texture_2d_multisampled,
                texture_depth_2d_multisampled, uniform_buffer,
            },
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        sync_world::RenderEntity,
        view::{ExtractedView, ViewDepthStencilTexture, ViewTarget},
    },
};
use std::sync::OnceLock;

/// Opt into a steady halo on one opaque actor root. Multiple selections
/// disable this first prototype. Captures keep their original outlines.
#[derive(Component, Clone, Copy)]
pub struct VoxelSelectionGlow {
    /// Radius in physical pixels, limited to 16. Zero disables the effect.
    pub radius: f32,
    /// Straight linear colour. Alpha controls the effect strength.
    pub colour: LinearRgba,
    /// Disable to compare the distance falloff before smoothing.
    pub blur: bool,
}

impl Default for VoxelSelectionGlow {
    fn default() -> Self {
        Self {
            radius: 12.,
            colour: Color::srgba(50. / 255., 223. / 255., 250. / 255., 0.75).to_linear(),
            blur: true,
        }
    }
}

struct Actor {
    draw: Entity,
    style: VoxelSelectionGlow,
    world: Mat4,
    bounds: Option<Aabb>,
}

#[derive(Resource, Default)]
pub(super) struct Selection {
    actor: Option<Actor>,
    pipelines: [OnceLock<Pipelines>; 2],
}

type SelectedDraw = (
    RenderEntity,
    &'static GlobalTransform,
    Option<&'static Aabb>,
);

pub(super) fn extract(
    roots: Extract<Query<(&VoxelSelectionGlow, &Children)>>,
    draws: Extract<Query<SelectedDraw, With<super::BillboardDraw>>>,
    mut selection: ResMut<Selection>,
) {
    selection.actor = None;
    let Ok((&style, children)) = roots.single() else {
        return;
    };
    if !style.radius.is_finite()
        || style.radius <= 0.
        || style.colour.alpha <= 0.
        || !style.colour.to_vec4().is_finite()
    {
        return;
    }
    if let Some((draw, transform, bounds)) = children.iter().find_map(|e| draws.get(e).ok()) {
        selection.actor = Some(Actor {
            draw,
            style,
            world: transform.to_matrix(),
            bounds: bounds.copied(),
        });
    }
}

// Keep the half-resolution grid locked to the viewport. Allow three half-resolution
// texels either side for the seven-tap blur, then 4 px for interpolation and seeding.
fn region(size: UVec2, clip: Mat4, bounds: Option<Aabb>, radius: f32) -> Option<URect> {
    let full = URect::from_corners(UVec2::ZERO, size);
    let Some(bounds) = bounds else {
        return Some(full);
    };
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let sign = Vec3::select(
            BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0),
            Vec3::ONE,
            Vec3::NEG_ONE,
        );
        let local = Vec3::from(bounds.center) + sign * Vec3::from(bounds.half_extents);
        let p = clip * local.extend(1.);
        if p.w <= 0. || !p.is_finite() {
            return Some(full);
        }
        let pixel = (p.xy() / p.w * Vec2::new(0.5, -0.5) + 0.5) * size.as_vec2();
        lo = lo.min(pixel);
        hi = hi.max(pixel);
    }
    let padding = radius.ceil() + 10.;
    let min = (lo - padding).floor().as_uvec2() / 2 * 2;
    let max = (hi + padding).ceil().as_uvec2().min(size);
    min.cmplt(max).all().then_some(URect { min, max })
}

#[derive(Clone, Copy)]
pub(super) enum Source<'a> {
    Hardware(&'a TextureView, &'a TextureView),
    Raster(&'a Buffer, &'a Buffer),
}

pub(super) struct Pass {
    rect: URect,
    params: Buffer,
    field: Buffer,
    compute: Vec<ComputePipeline>,
    present: RenderPipeline,
}

impl Selection {
    pub(super) fn matches(&self, entity: Entity) -> bool {
        self.actor.as_ref().is_some_and(|a| a.draw == entity)
    }

    pub(super) fn prepare(
        &self,
        previous: Option<Pass>,
        view: &ExtractedView,
        owner: Option<u32>,
        hardware: bool,
        (device, queue, server, cache): (&RenderDevice, &RenderQueue, &AssetServer, &PipelineCache),
    ) -> Option<Pass> {
        let actor = self.actor.as_ref()?;
        let slot = owner?;
        let style = actor.style;
        let radius = style.radius.min(16.);
        let clip = view.clip_from_view * view.world_from_view.to_matrix().inverse() * actor.world;
        let size = view.viewport.zw();
        let rect = region(size, clip, actor.bounds, radius)?;
        let extent = (rect.size() + 1) / 2;
        let bytes = u64::from(extent.x) * u64::from(extent.y) * 16;
        if bytes > device.limits().max_storage_buffer_binding_size {
            return None;
        }
        let pipelines = self.pipelines[usize::from(hardware)]
            .get_or_init(|| Pipelines::new(cache, server, hardware));
        let present = cache.get_render_pipeline(pipelines.present)?.clone();
        let steps = if style.blur { 7 } else { 5 };
        let compute = pipelines.compute[..steps]
            .iter()
            .map(|id| cache.get_compute_pipeline(*id).cloned())
            .collect::<Option<Vec<_>>>()?;
        let mut pass = previous
            .filter(|p| p.field.size() >= bytes)
            .unwrap_or_else(|| Pass {
                rect,
                params: device.create_buffer(&BufferDescriptor {
                    label: Some("Selection parameters"),
                    size: 64,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                field: device.create_buffer(&BufferDescriptor {
                    label: Some("Half-resolution selection pages"),
                    size: bytes,
                    usage: BufferUsages::STORAGE,
                    mapped_at_creation: false,
                }),
                compute: Vec::new(),
                present: present.clone(),
            });
        let c = style.colour;
        let a = c.alpha.clamp(0., 1.);
        let words = [
            rect.min.x,
            rect.min.y,
            extent.x,
            extent.y,
            size.x,
            size.y,
            slot + 1,
            radius.to_bits(),
            (c.red * a).to_bits(),
            (c.green * a).to_bits(),
            (c.blue * a).to_bits(),
            a.to_bits(),
            view.viewport.x,
            view.viewport.y,
            0,
            0,
        ];
        queue.write_buffer(&pass.params, 0, bytemuck::cast_slice(&words));
        pass.rect = URect {
            min: rect.min + view.viewport.xy(),
            max: rect.max + view.viewport.xy(),
        };
        pass.compute = compute;
        pass.present = present;
        Some(pass)
    }
}

struct Pipelines {
    compute: [CachedComputePipelineId; 7],
    present: CachedRenderPipelineId,
}

impl Pipelines {
    fn new(cache: &PipelineCache, server: &AssetServer, hardware: bool) -> Self {
        let shader = server.load("embedded://bevy_voxel_anim/shaders/raster/selection.wesl");
        let (owner, depth) = if hardware {
            (
                texture_2d_multisampled(TextureSampleType::Uint),
                texture_depth_2d_multisampled(),
            )
        } else {
            (
                storage_buffer_read_only::<UVec2>(false),
                storage_buffer_read_only::<UVec2>(false),
            )
        };
        let entries = BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<[UVec4; 4]>(false),
                storage_buffer_read_only::<UVec2>(false),
                storage_buffer::<UVec2>(false),
                owner,
                depth,
            ),
        );
        let layout = BindGroupLayoutDescriptor::new("Selection field", &entries);
        let compute = [
            "seed",
            "jump8",
            "jump4",
            "jump2",
            "jump1",
            "horizontal",
            "vertical",
        ]
        .map(|name| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(name.into()),
                shader: shader.clone(),
                entry_point: Some(name.into()),
                layout: vec![layout.clone()],
                shader_defs: if hardware {
                    vec!["HARDWARE".into()]
                } else {
                    vec![]
                },
                ..default()
            })
        });
        let entries = BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            (
                (0, uniform_buffer::<[UVec4; 4]>(false)),
                (1, storage_buffer_read_only::<UVec2>(false)),
                (5, storage_buffer_read_only::<UVec2>(false)),
            ),
        );
        let present = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("Selection halo".into()),
            layout: vec![BindGroupLayoutDescriptor::new("Selection halo", &entries)],
            vertex: VertexState {
                shader: shader.clone(),
                entry_point: Some("triangle".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader,
                entry_point: Some("halo".into()),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: default(),
                })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState {
                count: 4,
                ..default()
            },
            ..default()
        });
        Self { compute, present }
    }
}

impl Pass {
    pub(super) fn record(
        &self,
        ctx: &mut RenderContext,
        device: &RenderDevice,
        target: &ViewTarget,
        depth: &ViewDepthStencilTexture,
        ink: &Buffer,
        source: Source,
    ) {
        let (owner, z) = match source {
            Source::Hardware(a, b) => (
                BindingResource::TextureView(a),
                BindingResource::TextureView(b),
            ),
            Source::Raster(a, b) => (a.as_entire_binding(), b.as_entire_binding()),
        };
        let group = device.create_bind_group(
            "Selection field",
            &self.compute[0].get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                self.params.as_entire_binding(),
                ink.as_entire_binding(),
                self.field.as_entire_binding(),
                owner,
                z,
            )),
        );
        let size = self.rect.size();
        {
            let mut pass = ctx
                .command_encoder()
                .begin_compute_pass(&ComputePassDescriptor {
                    label: Some("Selection field"),
                    ..default()
                });
            pass.set_bind_group(0, &*group, &[]);
            for step in &self.compute {
                pass.set_pipeline(step);
                pass.dispatch_workgroups(size.x.div_ceil(16), size.y.div_ceil(16), 1);
            }
        }
        let group = device.create_bind_group(
            "Selection halo",
            &self.present.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (0, self.params.as_entire_binding()),
                (1, ink.as_entire_binding()),
                (5, self.field.as_entire_binding()),
            )),
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("Selection halo"),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        pass.set_scissor_rect(self.rect.min.x, self.rect.min.y, size.x, size.y);
        pass.set_render_pipeline(&self.present);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::test_support::shader::{kernel_bindings, validate};

    #[test]
    fn selection_reads_standard_and_only_writes_its_own_pages() {
        for flags in [None, Some("HARDWARE")] {
            let module = validate(include_str!("../shaders/raster/selection.wesl"), flags).unwrap();
            assert_eq!(kernel_bindings(&module, "seed"), [0, 1, 2, 3, 4]);
            for step in ["jump8", "jump4", "jump2", "jump1", "horizontal", "vertical"] {
                assert_eq!(kernel_bindings(&module, step), [0, 2]);
            }
            assert_eq!(kernel_bindings(&module, "halo"), [0, 1, 5]);
        }
    }

    #[test]
    fn selection_bounds_include_filter_support_and_clip_at_odd_edges() {
        let size = UVec2::new(801, 601);
        let bounds = Some(Aabb::default());
        let centre = region(size, Mat4::IDENTITY, bounds, 12.).unwrap();
        assert_eq!(centre.min, UVec2::new(378, 278));
        assert_eq!(centre.max, UVec2::new(423, 323));
        let edge = Mat4::from_translation(Vec3::new(1., -1., 0.));
        assert_eq!(region(size, edge, bounds, 6.).unwrap().max, size);
        let outside = Mat4::from_translation(Vec3::X * 2.);
        assert!(region(size, outside, bounds, 6.).is_none());
        assert_eq!(region(size, Mat4::ZERO, bounds, 6.).unwrap().size(), size);
    }
}
