//! Headless 320 x 256 RGBA8 reference. Run with --features static-cloud.
//! Arguments: reference|low|medium|high|ultra, torus|solid|probes, body|outline|glow, output.rgba.
use bevy::{
    app::PluginsState,
    camera::{Hdr, RenderTarget, primitives::Aabb},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        renderer::RenderDevice,
        storage::ShaderBuffer,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
};
use bevy_voxel_anim::{
    SkinnedUniforms, VoxelAnimPlugin, VoxelRasterBudget, VoxelRasterCamera, VoxelRenderStatus,
    VoxelSelectionGlow, VoxelSkinningWork,
    static_cloud::{Geometry, PositionColour, StaticCloudPlugin},
};
use std::{
    f32::consts::{FRAC_PI_2, TAU},
    time::{Duration, Instant},
};

fn point(p: Vec3, rgb: [u8; 3]) -> PositionColour {
    PositionColour {
        position: p.to_array(),
        colour: u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 255]),
    }
}

// Both angles wrap. Keep the hue continuous around the ring and vary
// brightness smoothly around the tube, including its outer silhouette.
fn gradient(a: f32, b: f32) -> [u8; 3] {
    let hue = a - TAU / 12.;
    let brightness = 0.8 + 0.2 * b.cos();
    let channel = |phase: f32| brightness * (0.5 + 0.48 * phase.cos());
    let [r, g, b, _] = LinearRgba::new(
        channel(hue),
        channel(hue + TAU / 3.),
        channel(hue - TAU / 3.),
        1.,
    )
    .to_u8_array();
    [r, g, b]
}

fn torus(colour: fn(f32, f32) -> [u8; 3]) -> Vec<PositionColour> {
    let mut points = Vec::new();
    for i in 0..112_u16 {
        let a = TAU * f32::from(i) / 112.;
        for j in 0..32_u16 {
            let b = TAU * f32::from(j) / 32.;
            let r = 4.3 + 1.4 * b.cos();
            let p = Quat::from_rotation_x(0.72)
                * Vec3::new(r * a.cos(), r * a.sin(), 1.4 * b.sin())
                - Vec3::Z * 2.;
            points.push(point(p, colour(a, b)));
        }
    }
    points
}

// Camera at z=8, vertical FOV 90 degrees. At z=0 one world unit covers 16 pixels.
fn probes() -> Vec<PositionColour> {
    vec![
        point(Vec3::new(-10.125, 0.25, 0.), [255, 0, 0]),
        point(Vec3::new(10.125, -0.25, 0.), [0, 255, 0]),
        point(Vec3::new(-1.25, 1.5, 0.), [0, 0, 255]),
        point(Vec3::new(0.0, 0.0, 1.), [255, 255, 0]),
        point(Vec3::ZERO, [255, 0, 0]),
        point(Vec3::new(2.25, 0.25, 0.), [255, 0, 255]),
    ]
}

fn mesh(world: &mut World, data: Mesh) -> Entity {
    let handle = world.resource_mut::<Assets<Mesh>>().add(data);
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            unlit: true,
            ..default()
        });
    world.spawn((Mesh3d(handle), MeshMaterial3d(material))).id()
}

// Independent Low reference for this fixed, axis-aligned camera. Hardware
// triangles perform clipping, sample coverage, depth testing and colour writes.
fn quads(points: &[PositionColour], width: f32, outline: bool) -> Mesh {
    let mut positions = Vec::new();
    let mut colours = Vec::new();
    let mut indices = Vec::new();
    for p in points {
        let offset = u32::try_from(positions.len()).unwrap_or_default();
        let centre = Vec3::from(p.position);
        let rgb = p.colour.to_le_bytes().map(|v| f32::from(v) / 255.);
        for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let corner = centre + Vec3::new(x, y, 0.) * width * 0.5;
            let vertex = if outline {
                corner
                    + (corner - Vec3::Z * 8.)
                        * (SkinnedUniforms::default().outline_depth_offset / (8. - centre.z))
            } else {
                corner
            };
            positions.push(vertex.to_array());
            colours.push(if outline { [0., 0., 0., 1.] } else { rgb });
        }
        indices.extend([0, 1, 2, 2, 1, 3].map(|v| v + offset));
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; colours.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(Indices::U32(indices))
}

#[derive(Resource)]
struct Pixels(Vec<u8>);

fn receive(event: On<ScreenshotCaptured>, mut commands: Commands) {
    if let Some(data) = &event.image.data {
        commands.insert_resource(Pixels(data.clone()));
    }
}

fn setup(
    app: &mut App,
    route: &str,
    shape: &str,
    style: &str,
) -> Result<(Entity, Entity, Handle<Image>), Box<dyn std::error::Error>> {
    let world = app.world_mut();
    let image = world
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            320,
            256,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let mut camera = Camera3d::default();
    camera.depth_texture_usages =
        (TextureUsages::from(camera.depth_texture_usages) | TextureUsages::TEXTURE_BINDING).into();
    let mut view = world.spawn((
        camera,
        RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection {
            fov: FRAC_PI_2,
            ..default()
        }),
        Transform::from_xyz(0., 0., 8.),
        Hdr,
        Msaa::Sample4,
        Tonemapping::None,
        DebandDither::Disabled,
    ));
    if route == "ultra" {
        view.insert(VoxelRasterCamera);
    } else if route == "high" {
        view.insert(bevy_voxel_anim::VoxelStandardCamera);
    }
    let camera = view.id();
    let (points, width) = match shape {
        "probes" => (probes(), 1.),
        "torus" => (torus(gradient), 0.375),
        "solid" => (torus(|_, _| [72, 0, 175]), 0.375),
        _ => return Err("unsupported shape".into()),
    };
    let root = world
        .spawn((Transform::IDENTITY, Visibility::default()))
        .id();
    if route == "reference" {
        let body = mesh(world, quads(&points, width, false));
        world.entity_mut(body).insert(ChildOf(root));
        if style == "outline" {
            let ink = mesh(
                world,
                quads(
                    &points,
                    width + 2. * SkinnedUniforms::default().outline_offset,
                    true,
                ),
            );
            world.entity_mut(ink).insert(ChildOf(root));
        }
    } else {
        let device = world.resource::<RenderDevice>().clone();
        let bundle = world.resource_scope(|world, mut pool: Mut<Geometry>| {
            pool.allocate(
                &device,
                &mut world.resource_mut::<Assets<ShaderBuffer>>(),
                points.into_boxed_slice(),
            )
        })?;
        world.spawn((
            bundle,
            SkinnedUniforms {
                point_size: width,
                outline_color: if style == "body" { Vec4::ZERO } else { Vec4::W },
                ..default()
            },
            Aabb::from_min_max(Vec3::splat(-12.), Vec3::splat(12.)),
            ChildOf(root),
        ));
        if style == "glow" {
            world.entity_mut(root).insert(VoxelSelectionGlow::default());
        }
    }
    if shape == "probes" {
        // Right half of the magenta square lies behind the grey wall.
        mesh(
            world,
            quads(
                &[point(Vec3::new(2.0625, 0.1875, 2.), [64; 3])],
                0.75,
                false,
            ),
        );
    }
    Ok((camera, root, image))
}

// Both edges, the fractional blue point, the nearer yellow winner, then
// the two halves of the magenta square straddling the wall boundary.
fn check_probes(bytes: &[u8]) -> Result<(), String> {
    for (x, y, colour) in [
        (0, 124, [255, 0, 0]),
        (319, 132, [0, 255, 0]),
        (140, 104, [0, 0, 255]),
        (160, 128, [255, 255, 0]),
        (192, 124, [255, 0, 255]),
        (200, 124, [137; 3]),
    ] {
        let start = 4 * (320 * y + x);
        if bytes.get(start..start + 3) != Some(colour.as_slice()) {
            return Err(format!(
                "unexpected colour at ({x},{y}), expected {colour:?}"
            ));
        }
    }
    Ok(())
}

fn route_ready(
    route: &str,
    camera: Entity,
    status: Option<&VoxelRenderStatus>,
) -> Result<bool, String> {
    if route == "reference" {
        return Ok(true);
    }
    let Some(status) = status else {
        return Ok(false);
    };
    let Some(view) = status.view(camera) else {
        return Ok(false);
    };
    let ready = match route {
        "ultra" => status
            .raster(camera)
            .is_some_and(bevy_voxel_anim::VoxelRasterReport::matches_request),
        "high" => view.matches_request() && view.compacted == 1 && status.standard(camera),
        _ => view.matches_request(),
    };
    if ready && view.work != VoxelSkinningWork::None {
        return Err("unexpected skinning".into());
    }
    Ok(ready)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [route, shape, style, path] = args.as_slice() else {
        return Err("expected reference|low|medium|high|ultra torus|solid|probes body|outline|glow output.rgba".into());
    };
    let ultra = route == "ultra";
    if !matches!(
        route.as_str(),
        "low" | "reference" | "medium" | "high" | "ultra"
    ) || !(matches!(style.as_str(), "body" | "outline") || ultra && style == "glow")
    {
        return Err("unsupported fixture".into());
    }
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.10, 0.12, 0.16)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        }));
    if route != "reference" {
        use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences as Preferences};
        let path = match route.as_str() {
            "high" => Preferences::compacted_with_fallback(VoxelFallback::RequireRequested),
            "medium" => Preferences::new(VoxelPath::ComputeDirect, VoxelFallback::RequireRequested),
            "low" => Preferences::new(VoxelPath::VertexDirect, VoxelFallback::RequireRequested),
            _ => Preferences::default(),
        };
        app.insert_resource(path);
        app.insert_resource(VoxelRasterBudget(256 << 20))
            .add_plugins((VoxelAnimPlugin, StaticCloudPlugin));
    }
    gpu_benchmark::install(&mut app, false);
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    gpu_benchmark::supervision::admit(&mut app, "static cloud")?;
    let (camera, root, image) = setup(&mut app, route, shape, style)?;
    let start = Instant::now();
    app.update();
    let guarded = std::env::var_os("RWR_GPU_GUARD").is_some();
    if guarded {
        gpu_benchmark::supervision::admit_timing(&mut app, "static readback")?;
        gpu_benchmark::supervision::boundary(&mut app, "before")?;
    }
    let mut ready = 0;
    loop {
        app.update();
        let status = app.world().get_resource::<VoxelRenderStatus>();
        let report = status.and_then(|s| s.raster(camera));
        if start.elapsed() > Duration::from_secs(30) {
            return Err(format!(
                "timeout: {report:?} {:?}",
                status.and_then(|s| s.view(camera))
            )
            .into());
        }
        if !route_ready(route, camera, status)? {
            continue;
        }
        if app
            .sub_app(bevy::render::RenderApp)
            .world()
            .resource::<bevy::render::render_resource::PipelineCache>()
            .waiting_pipelines()
            .next()
            .is_some()
        {
            continue;
        }
        ready += 1;
        if ready == 20 {
            app.world_mut()
                .spawn(Screenshot::image(image.clone()))
                .observe(receive);
        }
        if let Some(pixels) = app.world_mut().remove_resource::<Pixels>() {
            if ultra && !bevy_voxel_anim::static_cloud::verified(&app, true) {
                return Err("unexpected resources in static projection".into());
            }
            if shape == "probes" && style == "body" {
                check_probes(&pixels.0)?;
            }
            std::fs::write(path, pixels.0)?;
            info!("route={route} shape={shape} style={style} no skinning");
            break;
        }
    }
    app.world_mut().despawn(root);
    for _ in 0..5 {
        app.update();
    }
    if ultra && !bevy_voxel_anim::static_cloud::verified(&app, false) {
        return Err("static resources survived teardown".into());
    }
    if guarded {
        gpu_benchmark::supervision::boundary(&mut app, "after")?;
    }
    Ok(())
}
