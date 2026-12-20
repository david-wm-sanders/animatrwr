//! A single-view Core3d experiment. Route Bevy's actual opaque draw list
//! once, either into the camera or into sampleable 4x scene colour.
//! No skybox, alpha-mask, viewport override or transmission in this fixture.
use super::super::super::compute::{explicit_pipeline, resolved_srgba};
use super::*;
use bevy::{
    core_pipeline::core_3d::{Opaque3d, main_opaque_pass_3d, main_transparent_pass_3d},
    ecs::schedule::ScheduleCleanupPolicy,
    pbr::main_transmissive_pass_3d,
    render::{
        render_phase::ViewBinnedRenderPhases,
        renderer::{RenderQueue, ViewQuery},
        view::ViewTarget,
    },
};

#[derive(Resource)]
struct SceneColour {
    explicit: bool,
    background: TextureView,
    pipeline: RenderPipeline,
    group: BindGroup,
}

impl SceneColour {
    fn new(world: &World, fixed: &Fixed) -> Self {
        let device = world.resource::<RenderDevice>();
        let id = world.resource::<Route>().view;
        let target = world.get::<ViewTarget>(id).unwrap();
        let msaa = target.sampled_main_texture().unwrap();
        assert_eq!(msaa.sample_count(), 4);
        assert!(matches!(
            msaa.format(),
            TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba16Float
        ));
        let background = device
            .create_texture(&TextureDescriptor {
                label: Some("read-only opaque scene after raster"),
                size: msaa.size(),
                mip_level_count: 1,
                sample_count: 4,
                dimension: TextureDimension::D2,
                format: msaa.format(),
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&default());
        let pipeline = explicit_pipeline(device, msaa.format());
        let group = device.create_bind_group(
            "scene overlay and camera samples",
            &pipeline.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                fixed.compositor.trial.output.as_entire_binding(),
                &background,
            )),
        );
        Self {
            explicit: true,
            background,
            pipeline,
            group,
        }
    }

    fn write_back(&self, ctx: &mut RenderContext, target: &ViewTarget) {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("linear scene composite"),
            color_attachments: &[Some(target.get_color_attachment())],
            ..default()
        });
        pass.set_render_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..4);
    }
}

fn camera_pass(
    world: &World,
    view: ViewQuery<(&ExtractedView, &ViewTarget, &ViewDepthStencilTexture)>,
    mut ctx: RenderContext,
) {
    let id = view.entity();
    assert_eq!(id, world.resource::<Route>().view);
    let (extracted, target, depth) = view.into_inner();
    let mode = world.resource::<SceneColour>();
    let fixed = world.resource::<Fixed>();
    let phases = world.resource::<ViewBinnedRenderPhases<Opaque3d>>();
    let phase = phases.get(&extracted.retained_view_entity).unwrap();
    assert!(!phase.is_empty());
    let recorder = ctx.diagnostic_recorder();
    let diag = recorder.as_deref();
    let span = diag.time_span(ctx.command_encoder(), "scene_opaque");
    {
        // Native uses the stock camera resolve. Explicit leaves all samples
        // intact until the final draw and has no need for an interim resolve.
        let color = if mode.explicit {
            RenderPassColorAttachment {
                view: &mode.background,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(LinearRgba::GREEN.into()),
                    store: StoreOp::Store,
                },
            }
        } else {
            target.get_color_attachment()
        };
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("camera opaque scene"),
            color_attachments: &[Some(color)],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        phase.render(&mut pass, world, id).unwrap();
    }
    span.end(ctx.command_encoder());
    compose_layers(world, &mut ctx, fixed);
    let span = diag.time_span(ctx.command_encoder(), "scene_blend");
    if mode.explicit {
        mode.write_back(&mut ctx, target);
    } else {
        fixed
            .compositor
            .trial
            .blend(world, id, ctx.command_encoder());
    }
    span.end(ctx.command_encoder());
}

pub(super) fn panel(app: &mut App, color: Color, z: f32, x: f32, width: f32, angle: f32) {
    let world = app.world_mut();
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(width, 60.));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: color,
            unlit: true,
            alpha_mode: if color.alpha() < 1. {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        });
    world.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_xyz(x, 1., z).with_rotation(Quat::from_rotation_z(angle)),
    ));
}

fn walls(app: &mut App) {
    // Full blue backdrop, green through the model, yellow in front.
    panel(app, Color::linear_rgb(0., 0., 1.), -5., 0., 60., 0.);
    panel(app, Color::linear_rgb(0., 1., 0.), 0., -1., 2., 0.24);
    panel(app, Color::linear_rgb(1., 1., 0.), 5., 1., 1.4, -0.32);
}

fn fixture(size: UVec2, profile: bool, hdr: bool) -> (App, Entity) {
    let mut app = setup(Path::Trial, profile);
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    if hdr {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    let image = target(&mut app, size.x, size.y);
    app.world_mut().entity_mut(camera).insert(image);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let mut model = crate::plugin_tests::arm();
    for p in &mut model.points {
        p.color = LinearRgba::RED;
    }
    let model = app.world_mut().resource_mut::<Assets<_>>().add(model);
    owners::spawn(&mut app, model, clips, "swing", 0.);
    walls(&mut app);
    ready(&mut app, Path::Trial, camera, 1);
    let limit = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .limits()
        .max_storage_buffer_binding_size;
    let bytes = u64::from(size.x) * u64::from(size.y) * 4 * size_of::<Lane>() as u64;
    assert!(
        bytes <= limit,
        "D.6 overlay needs {bytes} bytes, limit {limit}"
    );
    let mut fixed = Fixed::new(&app, true);
    fixed.fades.fill(SurfaceFade::Uniform(0.5));
    let render = app.sub_app_mut(RenderApp);
    let colour = SceneColour::new(render.world(), &fixed);
    render.insert_resource(fixed).insert_resource(colour);
    // Only this headless app replaces systems. The rest of the main pass,
    // in particular Bevy's transparent phase, keeps its usual attachments.
    let policy = ScheduleCleanupPolicy::RemoveSystemsOnly;
    assert_eq!(
        render
            .remove_systems_in_set(Core3d, main_opaque_pass_3d, policy)
            .unwrap(),
        1
    );
    assert_eq!(
        render
            .remove_systems_in_set(Core3d, record, policy)
            .unwrap(),
        1
    );
    render.add_systems(
        Core3d,
        camera_pass
            .in_set(Core3dSystems::MainPass)
            .before(main_transmissive_pass_3d)
            .before(main_transparent_pass_3d),
    );
    let info = render.world().resource::<RenderAdapterInfo>();
    eprintln!("camera colour {} {:?} {size:?}", info.name, info.backend);
    for _ in 0..16 {
        app.update();
    }
    (app, camera)
}

fn set_mode(app: &mut App, explicit: bool) {
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<SceneColour>()
        .explicit = explicit;
}

// Colour copies bracket the real transparent pass. Keep them out of timing.
const IMAGE: u64 = SIZE as u64 * SIZE as u64 * 4;
#[derive(Resource)]
struct Capture(Buffer);

fn copy_image(encoder: &mut CommandEncoder, target: &ViewTarget, buffer: &Buffer, offset: u64) {
    let image = target.main_texture();
    encoder.copy_texture_to_buffer(
        image.as_image_copy(),
        TexelCopyBufferInfo {
            buffer,
            layout: TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(
                    SIZE * if image.format() == TextureFormat::Rgba16Float {
                        8
                    } else {
                        4
                    },
                ),
                rows_per_image: None,
            },
        },
        image.size(),
    );
}

fn before_transparency(
    view: ViewQuery<&ViewTarget>,
    capture: Res<Capture>,
    mut ctx: RenderContext,
) {
    copy_image(ctx.command_encoder(), view.into_inner(), &capture.0, 0);
}

fn observe(app: &mut App, stock: bool) {
    let render = app.sub_app_mut(RenderApp);
    let staging = render
        .world()
        .resource::<RenderDevice>()
        .create_buffer(&BufferDescriptor {
            label: None,
            size: IMAGE * (4 + size_of::<Lane>() as u64),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    render.insert_resource(Capture(staging));
    let copy = before_transparency
        .in_set(Core3dSystems::MainPass)
        .before(main_transparent_pass_3d);
    if stock {
        render.add_systems(Core3d, copy.after(main_opaque_pass_3d));
    } else {
        render.add_systems(Core3d, copy.after(camera_pass));
    }
}

fn inspect(app: &App, camera: Entity, glass: bool) -> [usize; 2] {
    let world = app.sub_app(RenderApp).world();
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    let target = world.get::<ViewTarget>(view).unwrap();
    let depth = world
        .get::<ViewDepthStencilTexture>(view)
        .unwrap()
        .texture()
        .create_view(&default());
    let device = world.resource::<RenderDevice>();
    let staging = &world.resource::<Capture>().0;
    let mut encoder = device.create_command_encoder(&default());
    let bytes = match target.main_texture_format() {
        TextureFormat::Rgba16Float => IMAGE * 2,
        TextureFormat::Rgba8UnormSrgb => IMAGE,
        other => panic!("unexpected scene format {other:?}"),
    };
    copy_image(&mut encoder, target, staging, bytes);
    let fixed = world.get_resource::<Fixed>();
    let dummy;
    let atlas = if let Some(f) = fixed {
        let output = &f.compositor.trial.output;
        encoder.copy_buffer_to_buffer(output, 0, staging, bytes * 2, output.size());
        &f.scratch.atlas
    } else {
        // Depth readback shares the ownership helper. No voxel draws here.
        dummy = Attachments::new(device, target.main_texture().size());
        &dummy
    };
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let samples = crate::render::surface::tests::readback::with_depth(world, atlas, &depth);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device.poll(PollType::wait_indefinitely()).unwrap();
    let data = staging.slice(..).get_mapped_range().unwrap();
    let (images, overlay) = data.split_at(2 * usize::try_from(bytes).unwrap());
    let overlays = fixed.map(|_| {
        bytemuck::cast_slice::<u8, [Lane; 4]>(
            &overlay[..usize::try_from(IMAGE).unwrap() * size_of::<Lane>()],
        )
    });
    let images = resolved_srgba(images, target.main_texture_format());
    let errors = verify(&samples, &images, overlays, glass);
    drop(images);
    drop(data);
    staging.unmap();
    errors
}

fn verify(
    samples: &[[crate::render::surface::tests::readback::Sample; 4]],
    images: &[u8],
    overlays: Option<&[[Lane; 4]]>,
    glass: bool,
) -> [usize; 2] {
    let mut counts = [0; 3];
    let mut mixed = 0;
    let mut hits = 0;
    let mut errors = [0; 2];
    for (i, pixel) in samples.iter().enumerate() {
        let mut rgb = [Vec3::ZERO; 2];
        let mut covered = false;
        for (lane, sample) in pixel.iter().enumerate() {
            let z = sample.depth;
            let (index, wall) = if (z - 0.1 / 17.).abs() < 1e-7 {
                (0, Vec3::Z)
            } else if (z - 0.1 / 12.).abs() < 1e-7 {
                (1, Vec3::Y)
            } else {
                assert!((z - 0.1 / 7.).abs() < 1e-7, "depth {z}");
                (2, Vec3::new(1., 1., 0.))
            };
            counts[index] += 1;
            let overlay = overlays.map_or(Vec4::ZERO, |o| Vec4::from_array(o[i][lane].overlay));
            covered |= overlay.w > 0.;
            let mut color = overlay.truncate() + (1. - overlay.w) * wall;
            rgb[0] += color * 0.25;
            if glass && index != 2 {
                color = 0.5 * (Vec3::X + color);
            }
            rgb[1] += color * 0.25;
        }
        hits += usize::from(covered);
        mixed += usize::from(
            covered
                && pixel
                    .iter()
                    .any(|s| s.depth.to_bits() != pixel[0].depth.to_bits()),
        );

        for (pass, color) in rgb.into_iter().enumerate() {
            let expected =
                Srgba::from(LinearRgba::new(color.x, color.y, color.z, 1.)).to_u8_array();
            let offset = pass * usize::try_from(IMAGE).unwrap() + i * 4;
            let got = &images[offset..offset + 4];
            if got.iter().zip(expected).any(|(a, b)| a.abs_diff(b) > 2) {
                if errors[pass] == 0 {
                    eprintln!("pass {pass} pixel {i}: {got:?} expected {expected:?}");
                }
                errors[pass] += 1;
            }
        }
    }
    assert!(counts.into_iter().all(|n| n > 0));
    if overlays.is_some() {
        assert!(mixed > 0 && hits > 0);
    }
    errors
}

fn add_glass(app: &mut App) {
    panel(app, Color::linear_rgba(1., 0., 0., 0.5), 3., 0., 60., 0.);
    for _ in 0..30 {
        app.update();
    }
}

#[test]
#[ignore = "requires High and 4x MSAA"]
fn sampleable_camera_colour() {
    camera_scene(false);
}

#[test]
#[ignore = "requires High and floating-point 4x MSAA"]
fn sampleable_float_camera_colour() {
    camera_scene(true);
}

fn camera_scene(hdr: bool) {
    let (mut app, camera) = fixture(UVec2::splat(SIZE), false, hdr);
    observe(&mut app, false);
    let mut failures = [[[0; 2]; 2]; 2];
    for glass in [false, true] {
        if glass {
            add_glass(&mut app);
        }
        for explicit in [true, false, false, true].into_iter().cycle().take(16) {
            set_mode(&mut app, explicit);
            app.update();
            let errors = inspect(&app, camera, glass);
            for (n, count) in failures[usize::from(glass)][usize::from(explicit)]
                .iter_mut()
                .zip(errors)
            {
                *n += usize::from(count != 0);
            }
        }
    }
    eprintln!("failed frames [plain, glass][native, explicit][before, after]: {failures:?}");
    assert_eq!(failures, [[[0; 2]; 2]; 2]);
}

#[test]
#[ignore = "requires 4x MSAA"]
fn stock_camera_colour() {
    stock_scene(false);
}

#[test]
#[ignore = "requires 4x MSAA"]
fn float_camera_colour() {
    stock_scene(true);
}

fn stock_scene(hdr: bool) {
    let mut app = crate::render::surface::tests::headless();
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    if hdr {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    walls(&mut app);
    observe(&mut app, true);
    add_glass(&mut app);
    let mut failed = [0; 2];
    for _ in 0..16 {
        app.update();
        let errors = inspect(&app, camera, true);
        for (n, count) in failed.iter_mut().zip(errors) {
            *n += usize::from(count != 0);
        }
    }
    eprintln!("stock failed frames [before, after]: {failed:?}");
    assert_eq!(failed, [0; 2]);
}

// An offscreen loop lacks presentation backpressure. Measure one complete
// frame at a time, including the wait in the reported host interval.
pub(super) fn complete_frame(app: &mut App) {
    app.update();
    app.sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .poll(PollType::wait_indefinitely())
        .unwrap();
}

// Separate release processes for host intervals and GPU timestamps. Both
// modes retain the same allocations and render the same static geometry.
#[test]
#[ignore = "requires a release build and an idle GPU"]
fn surface_cost_camera_colour() {
    let profile = std::env::var_os("RWR_SURFACE_GPU").is_some();
    let size = match std::env::var("RWR_CAMERA_HEIGHT").as_deref() {
        Ok("720") => UVec2::new(1280, 720),
        Ok("1080") => UVec2::new(1920, 1080),
        Err(_) => UVec2::splat(512),
        _ => panic!("use 720 or 1080"),
    };
    let (mut app, _) = fixture(size, profile, std::env::var_os("RWR_CAMERA_HDR").is_some());
    let paths = ["scene_opaque", "scene_blend"].map(str::to_owned);
    for (round, explicit) in [false, true, true, false, true, false, false, true]
        .into_iter()
        .enumerate()
    {
        set_mode(&mut app, explicit);
        for _ in 0..60 {
            complete_frame(&mut app);
        }
        let label = format!("{}x{},{round},{explicit}", size.x, size.y);
        if profile {
            gpu_spans(&mut app, &label, &paths, complete_frame);
        } else {
            let mut times = Vec::with_capacity(SAMPLES);
            for _ in 0..SAMPLES {
                let now = Instant::now();
                complete_frame(&mut app);
                times.push(now.elapsed().as_secs_f64() * 1000.);
            }
            report("wall", &label, &mut times);
            if let Some(report) = app
                .sub_app(RenderApp)
                .world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .generate_allocator_report()
            {
                eprintln!("allocated,{label},{}", report.total_allocated_bytes);
            }
        }
    }
}
