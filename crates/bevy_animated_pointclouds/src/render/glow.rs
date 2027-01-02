//! Optional selection halo shared by the two Standard producers.
use bevy::{
    camera::primitives::Aabb,
    ecs::entity::EntityHashMap,
    prelude::*,
    render::{
        Extract,
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource,
            BlendState, Buffer, BufferDescriptor, BufferUsages, CachedComputePipelineId,
            CachedRenderPipelineId, ColorTargetState, CompareFunction, ComputePassDescriptor,
            ComputePipeline, ComputePipelineDescriptor, DepthStencilState, FragmentState,
            MultisampleState, PipelineCache, RenderPassDescriptor, RenderPipeline,
            RenderPipelineDescriptor, ShaderStages, StoreOp, TextureFormat, TextureView,
            VertexState,
            binding_types::{
                storage_buffer, storage_buffer_read_only, texture_depth_2d_multisampled,
                uniform_buffer,
            },
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        sync_world::RenderEntity,
        view::{ExtractedView, ViewDepthStencilTexture},
    },
};
use std::sync::OnceLock;

pub use bevy_animated_pointclouds::VoxelSelectionGlow;
struct Actor {
    root: Entity,
    style: VoxelSelectionGlow,
    world: Mat4,
    bounds: Option<Aabb>,
}

#[derive(Resource, Default)]
pub(super) struct Selection {
    actors: EntityHashMap<Actor>,
    pipelines: [OnceLock<Pipelines>; 2],
}

type SelectedDraw = (
    RenderEntity,
    &'static GlobalTransform,
    Option<&'static Aabb>,
);

pub(super) fn extract(
    roots: Extract<Query<(Entity, &VoxelSelectionGlow, Option<&Children>)>>,
    draws: Extract<Query<SelectedDraw, With<super::BillboardDraw>>>,
    mut selection: ResMut<Selection>,
) {
    selection.actors.clear();
    for (root, &style, children) in &roots {
        if !style.is_active() {
            continue;
        }
        if let Some((draw, transform, bounds)) = draws
            .get(root)
            .ok()
            .or_else(|| children?.iter().find_map(|e| draws.get(e).ok()))
        {
            selection.actors.insert(
                draw,
                Actor {
                    root,
                    style,
                    world: transform.to_matrix(),
                    bounds: bounds.copied(),
                },
            );
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Surface {
    Opaque(u32),
    // The private pass has exactly one owner, independent of opaque slots.
    Fading(f32),
}

#[derive(Clone, Copy)]
struct Owner {
    root: Entity,
    source: Subject,
    surface: Surface,
}

#[derive(Clone, Copy)]
enum Subject {
    Live(Entity),
    Frozen(VoxelSelectionGlow),
}

/// Choose after per-view culling and fade routing. Hardware slots and raster
/// draw ranks can change from frame to frame and must never decide priority.
#[derive(Clone, Copy, Default)]
pub(super) struct Owners([Option<Owner>; 2]);

impl Owners {
    // Match the two high bits of the Standard depth word. Assign these
    // before clipping fields so a surviving second owner keeps its tag.
    const TAGS: [u32; 2] = [1 << 30, 2 << 30];

    // High indexes the shared character table. Ultra numbers the single
    // photograph from zero. Neither may consult the live root after F12.
    pub(super) fn photograph(capture: &crate::BillboardCapture, slot: u32) -> Self {
        let owner = capture.glow.map(|style| Owner {
            root: capture.entity,
            source: Subject::Frozen(style),
            surface: Surface::Opaque(slot),
        });
        Self([owner, None])
    }

    // A frozen height fade has its own render entity. Use that identity to
    // schedule the halo beside its private ink, independently of the live root.
    pub(super) fn private_photograph(
        capture: &crate::BillboardCapture,
        draw: Entity,
        alpha: f32,
    ) -> Self {
        Self([
            capture.glow.map(|style| Owner {
                root: draw,
                source: Subject::Frozen(style),
                surface: Surface::Fading(alpha),
            }),
            None,
        ])
    }

    pub(super) fn mark(self, paints: &mut [[u32; 5]]) {
        for (owner, tag) in self.0.into_iter().zip(Self::TAGS) {
            if let Some(Owner {
                surface: Surface::Opaque(slot),
                ..
            }) = owner
            {
                paints[slot as usize][4] |= tag;
            }
        }
    }

    fn insert(&mut self, mut candidate: Owner) {
        for entry in &mut self.0 {
            match entry {
                None => {
                    *entry = Some(candidate);
                    return;
                }
                Some(owner) if owner.root == candidate.root => return,
                Some(owner) if candidate.root < owner.root => std::mem::swap(owner, &mut candidate),
                Some(_) => {}
            }
        }
    }
}

// Keep the half-resolution grid locked to the viewport. Allow three half-resolution
// texels either side for the seven-tap blur, then 4 px for interpolation and seeding.
pub(super) fn region(size: UVec2, clip: Mat4, bounds: Option<Aabb>, radius: f32) -> Option<URect> {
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
    Hardware(&'a TextureView),
    Raster(&'a Buffer),
}

pub(super) struct Pass {
    last_private: Option<Entity>,
    first: Field,
    second: Option<Field>,
    present: RenderPipeline,
}

struct Field {
    private: Option<Entity>,
    rect: URect,
    params: Buffer,
    pages: Buffer,
    compute: Vec<ComputePipeline>,
}

impl Selection {
    pub(super) fn consider(&self, owners: &mut Owners, draw: Entity, surface: Surface) {
        if let Some(actor) = self.actors.get(&draw) {
            owners.insert(Owner {
                root: actor.root,
                source: Subject::Live(draw),
                surface,
            });
        }
    }

    pub(super) fn prepare(
        &self,
        previous: Option<Pass>,
        view: &ExtractedView,
        owners: Owners,
        hardware: bool,
        pages: Option<&super::raster::fades::Pages>,
        (device, queue, server, cache): (&RenderDevice, &RenderQueue, &AssetServer, &PipelineCache),
    ) -> Option<Pass> {
        let [Some(first), second] = owners.0 else {
            return None;
        };
        let pipelines = self.pipelines[usize::from(hardware)]
            .get_or_init(|| Pipelines::new(cache, server, hardware));
        let (old_first, old_second) = previous.map_or((None, None), |p| (Some(p.first), p.second));
        let mixed = owners
            .0
            .iter()
            .flatten()
            .any(|o| matches!(o.surface, Surface::Fading(_)));
        let prepare = |owner: Owner, tag, old| {
            let frozen;
            let actor = match owner.source {
                Subject::Live(draw) => self.actors.get(&draw)?,
                Subject::Frozen(style) => {
                    // Frozen draws have no live bounds. Use the capture viewport
                    // so a deliberately cropped halo reaches the image edge.
                    frozen = Actor {
                        root: owner.root,
                        style,
                        world: Mat4::IDENTITY,
                        bounds: None,
                    };
                    &frozen
                }
            };
            let opacity = match owner.surface {
                Surface::Opaque(_) => None,
                Surface::Fading(alpha) => Some(alpha),
            };
            let draw = match owner.source {
                Subject::Live(id) if opacity.is_some() => Some(id),
                Subject::Frozen(_) if opacity.is_some() => Some(owner.root),
                _ => None,
            };
            let settings = FieldSettings {
                tag,
                opacity,
                draw,
                page: draw.and_then(|d| pages?.ink_page(d)).unwrap_or_default(),
                save_ink: mixed && second.is_some(),
                paired: second.is_some(),
            };
            actor.prepare_field(old, view, settings, pipelines, (device, queue, cache))
        };
        let first = prepare(first, Owners::TAGS[0], old_first);
        let second = second.and_then(|s| prepare(s, Owners::TAGS[1], old_second));
        let (first, second) = match (first, second) {
            (Some(a), b) => (a, b),
            (None, b) => (b?, None),
        };
        let present = cache
            .get_render_pipeline(pipelines.present[usize::from(second.is_some())])?
            .clone();
        #[cfg(test)]
        if let Some(pages) = pages {
            pages
                .paired_glow
                .store(second.is_some(), std::sync::atomic::Ordering::Relaxed);
        }
        Some(Pass {
            last_private: None,
            first,
            second,
            present,
        })
    }
}

struct FieldSettings {
    page: UVec4,
    tag: u32,
    opacity: Option<f32>,
    draw: Option<Entity>,
    save_ink: bool,
    paired: bool,
}

impl Actor {
    fn prepare_field(
        &self,
        previous: Option<Field>,
        view: &ExtractedView,
        settings: FieldSettings,
        pipelines: &Pipelines,
        (device, queue, cache): (&RenderDevice, &RenderQueue, &PipelineCache),
    ) -> Option<Field> {
        let style = self.style;
        let radius = style.radius.min(16.);
        let clip = view.clip_from_view * view.world_from_view.to_matrix().inverse() * self.world;
        let size = view.viewport.zw();
        let rect = region(size, clip, self.bounds, radius)?;
        let extent = (rect.size() + 1) / 2;
        // Pairs preserve an unblurred silhouette in page 2.x. Its other
        // word holds the opaque sample mask when a partner fades.
        let stride = if settings.paired { 24 } else { 16 };
        let bytes = u64::from(extent.x) * u64::from(extent.y) * stride;
        if bytes > device.limits().max_storage_buffer_binding_size {
            return None;
        }
        let steps = if style.blur { 7 } else { 5 };
        let compute = pipelines.compute[..steps]
            .iter()
            .map(|id| cache.get_compute_pipeline(*id).cloned())
            .collect::<Option<Vec<_>>>()?;
        let mut pass = previous
            .filter(|p| p.pages.size() >= bytes)
            .unwrap_or_else(|| Field {
                private: None,
                rect,
                params: device.create_buffer(&BufferDescriptor {
                    label: Some("Selection parameters"),
                    size: 96,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                pages: device.create_buffer(&BufferDescriptor {
                    label: Some("Half-resolution selection pages"),
                    size: bytes,
                    usage: BufferUsages::STORAGE,
                    mapped_at_creation: false,
                }),
                compute: Vec::new(),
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
            settings.tag,
            radius.to_bits(),
            (c.red * a).to_bits(),
            (c.green * a).to_bits(),
            (c.blue * a).to_bits(),
            a.to_bits(),
            view.viewport.x,
            view.viewport.y,
            rect.max.x,
            rect.max.y,
            settings.opacity.unwrap_or_default().to_bits(),
            u32::from(settings.save_ink),
            view.clip_from_view.w_axis.z.to_bits(),
            u32::from(settings.paired),
            settings.page.x,
            settings.page.y,
            settings.page.z,
            settings.page.w,
        ];
        queue.write_buffer(&pass.params, 0, bytemuck::cast_slice(&words));
        pass.rect = URect {
            min: rect.min + view.viewport.xy(),
            max: rect.max + view.viewport.xy(),
        };
        pass.private = settings.draw;
        pass.compute = compute;
        Some(pass)
    }
}

struct Pipelines {
    compute: [CachedComputePipelineId; 7],
    present: [CachedRenderPipelineId; 2],
}

impl Pipelines {
    fn new(cache: &PipelineCache, server: &AssetServer, hardware: bool) -> Self {
        let shader =
            server.load("embedded://bevy_animated_pointclouds/shaders/raster/selection.wesl");
        let depth = if hardware {
            texture_depth_2d_multisampled()
        } else {
            storage_buffer_read_only::<UVec2>(false)
        };
        let entries = BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<[UVec4; 6]>(false),
                storage_buffer_read_only::<UVec2>(false),
                storage_buffer::<UVec2>(false),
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
        let present = [false, true].map(|pair| Self::present(cache, shader.clone(), pair));
        Self { compute, present }
    }

    fn present(
        cache: &PipelineCache,
        shader: Handle<Shader>,
        pair: bool,
    ) -> CachedRenderPipelineId {
        let mut entries = BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            (
                (0, uniform_buffer::<[UVec4; 6]>(false)),
                (1, storage_buffer_read_only::<UVec2>(false)),
                (5, storage_buffer_read_only::<UVec2>(false)),
            ),
        )
        .to_vec();
        if pair {
            entries.extend_from_slice(&BindGroupLayoutEntries::with_indices(
                ShaderStages::FRAGMENT,
                (
                    (6, uniform_buffer::<[UVec4; 6]>(false)),
                    (7, storage_buffer_read_only::<UVec2>(false)),
                    (8, texture_depth_2d_multisampled()),
                ),
            ));
        }
        cache.queue_render_pipeline(RenderPipelineDescriptor {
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
                shader_defs: if pair { vec!["PAIR".into()] } else { vec![] },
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
        })
    }
}

impl Field {
    fn compute(
        &self,
        ctx: &mut RenderContext,
        device: &RenderDevice,
        ink: &Buffer,
        source: Source,
    ) {
        let z = match source {
            Source::Hardware(depth) => BindingResource::TextureView(depth),
            Source::Raster(hits) => hits.as_entire_binding(),
        };
        let group = device.create_bind_group(
            "Selection field",
            &self.compute[0].get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                self.params.as_entire_binding(),
                ink.as_entire_binding(),
                self.pages.as_entire_binding(),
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
    }
}

impl Pass {
    pub(super) fn order(&mut self, draws: impl Iterator<Item = Entity>) {
        self.last_private = draws
            .filter(|&id| {
                self.first.private == Some(id)
                    || self.second.as_ref().is_some_and(|f| f.private == Some(id))
            })
            .last();
    }

    /// Both paths reuse the ink buffer between actors. Refresh every pixel read by
    /// the seed pass and, on the last selected actor, by both halo draws.
    pub(super) fn ink_region(&self, draw: Entity, mut rect: URect, origin: UVec2) -> URect {
        for field in std::iter::once(&self.first).chain(&self.second) {
            if field.private == Some(draw) || self.last_private == Some(draw) {
                rect = rect.union(URect {
                    min: field.rect.min - origin,
                    max: field.rect.max - origin,
                });
            }
        }
        rect
    }

    /// Save the opaque field before High reuses its attachments. Finish the
    /// pair only once the private contours exist, before blending that surface.
    pub(super) fn record(
        &self,
        ctx: &mut RenderContext,
        device: &RenderDevice,
        colour: &super::standard::ViewColour,
        depth: &ViewDepthStencilTexture,
        (ink, source): (&Buffer, Source),
        private: Option<Entity>,
    ) {
        let fields = std::iter::once(&self.first).chain(&self.second);
        for field in fields.filter(|field| field.private == private) {
            field.compute(ctx, device, ink, source);
        }
        // Private draws arrive in main-entity order. The caller supplies
        // the last selected private draw, independent of unrelated fades.
        if self.last_private != private {
            return;
        }
        let layout = self.present.get_bind_group_layout(0).into();
        let a = (0, self.first.params.as_entire_binding());
        let image = (1, ink.as_entire_binding());
        let field = (5, self.first.pages.as_entire_binding());
        let group = if let Some(second) = &self.second {
            device.create_bind_group(
                "Selection pair",
                &layout,
                &BindGroupEntries::with_indices((
                    a,
                    image,
                    field,
                    (6, second.params.as_entire_binding()),
                    (7, second.pages.as_entire_binding()),
                    (8, &depth.attachment.texture.default_view),
                )),
            )
        } else {
            device.create_bind_group(
                "Selection halo",
                &layout,
                &BindGroupEntries::with_indices((a, image, field)),
            )
        };
        let mut attachment = depth.get_attachment(StoreOp::Store);
        if self.second.is_some() {
            // Test both owners against the same read-only scene sample.
            attachment.depth_ops = None;
        }
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("Selection halo"),
            color_attachments: &[Some(colour.glow())],
            depth_stencil_attachment: Some(attachment),
            ..default()
        });
        pass.set_render_pipeline(&self.present);
        pass.set_bind_group(0, &group, &[]);
        // Only the intersection gets two draws. When both glows pass
        // depth the second draw emits their joint contribution once.
        for (index, field) in (0_u32..).zip(std::iter::once(&self.first).chain(&self.second)) {
            let rect = field.rect;
            pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
            pass.draw(0..3, index..index + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::test_support::shader::{kernel_bindings, validate};

    #[test]
    fn standalone_and_parent_effects_clear_without_bounds() {
        use bevy::{ecs::system::RunSystemOnce, render::MainWorld};
        let mut main = MainWorld::default();
        let mut render = World::new();
        render.init_resource::<Selection>();
        let [standalone, child] = std::array::from_fn(|_| render.spawn_empty().id());
        let make = |e| {
            (
                RenderEntity::from(e),
                super::super::BillboardDraw { point_count: 1 },
            )
        };
        let single = main
            .spawn((make(standalone), VoxelSelectionGlow::default()))
            .id();
        let root = main.spawn(VoxelSelectionGlow::default()).id();
        main.spawn((make(child), ChildOf(root)));
        render.insert_resource(main);
        render.run_system_once(extract).unwrap();
        let selected = &render.resource::<Selection>().actors;
        assert_eq!(selected[&standalone].root, single);
        assert!(selected[&standalone].bounds.is_none());
        assert_eq!(selected[&child].root, root);
        for id in [single, root] {
            render
                .resource_mut::<MainWorld>()
                .entity_mut(id)
                .remove::<VoxelSelectionGlow>();
        }
        render.run_system_once(extract).unwrap();
        assert!(render.resource::<Selection>().actors.is_empty());
    }

    #[test]
    fn selection_reads_standard_and_only_writes_its_own_pages() {
        for flags in [None, Some("HARDWARE")] {
            let module = validate(include_str!("../shaders/raster/selection.wesl"), flags).unwrap();
            assert_eq!(kernel_bindings(&module, "seed"), [0, 1, 2, 3]);
            for step in ["jump8", "jump4", "jump2", "jump1", "horizontal", "vertical"] {
                assert_eq!(kernel_bindings(&module, step), [0, 2]);
            }
            assert_eq!(kernel_bindings(&module, "halo"), [0, 1, 5]);
        }
        let pair = validate(
            include_str!("../shaders/raster/selection.wesl"),
            Some("PAIR"),
        )
        .unwrap();
        // Only the two-owner variant samples the scene depth attachment.
        assert_eq!(kernel_bindings(&pair, "halo"), [0, 1, 5, 6, 7, 8]);
    }

    #[test]
    fn two_owners_are_stable_across_draw_order_and_slot_changes() {
        let mut roots = [
            Entity::from_bits(1),
            Entity::from_bits(2),
            Entity::from_bits(3),
        ];
        roots.sort_unstable();
        for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [0, 0, 1]] {
            let mut owners = Owners::default();
            for (index, slot) in order.into_iter().zip(17..) {
                let root = roots[index];
                owners.insert(Owner {
                    root,
                    source: Subject::Live(root),
                    surface: Surface::Opaque(slot),
                });
            }
            let [Some(first), Some(second)] = owners.0 else {
                panic!("missing owner")
            };
            assert_eq!([first.root, second.root], [roots[0], roots[1]]);
            let mut paints = [[0; 5]; 20];
            owners.mark(&mut paints);
            assert_eq!(paints.iter().filter(|p| p[4] != 0).count(), 2);
            for (owner, tag) in [first, second].into_iter().zip(Owners::TAGS) {
                let Surface::Opaque(slot) = owner.surface else {
                    panic!("expected opaque")
                };
                assert_eq!(paints[slot as usize][4], tag);
                assert_eq!(roots[order[(slot - 17) as usize]], owner.root);
            }
        }
    }

    #[test]
    fn private_owner_keeps_priority_without_tagging_opaque_slot_zero() {
        let mut roots = [
            Entity::from_bits(1),
            Entity::from_bits(2),
            Entity::from_bits(3),
        ];
        roots.sort_unstable();
        for private in 0..2 {
            let mut owners = Owners::default();
            for i in [2, 1, 0] {
                let surface = if i == private {
                    Surface::Fading(0.5)
                } else {
                    Surface::Opaque(0)
                };
                owners.insert(Owner {
                    root: roots[i],
                    source: Subject::Live(roots[i]),
                    surface,
                });
            }
            let mut paints = [[0; 5]];
            owners.mark(&mut paints);
            assert_eq!(paints[0][4], Owners::TAGS[1 - private]);
            assert!(matches!(
                owners.0[private].unwrap().surface,
                Surface::Fading(_)
            ));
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
