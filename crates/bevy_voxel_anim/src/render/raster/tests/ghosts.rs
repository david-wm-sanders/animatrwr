//! Two independent Standard camera passes feed the mixed MSAA resolver.
//! Only the test oracle reads the winners back.
mod check;
use crate::{
    bounds::BoneBounds,
    components::SkeletonData,
    point_buffer::pack_points,
    render::{
        Character,
        raster::{
            layout::Reservation,
            pass::CameraPass,
            pipelines::{Pipelines, Slot},
        },
        test_support::{
            camera::render_id,
            culling,
            raster::Instance,
            scene::{ready, running_cowboy},
            screenshot, supervised_device, target, update_until,
        },
    },
};
use bevy::{
    camera::Hdr,
    core_pipeline::{
        core_3d::main_opaque_pass_3d,
        schedule::{Core3d, Core3dSystems},
        tonemapping::{DebandDither, Tonemapping},
    },
    prelude::{Camera as BevyCamera, *},
    render::{
        Render, RenderApp, RenderSystems,
        render_resource::{
            BindGroup as Group, BindGroupEntries, BindGroupLayout as Layout, BufferInitDescriptor,
            BufferUsages, CommandEncoder, PipelineCache, RenderPipeline,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        settings::RenderResources,
        view::{ExtractedView, ViewDepthStencilTexture, ViewTarget},
    },
};
use bevy_msaa_oit::{
    MsaaOit, MsaaOitDiagnostics, MsaaOitParticipant, MsaaOitPlugin,
    experimental::{Bindings, FragmentProvider, Gather, ProviderView, ResolveShader, Standalone},
};
use bevy_rwr_assets::{AnimationClip, MAX_BONES, VoxelModelAsset};
use std::sync::atomic::{AtomicBool, Ordering};

const SIDE: u32 = 256;
const EXTENT: UVec2 = UVec2::splat(SIDE);

#[derive(Resource)]
struct Host(RenderResources);

#[derive(Resource)]
struct GhostPipelines(Pipelines);

struct Cloud {
    pass: CameraPass,
    model: VoxelModelAsset,
    clip: AnimationClip,
    bounds: BoneBounds,
}

impl Cloud {
    fn new(world: &World, model: VoxelModelAsset, clip: AnimationClip) -> Self {
        let device = world.resource::<RenderDevice>();
        let bounds = BoneBounds::new(&model.points);
        let inputs = [
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Ghost points"),
                contents: bytemuck::cast_slice(&pack_points(&model.points)),
                usage: BufferUsages::STORAGE,
            }),
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Ghost pose"),
                contents: bytemuck::cast_slice(&[Mat4::IDENTITY; MAX_BONES]),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            }),
        ];
        let reservation = Reservation::estimate(
            UVec4::new(0, 0, SIDE, SIDE),
            EXTENT,
            &[u32::try_from(model.points.len()).unwrap()],
            inputs.each_ref().map(|b| (b.id(), b.size())),
            &device.limits(),
        )
        .unwrap();
        let ready = world
            .resource::<GhostPipelines>()
            .0
            .ready(
                world.resource::<PipelineCache>(),
                &reservation.layout,
                false,
            )
            .unwrap();
        let pass = CameraPass::new(device, reservation, inputs, ready, None, None, None);
        Self {
            pass,
            model,
            clip,
            bounds,
        }
    }

    fn update(
        &mut self,
        queue: &RenderQueue,
        view: &ExtractedView,
        position: Vec3,
        time: f32,
    ) -> URect {
        let mut skeleton = SkeletonData::default();
        let cycle = time * self.clip.speed / self.clip.end_time;
        crate::PoseSampler::default().sample_paused_pose(
            &mut skeleton,
            &self.model,
            &self.clip,
            cycle.fract() * self.clip.end_time,
        );
        let mut draw = Instance::new(0..self.model.points.len());
        draw.pose = skeleton.skin_matrices;
        draw.world = Mat4::from_translation(position);
        queue.write_buffer(
            &self.pass.buffers[&Slot::Poses],
            0,
            bytemuck::cast_slice(&draw.pose),
        );
        let row = Character::new(
            &GlobalTransform::from_translation(position),
            0,
            0,
            &crate::SkinnedUniforms::default(),
        )
        .unwrap();
        self.pass.update(
            queue,
            view,
            &[row],
            &[u32::try_from(self.model.points.len()).unwrap()],
            default(),
            None,
        );

        self.pass.prepare_contours(
            queue,
            view.viewport,
            URect::from_corners(UVec2::ZERO, EXTENT),
            UVec4::ZERO,
            crate::render::standard::ContourOrder::Planes,
        );

        // Expand the projected bounds for Standard contours. A near-plane
        // intersection must still include the whole camera.
        let camera = culling::Camera {
            size: EXTENT,
            view: view.world_from_view.compute_transform(),
            projection: PerspectiveProjection {
                aspect_ratio: 1.,
                ..default()
            },
        };
        let [x, y, right, bottom, _] =
            culling::query(&culling::Character::posed(&draw, &self.bounds), &camera);
        if x >= right || y >= bottom {
            return URect::new(0, 0, SIDE, SIDE);
        }
        let shell = UVec2::splat(4);
        URect::from_corners(
            UVec2::new(x, y).saturating_sub(shell),
            (UVec2::new(right, bottom) + shell).min(EXTENT),
        )
    }
}

#[derive(Component)]
struct Ghosts {
    states: [Cloud; 2],
    positions: [Vec3; 2],
    time: f32,
    bounded: bool,
    pair: RenderPipeline,
    mixed: AtomicBool,
}

impl FragmentProvider for Ghosts {
    const BINDINGS: Bindings = Bindings {
        last: 1,
        storage: 2,
    };
    const GATHER: Gather = gather;
    const STANDALONE: Standalone = alone;
    fn shader() -> String {
        include_str!("ghosts/provider.wgsl").into()
    }
}

#[test]
fn validate_ghost_resolver() {
    let shader = ResolveShader::Mixed(&Ghosts::shader()).source();
    let module = naga::front::wgsl::parse_str(&shader).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

fn bindings(world: &World, ghosts: &Ghosts, layout: &Layout) -> Group {
    let [a, b] = ghosts
        .states
        .each_ref()
        .map(|s| &s.pass.buffers[&Slot::Output]);
    world.resource::<RenderDevice>().create_bind_group(
        "Compute ghost surfaces",
        layout,
        &BindGroupEntries::sequential((a.as_entire_binding(), b.as_entire_binding())),
    )
}

fn gather(world: &World, id: Entity, _: &mut CommandEncoder, layout: &Layout) -> Group {
    let ghosts = world.get::<Ghosts>(id).unwrap();
    ghosts.mixed.store(true, Ordering::Relaxed);
    bindings(world, ghosts, layout)
}

fn alone(world: &World, id: Entity, encoder: &mut CommandEncoder) {
    let ghosts = world.get::<Ghosts>(id).unwrap();
    ghosts.mixed.store(false, Ordering::Relaxed);
    draw_surfaces(world, id, encoder, &ghosts.pair, |layout| {
        bindings(world, ghosts, layout)
    });
}

fn draw_surfaces(
    world: &World,
    id: Entity,
    encoder: &mut CommandEncoder,
    pipeline: &RenderPipeline,
    bind_pages: impl FnOnce(&Layout) -> Group,
) {
    let target = world.get::<ViewTarget>(id).unwrap();
    let depth = world.get::<ViewDepthStencilTexture>(id).unwrap();
    let scene = world.resource::<RenderDevice>().create_bind_group(
        "Ghost scene depth",
        &pipeline.get_bind_group_layout(0).into(),
        &BindGroupEntries::with_indices(((1, &depth.attachment.texture.default_view),)),
    );
    let pages = bind_pages(&pipeline.get_bind_group_layout(1).into());
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Clouds without meshes"),
        color_attachments: &[Some(target.get_color_attachment())],
        ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &*scene, &[]);
    pass.set_bind_group(1, &*pages, &[]);
    pass.draw(0..3, 0..1);
}

fn surface_pipeline(
    device: &RenderDevice,
    source: std::borrow::Cow<'static, str>,
) -> RenderPipeline {
    let shader = device.create_and_validate_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Pair control"),
        source: wgpu::ShaderSource::Wgsl(source),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Pair control"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("fullscreen"),
            compilation_options: default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("pair"),
            compilation_options: default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: 4,
            ..default()
        },
        multiview_mask: None,
        cache: None,
    })
}

fn connect(app: &mut App, cam: Entity) {
    let id = render_id(app, cam);
    let w = app.sub_app_mut(RenderApp).world_mut();
    let device = w.resource::<RenderDevice>();
    let provider = ProviderView::new::<Ghosts>(device).unwrap();
    let states = [LinearRgba::RED, LinearRgba::BLUE].map(|colour| {
        let mut model = crate::plugin_tests::arm();
        for point in &mut model.points {
            point.color = colour;
        }
        let clip = crate::plugin_tests::clips()
            .clips
            .into_iter()
            .next()
            .unwrap();
        Cloud::new(w, model, clip)
    });
    let ghosts = Ghosts {
        states,
        positions: [Vec3::Z * 2., Vec3::NEG_Z * 2.],
        time: 0.,
        bounded: true,
        pair: surface_pipeline(device, ResolveShader::Mixed(&Ghosts::shader()).source()),
        mixed: default(),
    };
    w.entity_mut(id).insert((provider, ghosts));
    app.world_mut().entity_mut(cam).insert(MsaaOit::default());
}

fn record(
    queue: Res<RenderQueue>,
    mut views: Query<(&ExtractedView, &mut Ghosts, &mut ProviderView)>,
) {
    for (view, mut pair, mut provider) in &mut views {
        let Ghosts {
            states,
            positions,
            time,
            bounded,
            ..
        } = &mut *pair;
        let [a, b] = std::array::from_fn(|i| states[i].update(&queue, view, positions[i], *time));
        provider.set_bounds(bounded.then(|| a.union(b)));
    }
}

fn dispatch(
    view: ViewQuery<(&Ghosts, &ViewDepthStencilTexture)>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (pair, depth) = view.into_inner();
    for cloud in &pair.states {
        cloud.pass.rasterise(
            &device,
            depth,
            &mut ctx,
            true,
            &cloud.pass.buffers[&Slot::Output],
        );
    }
}

fn setup(app: &mut App, gpu: RenderResources) {
    app.add_plugins((MsaaOitPlugin, crate::VoxelAnimPlugin));
    app.sub_app_mut(RenderApp).insert_resource(Host(gpu));
    app.sub_app_mut(RenderApp)
        .add_systems(Render, record.in_set(RenderSystems::Queue))
        .add_systems(
            Core3d,
            dispatch
                .after(main_opaque_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}

fn eye(z: f32) -> Transform {
    Transform::from_xyz(0., 1., z).looking_at(Vec3::Y, Vec3::Y)
}

fn camera_pair(app: &mut App) -> Entity {
    let id = ghost_camera(app);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let pipes = Pipelines::queue(
        world.resource::<PipelineCache>(),
        world.resource::<AssetServer>(),
        false,
    );
    world.insert_resource(GhostPipelines(pipes));
    update_until(app, |app| {
        let w = app.sub_app(RenderApp).world();
        let layout = crate::render::raster::layout::Layout::new(
            EXTENT,
            &[1],
            &w.resource::<RenderDevice>().limits(),
        )
        .unwrap();
        w.resource::<GhostPipelines>()
            .0
            .ready(w.resource::<PipelineCache>(), &layout, false)
            .is_some()
    });
    connect(app, id);
    id
}

fn ghost_camera(app: &mut App) -> Entity {
    let size = EXTENT;
    let image = target(app, size.x, size.y);
    let id = app
        .world_mut()
        .spawn((
            Camera3d {
                depth_texture_usages: (wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            BevyCamera {
                clear_color: Color::linear_rgb(0., 1., 0.).into(),
                ..default()
            },
            image,
            Hdr,
            Msaa::Sample4,
            Tonemapping::None,
            DebandDither::Disabled,
            eye(12.),
        ))
        .id();
    app.update();
    id
}
