// Share the camera effect validation and exact sweep endpoints with the
// compute rasterisation pilot without enabling hardware surface rendering.
pub(crate) fn fade_parameters(fade: SurfaceFade) -> Option<Vec4> {
    let request = SurfaceRequest::new(Entity::PLACEHOLDER, fade)?;
    Some(Vec4::new(request.opacity, request.edge, request.width, 0.))
}

mod composite;
mod cost;
mod overlap;
pub(crate) use overlap::admission;
mod owners;
mod parity;
mod proximity;
mod readback;
mod recovery;
mod resolve;

use super::*;
use crate::{VoxelAnimPlugin, VoxelPath, VoxelRenderPreferences, VoxelRenderStatus};
use bevy::{
    app::PluginsState,
    camera::RenderTarget,
    render::{
        RenderApp, RenderPlugin,
        render_resource::{TextureFormatFeatureFlags, TextureId},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::{ExitCondition, WindowPlugin},
};

#[test]
fn camera_ranges_are_independent_and_require_the_fade_marker() {
    use crate::VoxelCameraFadeRange;
    use bevy::{ecs::system::RunSystemOnce, render::MainWorld};

    let mut main = MainWorld::default();
    let mut render = World::new();
    let draw = render.spawn_empty().id();
    main.spawn((
        RenderEntity::from(draw),
        BillboardDraw { point_count: 1 },
        CameraCapsule::default(),
        GlobalTransform::IDENTITY,
    ));
    let mut camera = |enabled, custom| {
        let view = render.spawn_empty().id();
        let mut entity = main.spawn((
            Camera3d::default(),
            RenderEntity::from(view),
            GlobalTransform::from_translation(Vec3::Z * 12.),
        ));
        if enabled {
            entity.insert(VoxelCameraFade);
        }
        if custom {
            entity.insert(VoxelCameraFadeRange::new(4., 20.).unwrap());
        }
        view
    };
    let default_view = camera(true, false);
    let custom_view = camera(true, true);
    let disabled = camera(false, true);
    render.init_resource::<Requests>();
    render.insert_resource(main);
    render.run_system_once(extract).unwrap();
    let requests = render.resource::<Requests>();
    assert!(requests.0[&default_view][0].hidden);
    assert_eq!(requests.0[&custom_view][0].opacity, 0.5);
    assert!(!requests.0.contains_key(&disabled));
    #[cfg(feature = "compute-rasterisation")]
    assert_eq!(
        requests.factors(custom_view).collect::<Vec<_>>(),
        [(draw, 0.5)]
    );
}

#[test]
fn sweep_uses_fixed_limits_and_rejects_invalid_parameters() {
    let request = |progress, bottom, top, width, padding| {
        SurfaceRequest::new(
            Entity::PLACEHOLDER,
            SurfaceFade::Sweep {
                progress,
                bottom,
                top,
                width,
                padding,
            },
        )
    };
    let cowboy = |p| request(p, 0., 55., 165., 6.).unwrap();
    // Leading edge travels from -6 to 226, independent of playback time.
    for (progress, edge) in [(0.25, 52.), (0.5, 110.), (0.75, 168.)] {
        assert!((cowboy(progress).edge - edge).abs() < 1e-5);
    }
    for invalid in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
        assert!(SurfaceRequest::new(Entity::PLACEHOLDER, SurfaceFade::Uniform(invalid)).is_none());
        assert!(request(invalid, 0., 55., 165., 6.).is_none());
    }
    assert!(request(0.5, 1., 1., 2., 0.).is_none());
    assert!(request(0.5, 0., 1., 0., 0.).is_none());
    assert!(request(0.5, 0., 1., 2., -1.).is_none());
    assert!(request(0.5, 0., f32::MAX, f32::MAX, 0.).is_none());
}

#[test]
fn only_full_four_sample_views_within_device_limits_fit() {
    let viewport = UVec4::new(0, 0, 512, 512);
    let size = viewport.zw();
    assert_eq!(payload_bytes(size), Some(8 * 1024 * 1024));
    assert_eq!(payload_bytes(UVec2::MAX), None);
    assert!(eligible(size, viewport, 4, 512));
    assert!(!eligible(size, viewport, 4, 511));
    assert!(!eligible(size, viewport, 4, 0));
    assert!(!eligible(UVec2::ZERO, UVec4::ZERO, 4, 512));
    assert!(!eligible(size, viewport + UVec4::X, 4, 512));
    assert!(!eligible(size, viewport - UVec4::W, 4, 512));
    for samples in [1, 2, 8] {
        assert!(!eligible(size, viewport, samples, 512));
    }
}

#[test]
fn private_formats_require_rendering_sampling_and_four_samples() {
    let mut features = TextureFormatFeatures {
        allowed_usages: USAGE,
        flags: TextureFormatFeatureFlags::MULTISAMPLE_X4,
    };
    assert!(supported(features));
    for usage in [
        TextureUsages::RENDER_ATTACHMENT,
        TextureUsages::TEXTURE_BINDING,
    ] {
        features.allowed_usages = usage;
        assert!(!supported(features));
    }
    features.allowed_usages = USAGE;
    features.flags = TextureFormatFeatureFlags::MULTISAMPLE_X2;
    assert!(!supported(features));
}

// Explicit plugins keep the test windowless and the render world accessible
// even when the workspace also enables Winit and pipelined rendering.
fn headless() -> App {
    headless_with(|_| {})
}

fn headless_with(configure: impl FnOnce(&mut App)) -> App {
    headless_path(
        VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default()),
        configure,
    )
}

fn headless_path(preferences: VoxelRenderPreferences, configure: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.insert_resource(preferences).add_plugins((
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
        // Plan 38 requests a real device without subgroup capabilities.
        // Keep the ordinary test renderer untouched for all other runs.
        if std::env::var_os("RWR_OUTLINE_PORTABLE").is_some() {
            use bevy::render::settings::WgpuSettings;
            use wgpu::Features;
            let settings = WgpuSettings {
                disabled_features: Some(
                    Features::SUBGROUP | Features::SUBGROUP_VERTEX | Features::SUBGROUP_BARRIER,
                ),
                ..default()
            };
            RenderPlugin {
                render_creation: settings.into(),
                ..default()
            }
        } else {
            RenderPlugin::default()
        },
        ImagePlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::camera::CameraPlugin,
        bevy::light::LightPlugin,
        bevy::core_pipeline::CorePipelinePlugin,
        bevy::pbr::PbrPlugin::default(),
        bevy::gizmos::GizmoPlugin,
        VoxelAnimPlugin,
    ));
    configure(&mut app);
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app
}

pub(crate) fn target(app: &mut App, width: u32, height: u32) -> RenderTarget {
    let handle = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            width,
            height,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    RenderTarget::Image(handle.into())
}

pub(crate) fn update_until(app: &mut App, ready: impl Fn(&App) -> bool) {
    for _ in 0..300 {
        app.update();
        if ready(app) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("Headless surface fixture timed out");
}

#[derive(Resource)]
struct Pixels(Vec<u8>);

fn capture(app: &mut App, camera: Entity) -> Vec<u8> {
    capture_draws(app, camera, 1)
}

pub(crate) fn screenshot(app: &mut App, camera: Entity) -> Vec<u8> {
    let image = app
        .world()
        .get::<RenderTarget>(camera)
        .unwrap()
        .as_image()
        .unwrap()
        .clone();
    app.world_mut().spawn(Screenshot::image(image)).observe(
        |event: On<ScreenshotCaptured>, mut commands: Commands| {
            commands.insert_resource(Pixels(event.image.data.clone().unwrap()));
        },
    );
    update_until(app, |app| app.world().contains_resource::<Pixels>());
    app.world_mut().remove_resource::<Pixels>().unwrap().0
}

fn capture_draws(app: &mut App, camera: Entity, draws: u32) -> Vec<u8> {
    let pixels = screenshot(app, camera);
    let report = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap();
    if draws > 0 {
        assert_eq!(report.active(), Some(VoxelPath::ComputeDirect));
    }
    assert_eq!((report.submitted(), report.calls), (draws as usize, draws));
    pixels
}

fn surfaces(app: &App) -> &Surfaces {
    app.sub_app(RenderApp).world().resource::<Surfaces>()
}

fn assert_unchanged(app: &mut App, camera: Entity, baseline: &[u8]) {
    let pixels = capture(app, camera);
    assert_eq!(pixels.len(), baseline.len());
    let changed = pixels
        .chunks_exact(4)
        .zip(baseline.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .collect::<Vec<_>>();
    assert!(
        changed.is_empty(),
        "{} pixels changed, first few (index, actual, expected) {:?}",
        changed.len(),
        &changed[..changed.len().min(8)]
    );
}

fn ids(app: &App, camera: Entity, draw: Entity, opacity: f32, size: UVec2) -> [TextureId; 2] {
    let camera = app.world().get::<RenderEntity>(camera).unwrap().id();
    let request = &app.sub_app(RenderApp).world().resource::<Requests>().0[&camera][0];
    assert_eq!(
        request.draw,
        app.world().get::<RenderEntity>(draw).unwrap().id()
    );
    assert_eq!(request.opacity.to_bits(), opacity.to_bits());
    let pair = &surfaces(app).views[&camera];
    for (texture, format) in [(&pair.owner.texture, OWNER), (&pair.depth.texture, DEPTH)] {
        assert_eq!(texture.format(), format);
        assert_eq!(texture.sample_count(), 4);
        assert_eq!(texture.usage(), USAGE);
        assert_eq!(UVec2::new(texture.width(), texture.height()), size);
    }
    [pair.owner.texture.id(), pair.depth.texture.id()]
}

#[test]
#[ignore = "requires a graphics adapter with 4x MSAA R32Uint and Depth32Float"]
fn headless_surface_lifetime_preserves_opaque_draw() {
    let mut app = headless();
    let image = target(&mut app, 512, 512);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            image,
            Msaa::Sample4,
            Transform::from_xyz(0., 2., 12.).looking_at(Vec3::Y * 2., Vec3::Y),
        ))
        .id();
    let actor = crate::plugin_tests::spawn_paused_arm(app.world_mut());
    update_until(&mut app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .is_some_and(|report| report.active() == Some(VoxelPath::ComputeDirect))
    });
    let draw = app
        .world_mut()
        .query_filtered::<Entity, With<BillboardDraw>>()
        .single(app.world())
        .unwrap();
    let baseline = capture(&mut app, camera);
    assert!(
        baseline
            .chunks_exact(4)
            .any(|pixel| pixel != &baseline[..4])
    );
    assert!(surfaces(&app).views.is_empty());

    let size = UVec2::splat(512);
    app.world_mut()
        .entity_mut(camera)
        .insert(VoxelSurfaceOpacity::uniform(actor, 0.0));
    app.update();
    let first = ids(&app, camera, draw, 0., size);
    owners::select(&mut app, camera, actor, 0.5);
    assert_ne!(
        capture(&mut app, camera)
            .iter()
            .zip(&baseline)
            .position(|(a, b)| a != b),
        None
    );
    assert_eq!(ids(&app, camera, draw, 0.5, size), first);

    let other_target = target(&mut app, 512, 512);
    let transform = *app.world().get::<Transform>(camera).unwrap();
    let other = app
        .world_mut()
        .spawn((Camera3d::default(), other_target, transform, Msaa::Sample4))
        .id();
    assert_unchanged(&mut app, other, &baseline);
    assert_eq!(surfaces(&app).views.len(), 1);
    app.world_mut()
        .entity_mut(other)
        .insert(VoxelSurfaceOpacity::uniform(actor, 0.25));
    app.update();
    let separate = ids(&app, other, draw, 0.25, size);
    assert!(first.iter().all(|id| !separate.contains(id)));
    app.world_mut().despawn(other);
    app.update();
    assert_eq!(surfaces(&app).views.len(), 1);
    assert_eq!(ids(&app, camera, draw, 0.5, size), first);

    let resized = target(&mut app, 384, 256);
    app.world_mut().entity_mut(camera).insert(resized);
    let size = UVec2::new(384, 256);
    // Bevy updates the physical camera dimensions on the image asset event.
    update_until(&mut app, |app| {
        app.world()
            .get::<Camera>(camera)
            .unwrap()
            .physical_target_size()
            == Some(size)
    });
    let second = ids(&app, camera, draw, 0.5, size);
    assert!(first.iter().all(|id| !second.contains(id)));
    app.world_mut().entity_mut(camera).insert(Msaa::Off);
    app.update();
    assert!(surfaces(&app).views.is_empty());
    app.world_mut().entity_mut(camera).insert(Msaa::Sample4);
    app.update();
    ids(&app, camera, draw, 0.5, size);
    app.world_mut()
        .entity_mut(camera)
        .remove::<VoxelSurfaceOpacity>();
    app.update();
    assert!(surfaces(&app).views.is_empty());
    app.world_mut()
        .entity_mut(camera)
        .insert(VoxelSurfaceOpacity::uniform(actor, 1.));
    app.update();
    ids(&app, camera, draw, 1., size);
    app.world_mut().despawn(camera);
    app.update();
    assert!(surfaces(&app).views.is_empty());
}

#[test]
#[ignore = "requires a graphics adapter with 4x MSAA R32Uint and Depth32Float"]
fn replacement_device_drops_private_textures() {
    let mut world = World::new();
    for _ in 0..2 {
        let gpu = crate::point_pool::tests::new_device();
        world.insert_resource(gpu.0.clone());
        world.insert_resource(gpu.3);
        bevy::render::init_gpu_resource::<Surfaces>(&mut world);
        let mut surfaces = world.resource_mut::<Surfaces>();
        assert!(surfaces.views.is_empty());
        assert!(surfaces.limit > 0);
        surfaces.views.insert(
            Entity::PLACEHOLDER,
            Attachments::new(&gpu.0, Extent3d::default()),
        );
    }
}
