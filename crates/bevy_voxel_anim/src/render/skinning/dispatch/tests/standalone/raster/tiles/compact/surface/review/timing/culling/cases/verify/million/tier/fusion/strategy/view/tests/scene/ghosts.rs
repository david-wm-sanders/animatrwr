//! Plan 25, 9.4. Two Plan 37 arms or two animated vanilla characters.
//! Two independent compute rasterisers feed the existing mesh resolver.
//! Only the test oracle reads the winners back.
mod check;
use super::*;
use bevy::{
    core_pipeline::tonemapping::DebandDither,
    prelude::{LinearRgba, World},
    render::{
        render_resource::{
            BindGroup as Group, BindGroupEntries, BindGroupLayout as Layout, CommandEncoder,
            RenderPipeline,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};
use bevy_msaa_oit::{
    MsaaOit, MsaaOitDiagnostics, MsaaOitParticipant, MsaaOitPlugin,
    experimental::{Bindings, FragmentProvider, Gather, ProviderView, ResolveShader, Standalone},
};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

const SIDE: u32 = 256;
const EXTENT: UVec2 = UVec2::splat(SIDE);

#[derive(Component)]
struct Ghosts {
    states: [State; 2],
    positions: [Vec3; 2],
    time: f32,
    bounded: bool,
    pending: Mutex<Option<[wgpu::CommandBuffer; 2]>>,
    pair: RenderPipeline,
    mixed: AtomicBool,
}

impl FragmentProvider for Ghosts {
    const BINDINGS: Bindings = Bindings {
        last: 3,
        storage: 4,
    };
    const GATHER: Gather = gather;
    const STANDALONE: Standalone = alone;
    fn shader() -> String {
        include_str!("ghosts/provider.wgsl").into()
    }
}

fn bindings(world: &World, ghosts: &Ghosts, layout: &Layout) -> Group {
    let [a, b] = ghosts.states.each_ref().map(|s| &s.runner.stream);
    world.resource::<RenderDevice>().create_bind_group(
        "Compute ghost surfaces",
        layout,
        &BindGroupEntries::sequential((
            a.live.heads.as_entire_binding(),
            a.saved.as_entire_binding(),
            b.live.heads.as_entire_binding(),
            b.saved.as_entire_binding(),
        )),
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

fn review(view: &ExtractedView) -> Review {
    review_for_size(view, EXTENT)
}

fn review_for_size(view: &ExtractedView, size: UVec2) -> Review {
    assert_eq!(view.viewport.zw(), size);
    Review::Offscreen {
        view: view.world_from_view.compute_transform(),
        projection: PerspectiveProjection {
            aspect_ratio: size.as_vec2().x / size.as_vec2().y,
            ..default()
        },
        region: URect::from_corners(UVec2::ZERO, size),
    }
}

fn connect(app: &mut App, cam: Entity) {
    let id = render_id(app, cam);
    let w = app.sub_app_mut(RenderApp).world_mut();
    let host = w.resource::<Host>();
    let device = w.resource::<RenderDevice>();
    let provider = ProviderView::new::<Ghosts>(device).unwrap();
    let key = ghost_key();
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
        State::for_model(
            host,
            key,
            review(w.get::<ExtractedView>(id).unwrap()),
            model,
            clip,
        )
    });
    let ghosts = Ghosts {
        states,
        positions: [Vec3::Z * 2., Vec3::NEG_Z * 2.],
        time: 0.,
        bounded: true,
        pending: default(),
        pair: surface_pipeline(device, ResolveShader::Mixed(&Ghosts::shader()).source()),
        mixed: default(),
    };
    w.entity_mut(id).insert((provider, ghosts));
    app.world_mut().entity_mut(cam).insert(MsaaOit::default());
}

fn ghost_key() -> Key {
    key_for_size(EXTENT)
}

fn key_for_size(size: UVec2) -> Key {
    Key {
        live: false,
        extent: size,
        audit: true,
        single: false,
        rect: UVec4::new(0, 0, size.x, size.y),
        format: wgpu::TextureFormat::Rgba16Float,
    }
}

fn record_cloud(
    host: &Host,
    view: &ExtractedView,
    state: &mut State,
    position: Vec3,
    time: f32,
    inspect: impl FnOnce(&Scene),
) -> wgpu::CommandBuffer {
    state.tier.review = review_for_size(view, state.key.extent);
    let case = &state.tier.case;
    let pose = case
        .fixture
        .sample_poses(
            &mut crate::PoseSampler::default(),
            &case.model,
            &case.clip,
            time,
        )
        .next()
        .unwrap();
    state.record_with_scene(
        &host.pipes,
        Mat4::from_translation(position),
        &pose,
        inspect,
    )
}

// Ambiguous projections use the full viewport. Include the Standard
// contour radius before building either the union or individual spans.
fn padded_bounds(scene: &Scene) -> URect {
    let mut rect = paged::request(scene, 0).pixels;
    let shell = UVec2::splat(4);
    rect.min = rect.min.saturating_sub(shell);
    rect.max = (rect.max + shell).min(scene.views[0].camera.size);
    rect
}

fn record(
    host: Res<Host>,
    profile: Option<Res<bevy_msaa_oit::experimental::CpuProfile>>,
    mut views: Query<(&ExtractedView, &mut Ghosts, &mut ProviderView)>,
) {
    for (view, mut pair, mut provider) in &mut views {
        let mut bounds: Option<URect> = None;
        let bounded = pair.bounded;
        let positions = pair.positions;
        let time = pair.time;
        let buffers = std::array::from_fn(|index| {
            let state = &mut pair.states[index];
            record_cloud(
                host.as_ref(),
                view,
                state,
                positions[index],
                time,
                |scene| {
                    if bounded {
                        let start = profile.as_ref().map(|_| std::time::Instant::now());
                        let rect = padded_bounds(scene);
                        bounds = Some(bounds.map_or(rect, |other| other.union(rect)));
                        if let (Some(cpu), Some(start)) = (&profile, start) {
                            cpu.record("cpu_project_cloud", start);
                        }
                    }
                },
            )
        });
        provider.set_bounds(bounds);
        assert!(pair.pending.get_mut().unwrap().replace(buffers).is_none());
    }
}

// Run after opaque depth is available, before Plan 37 consumes the pages.
// Bevy orders these command buffers with the view's other render work.
fn dispatch(
    view: ViewQuery<(&Ghosts, &ViewDepthStencilTexture)>,
    host: Res<Host>,
    mut ctx: RenderContext,
) {
    let (pair, depth) = view.into_inner();
    let buffers = pair.pending.lock().unwrap().take().unwrap();
    for (state, cmd) in pair.states.iter().zip(buffers) {
        state
            .surface
            .snapshot_scene(&host.pipes.renderer.gpu, &mut ctx, depth);
        ctx.add_command_buffer(cmd);
    }
}

fn setup(app: &mut App) {
    app.add_plugins(MsaaOitPlugin);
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
    connect(app, id);
    id
}

fn ghost_camera(app: &mut App) -> Entity {
    camera_at_size(app, EXTENT)
}

fn camera_at_size(app: &mut App, size: UVec2) -> Entity {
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
