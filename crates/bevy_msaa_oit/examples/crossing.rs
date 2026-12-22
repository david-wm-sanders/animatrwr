//! Windowless mesh-only verification. Run with `cargo run --release -p bevy_msaa_oit --example crossing`.
//! Three cameras share the meshes with 4× OIT, ordinary sorting and Bevy's single-sample OIT.
use bevy::{
    app::PluginsState,
    camera::{Hdr, RenderTarget, ScalingMode},
    core_pipeline::{
        oit::OrderIndependentTransparencySettings,
        tonemapping::{DebandDither, Tonemapping},
    },
    prelude::*,
    render::{
        RenderPlugin,
        render_resource::{Face, TextureFormat},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
};
use bevy_msaa_oit::{MsaaOit, MsaaOitDiagnostics, MsaaOitError, MsaaOitParticipant, MsaaOitPlugin};
use gpu_benchmark::supervision;
use std::io;

#[path = "crossing/backing.rs"]
mod backing;

const SIZE: u32 = 128;
const RED: Color = Color::linear_rgba(1., 0., 0., 0.5);
const BLUE: Color = Color::linear_rgba(0., 0., 1., 0.5);

fn setup() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::diagnostic::DiagnosticsPlugin,
        bevy::input::InputPlugin,
        WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        },
        AssetPlugin::default(),
        RenderPlugin {
            synchronous_pipeline_compilation: true,
            ..default()
        },
        ImagePlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::camera::CameraPlugin,
        bevy::light::LightPlugin,
        bevy::core_pipeline::CorePipelinePlugin,
        bevy::pbr::PbrPlugin::default(),
        bevy::gizmos::GizmoPlugin,
        MsaaOitPlugin,
    ));
    if std::env::var("RWR_GPU_QUEUE_DEPTH").as_deref() == Ok("2") {
        assert!(supervision::install_if_supervised(&mut app));
    } else {
        gpu_benchmark::install(&mut app, false);
    }
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app
}

fn camera(world: &mut World, oit: bool) -> Entity {
    let image = world
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            SIZE,
            SIZE,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let mut entity = world.spawn((
        Camera3d::default(),
        Hdr,
        Msaa::Sample4,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 4.,
            },
            ..OrthographicProjection::default_3d()
        }),
        RenderTarget::Image(image.into()),
        Transform::from_xyz(0., 0., 5.),
        Tonemapping::None,
        DebandDither::Disabled,
    ));
    if oit {
        entity.insert(MsaaOit::default());
    }
    entity.id()
}

fn pane(world: &mut World, colour: Color, angle: f32, opaque: bool) -> Entity {
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(if opaque { 0.45 } else { 3. }, 2.5));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: colour,
            unlit: true,
            cull_mode: None,
            alpha_mode: if opaque {
                AlphaMode::Opaque
            } else {
                AlphaMode::Blend
            },
            ..default()
        });
    let mut entity = world.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_rotation(Quat::from_rotation_y(angle)),
    ));
    if !opaque {
        entity.insert(MsaaOitParticipant);
    }
    entity.id()
}

#[derive(Resource)]
struct Pixels(Vec<u8>);
impl Pixels {
    fn check(&self, x: usize, expected: [u8; 4]) {
        let offset = (64 * SIZE as usize + x) * 4;
        let pixel = &self.0[offset..offset + 4];
        assert!(
            pixel.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 2),
            "x={x} got {pixel:?}, expected {expected:?}"
        );
    }
    fn crossing(&self) {
        self.check(4, [0; 4]);
        self.check(42, [188, 0, 137, 191]);
        self.check(86, [137, 0, 188, 191]);
    }
}

fn shot(app: &mut App, camera: Entity) -> io::Result<Pixels> {
    for _ in 0..3 {
        app.update();
    }
    request_shot(app, camera)?;
    receive_shot(app)
}

fn request_shot(app: &mut App, camera: Entity) -> io::Result<()> {
    let image = app
        .world()
        .get::<RenderTarget>(camera)
        .and_then(RenderTarget::as_image)
        .ok_or_else(|| io::Error::other("missing target"))?
        .clone();
    app.world_mut().spawn(Screenshot::image(image)).observe(
        |event: On<ScreenshotCaptured>, mut commands: Commands| {
            if let Some(data) = &event.image.data {
                commands.insert_resource(Pixels(data.clone()));
            }
        },
    );
    Ok(())
}

fn receive_shot(app: &mut App) -> io::Result<Pixels> {
    for _ in 0..100 {
        app.update();
        if let Some(pixels) = app.world_mut().remove_resource::<Pixels>() {
            return Ok(pixels);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Err(io::Error::other("screenshot timed out"))
}

fn status(app: &App, camera: Entity) -> Option<Result<(), MsaaOitError>> {
    app.world()
        .resource::<MsaaOitDiagnostics>()
        .rendered(camera)
}

// Stable entity order resolves exact ties even if atomics arrive in another order.
// The tenth layer exercises the constant-space fallback with a non-uniform stack.
fn stack(app: &mut App, oit: Entity, control: Entity, red: Entity, blue: Entity) -> io::Result<()> {
    for id in [red, blue] {
        app.world_mut().entity_mut(id).insert(Transform::IDENTITY);
    }
    let expected = if red < blue {
        [137, 0, 188, 191]
    } else {
        [188, 0, 137, 191]
    };
    shot(app, oit)?.check(42, expected);

    // An unsupported participant must leave the whole view on Bevy's
    // ordinary path. The control camera still sees the same scene.
    let unsupported = pane(app.world_mut(), RED, 0., true);
    app.world_mut()
        .entity_mut(unsupported)
        .insert(MsaaOitParticipant);
    let fallback = shot(app, oit)?;
    assert_eq!(
        status(app, oit),
        Some(Err(MsaaOitError::UnsupportedMesh(unsupported)))
    );
    assert!(fallback.0 == shot(app, control)?.0);
    app.world_mut().despawn(unsupported);

    for i in 0_u16..8 {
        let id = pane(
            app.world_mut(),
            Color::linear_rgba(0., 1., 0., 0.25),
            0.,
            false,
        );
        app.world_mut()
            .entity_mut(id)
            .insert(Transform::from_xyz(0., 0., 0.1 * f32::from(i + 1)));
        if i == 5 {
            // Six green panes over the tie fill all eight local sort keys.
            shot(app, oit)?.check(
                42,
                if red < blue {
                    [60, 234, 84, 244]
                } else {
                    [84, 234, 60, 244]
                },
            );
        }
    }
    // Eight green layers leave 0.75^8 of the two tied panes underneath.
    let deep = shot(app, oit)?;
    deep.check(
        42,
        if red < blue {
            [44, 243, 63, 249]
        } else {
            [63, 243, 44, 249]
        },
    );
    assert_eq!(status(app, oit), Some(Ok(())));
    Ok(())
}

// Supervised depth-two correctness trial. Copy the first frame before
// submitting a different pane position to the same output, then drain both.
// Reversing direction checks stale pixels on both sides of the image.
fn overlap(app: &mut App) -> io::Result<()> {
    use bevy::render::RenderApp;
    use bevy_msaa_oit::experimental::retained_outputs;
    use supervision::{Phase, QueueWindow};

    let cam = camera(app.world_mut(), true);
    let red = pane(app.world_mut(), RED, 0., false);
    for _ in 0..40 {
        app.update();
    }
    let output = |app: &App| {
        let mut buffers = retained_outputs(app.sub_app(RenderApp).world());
        let id = buffers.next().map(|(_, id)| id);
        assert!(id.is_some() && buffers.next().is_none());
        id
    };
    let first = output(app);
    app.insert_resource(Phase::Measuring);
    app.update();
    for x in [-1., 1.] {
        app.world_mut()
            .entity_mut(red)
            .insert(Transform::from_xyz(x, 0., 0.));
        request_shot(app, cam)?;
        app.world_mut().resource_mut::<QueueWindow>().allow_overlap = true;
        app.update();
        assert_eq!(output(app), first);
        app.world_mut()
            .entity_mut(red)
            .insert(Transform::from_xyz(-x, 0., 0.));
        app.world_mut().resource_mut::<QueueWindow>().allow_overlap = false;
        app.update();
        assert_eq!(output(app), first);
        let (left, right) = if x < 0. { (32, 96) } else { (96, 32) };
        let earlier = receive_shot(app)?;
        earlier.check(left, [188, 0, 0, 128]);
        earlier.check(right, [0; 4]);
        let later = shot(app, cam)?;
        later.check(left, [0; 4]);
        later.check(right, [188, 0, 0, 128]);
        assert_eq!(status(app, cam), Some(Ok(())));
    }
    app.insert_resource(Phase::Finished);
    app.update();
    assert_eq!(output(app), first);
    Ok(())
}

fn main() -> io::Result<()> {
    let mut app = setup();
    if app.world().contains_resource::<supervision::QueueWindow>() {
        return overlap(&mut app);
    }
    supervision::admit(&mut app, "three 128x128 HDR cameras")?;
    let oit = camera(app.world_mut(), true);
    let control = camera(app.world_mut(), false);
    // Bevy's own OIT has a separate sample count and owns only this camera.
    let native = camera(app.world_mut(), false);
    app.world_mut()
        .entity_mut(native)
        .insert((Msaa::Off, OrderIndependentTransparencySettings::default()));
    let red = pane(app.world_mut(), RED, 0.45, false);
    let blue = pane(app.world_mut(), BLUE, -0.45, false);
    let wall = pane(app.world_mut(), Color::linear_rgb(0., 1., 0.), 0., true);
    app.world_mut()
        .entity_mut(wall)
        .insert(Transform::from_xyz(0., 0., 1.));
    for _ in 0..40 {
        app.update();
    }
    let initial = shot(&mut app, oit)?;
    assert_eq!(status(&app, oit), Some(Ok(())));
    initial.crossing();
    initial.check(64, [0, 255, 0, 255]);
    let independent = shot(&mut app, native)?;
    independent.crossing();
    independent.check(64, [0, 255, 0, 255]);
    assert_eq!(status(&app, native), None);
    let normal = shot(&mut app, control)?;
    assert_eq!(status(&app, control), None);
    assert_ne!(initial.0, normal.0);

    backing::verify(&mut app, oit, control)?;
    assert_eq!(shot(&mut app, oit)?.0, initial.0);
    assert_eq!(shot(&mut app, control)?.0, normal.0);

    // No mesh change. Disabling OIT must restore the retained phase items.
    app.world_mut().entity_mut(oit).remove::<MsaaOit>();
    assert_eq!(shot(&mut app, oit)?.0, normal.0);
    assert_eq!(shot(&mut app, native)?.0, independent.0);
    app.world_mut().despawn(native);
    app.world_mut().entity_mut(oit).insert(MsaaOit::default());
    assert_eq!(shot(&mut app, oit)?.0, initial.0);
    app.world_mut()
        .entity_mut(oit)
        .insert(Transform::from_xyz(0., 0., -5.).looking_at(Vec3::ZERO, Vec3::Y));
    let back = shot(&mut app, oit)?;
    back.crossing();
    back.check(60, [188, 137, 137, 255]);
    let material = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(red)
        .ok_or_else(|| io::Error::other("missing red pane"))?
        .0
        .clone();
    app.world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .get_mut(&material)
        .ok_or_else(|| io::Error::other("missing red material"))?
        .cull_mode = Some(Face::Back);
    shot(&mut app, oit)?.check(42, [0, 0, 188, 128]);

    for id in [red, blue, wall] {
        app.world_mut().despawn(id);
    }
    app.world_mut()
        .entity_mut(oit)
        .insert(Transform::from_xyz(0., 0., 5.));
    let blue = pane(app.world_mut(), BLUE, -0.45, false);
    let red = pane(app.world_mut(), RED, 0.45, false);
    shot(&mut app, oit)?.crossing();
    app.world_mut().entity_mut(oit).insert(MsaaOit {
        fragment_pool_bytes: MsaaOit::MIN_FRAGMENT_POOL_BYTES,
    });
    let rejected = shot(&mut app, oit)?;
    assert_eq!(status(&app, oit), Some(Err(MsaaOitError::Overflow)));
    assert!(rejected.0.iter().all(|&v| v == 0));
    app.world_mut().entity_mut(oit).insert(MsaaOit {
        fragment_pool_bytes: 512 * 1024,
    });
    shot(&mut app, oit)?.crossing();
    assert_eq!(status(&app, oit), Some(Ok(())));
    stack(&mut app, oit, control, red, blue)?;
    // Measure resource boundaries only after all scene mutations and captures.
    if std::env::var_os("RWR_GPU_GUARD").is_some() {
        supervision::admit_timing(&mut app, "ten layers")?;
        app.update();
        supervision::boundary(&mut app, "before")?;
        app.update();
        supervision::boundary(&mut app, "after")?;
        assert_eq!(status(&app, oit), Some(Ok(())));
    }
    eprintln!(
        "Verified crossing panes, reverse view, culling, opaque depth, ordinary and native OIT cameras, shared backing pipeline, opt-out, overflow, recovery, ties and ten layers"
    );
    Ok(())
}
