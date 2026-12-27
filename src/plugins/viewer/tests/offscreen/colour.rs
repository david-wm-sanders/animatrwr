//! Plan 35. Use separate processes for screenshots, allocation samples,
//! synchronised update intervals and GPU timestamps. No window or input.
#[cfg(feature = "visibility-probe")]
mod outlines;
#[cfg(feature = "compute-rasterisation")]
mod raster;

use super::*;
use crate::plugins::viewer::{
    AnimationViewer, OpacityAction, PartialGrid, ToggleGrid, ViewerStartup,
};
use bevy::{
    app::PluginsState,
    diagnostic::DiagnosticPath,
    render::{
        RenderApp,
        diagnostic::RenderDiagnosticsPlugin,
        render_resource::TextureFormat,
        renderer::{RenderAdapterInfo, RenderDevice},
        sync_world::RenderEntity,
        view::ViewTarget,
    },
};
use bevy_voxel_anim::{
    VoxelPath, VoxelRenderPreferences, VoxelRenderSettings, VoxelRenderStatus,
    diagnostics::{VisibilityDiagnostics, VisibilityMode},
};
use std::{env, path::PathBuf};

const HD: UVec2 = UVec2::new(1920, 1080);
const QHD: UVec2 = UVec2::new(2560, 1440);

fn start(prefs: VoxelRenderPreferences, gpu: bool) -> (App, Entity) {
    start_with(prefs, gpu, |_| {})
}

fn start_with(
    prefs: VoxelRenderPreferences,
    gpu: bool,
    configure: impl FnOnce(&mut App),
) -> (App, Entity) {
    let mut app = App::new();
    configure(&mut app);
    let root = PathBuf::from(env::var_os("RWR_DIR").expect("set RWR_DIR"));
    rwr_catalog::integration::configure_rwr_source(&mut app, Some(&root));
    app.insert_resource(prefs)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 60.,
        )))
        .insert_resource(ViewerStartup {
            model: Some("soldier_cowboy_pink".into()),
            animation: Some("running".into()),
            time: 0.2,
            paused: true,
        });
    ViewerPlugin::install_offscreen(&mut app, HD, default());
    // Retain the original sRGB control only in this isolated test app.
    if env::var_os("RWR_CAMERA_SRGB").is_some() {
        assert_eq!(
            app.remove_systems_in_set(
                PostStartup,
                crate::plugins::viewer::camera::configure_camera_colour,
                bevy::ecs::schedule::ScheduleCleanupPolicy::RemoveSystemsOnly,
            )
            .unwrap(),
            1
        );
    }
    if gpu {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    gpu_benchmark::install(&mut app, gpu);
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    gpu_benchmark::supervision::admit(&mut app, "camera colour").unwrap();
    let begin = Instant::now();
    loop {
        assert!(
            begin.elapsed().as_secs() < 60,
            "catalogue startup timed out"
        );
        app.update();
        let world = app.world_mut();
        if !world
            .resource::<rwr_catalog::integration::CatalogLoading>()
            .finished
            || world.contains_resource::<ViewerStartup>()
        {
            continue;
        }
        let camera = world
            .query_filtered::<Entity, With<ViewerCamera>>()
            .single(world)
            .unwrap();
        let adapter = world.resource::<RenderAdapterInfo>();
        eprintln!("adapter {:?} {} {:?}", adapter.backend, adapter.name, prefs);
        return (app, camera);
    }
}

fn resize(app: &mut App, camera: Entity, size: UVec2) {
    gpu_benchmark::supervision::admit(app, &format!("resize {size}")).unwrap();
    let image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut()
        .entity_mut(camera)
        .insert(RenderTarget::Image(handle.into()));
}

fn check(app: &App, camera: Entity, scene: &str) {
    let world = app.world();
    let prefs = *world.resource::<VoxelRenderPreferences>();
    let view = world.get::<RenderEntity>(camera).unwrap().id();
    let render = app.sub_app(RenderApp).world();
    let format = render
        .get::<ViewTarget>(view)
        .unwrap()
        .main_texture_format();
    let float = env::var_os("RWR_CAMERA_SRGB").is_none() && prefs.path() != VoxelPath::VertexDirect;
    assert_eq!(
        format,
        if float {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba8UnormSrgb
        }
    );
    assert_eq!(world.get::<Msaa>(camera), Some(&Msaa::Sample4));
    let report = world.resource::<VoxelRenderStatus>().view(camera).unwrap();
    assert!(report.matches_request(), "{report:?}");
    assert_eq!(
        report.compacted as usize,
        if prefs.compacts_voxels() {
            report.expected
        } else {
            0
        }
    );
    let size = world
        .get::<Camera>(camera)
        .unwrap()
        .physical_viewport_size()
        .unwrap();
    eprintln!("active,{scene},{}x{},{format:?},{report:?}", size.x, size.y);
    let total = world
        .resource::<rwr_catalog::integration::LoadedCatalog>()
        .models
        .len();
    match scene {
        "single" => assert_eq!(report.expected, 1),
        "full" => assert_eq!(report.expected, total),
        "partial" => assert!((2..total).contains(&report.expected)),
        _ => unreachable!(),
    }
}

#[derive(Resource)]
struct Pixels(Vec<u8>);

fn capture(app: &mut App, camera: Entity, name: &str) {
    for _ in 0..32 {
        app.update();
    }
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
    for _ in 0..120 {
        app.update();
        if let Some(Pixels(data)) = app.world_mut().remove_resource::<Pixels>() {
            let path = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
            std::fs::create_dir_all(&path).unwrap();
            let path = path.join(format!("{name}.rgba"));
            assert!(!path.exists());
            std::fs::write(path, data).unwrap();
            return;
        }
    }
    panic!("screenshot timed out");
}

fn appearance(app: &mut App, camera: Entity, profile: &str) {
    capture(app, camera, "hud");
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    capture(app, camera, "clean");
    app.world_mut()
        .resource_mut::<AnimationViewer>()
        .show_sticks = true;
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = true;
    capture(app, camera, "bones");
    app.world_mut()
        .resource_mut::<AnimationViewer>()
        .show_sticks = false;
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = false;
    if profile == "medium" {
        app.world_mut().write_message(OpacityAction::Scrub(0.5));
        capture(app, camera, "sweep");
        app.world_mut().write_message(OpacityAction::Off);
    } else if profile == "high" {
        for (mode, name) in [
            (VisibilityMode::Counts, "counts"),
            (VisibilityMode::Points, "points"),
            (VisibilityMode::Depth, "depth"),
        ] {
            app.world_mut().resource_mut::<VisibilityDiagnostics>().mode = mode;
            capture(app, camera, name);
        }
        app.world_mut().resource_mut::<VisibilityDiagnostics>().mode = VisibilityMode::Off;
    }
    capture(app, camera, "restored");
}

fn allocated(app: &App) -> u64 {
    app.world()
        .resource::<RenderDevice>()
        .wgpu_device()
        .generate_allocator_report()
        .unwrap()
        .total_allocated_bytes
}

fn measure(app: &mut App, label: &str, pass: &str) {
    // GPU timings cover the opaque pass only. Host intervals include the
    // rest of the view, UI, final SDR conversion and the completion wait.
    let path = DiagnosticPath::new("render/main_opaque_pass_3d/elapsed_gpu");
    let mut samples = Vec::new();
    if pass == "gpu" {
        let mut batch = gpu_benchmark::timestamps::Samples::next(app, 120, vec![path]);
        for _ in 0..120 + gpu_benchmark::timestamps::DRAIN {
            app.update();
            if let Some(row) = batch.read(app) {
                samples.push(row[0]);
                if batch.complete() {
                    break;
                }
            }
        }
        batch.verify(label);
    } else {
        assert_eq!(pass, "wall");
        for _ in 0..120 {
            let start = Instant::now();
            app.update();
            samples.push(start.elapsed().as_secs_f64() * 1000.);
        }
    }
    assert_eq!(samples.len(), 120);
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "sample,{label},{pass},{:.6},{:.6}",
        (samples[59] + samples[60]) * 0.5,
        samples[113]
    );
}

#[test]
#[ignore = "requires an idle GPU and the vanilla catalogue under RWR_DIR"]
fn camera_colour_review() {
    let profile = env::var("RWR_CAMERA_PROFILE").unwrap();
    let prefs = match profile.as_str() {
        "low" => VoxelRenderPreferences::default(),
        "medium" => VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default()),
        "high" => VoxelRenderPreferences::compacted(),
        _ => panic!("use low, medium or high"),
    };
    let pass = env::var("RWR_CAMERA_PASS").unwrap();
    let (mut app, camera) = start(prefs, pass == "gpu");
    // Keep Plan 35 tied to its original catalogue. Other experiments record their own roster.
    assert_eq!(
        app.world()
            .resource::<rwr_catalog::integration::LoadedCatalog>()
            .models
            .len(),
        266
    );
    for scene in ["single", "full", "partial"] {
        if scene == "partial" {
            app.world_mut().write_message(ToggleGrid);
            for _ in 0..20 {
                app.update();
            }
            app.insert_resource(PartialGrid);
        }
        if scene != "single" {
            app.world_mut().write_message(ToggleGrid);
        }
        for size in [HD, QHD] {
            if app
                .world()
                .get::<Camera>(camera)
                .unwrap()
                .physical_viewport_size()
                != Some(size)
            {
                resize(&mut app, camera, size);
            }
            let mut peak = 0;
            for _ in 0..60 {
                app.update();
                if pass == "memory" {
                    peak = peak.max(allocated(&app));
                }
            }
            check(&app, camera, scene);
            let label = format!("{scene},{}", size.y);
            match pass.as_str() {
                "visual" => {
                    if scene == "single" {
                        appearance(&mut app, camera, &profile);
                    } else {
                        capture(&mut app, camera, scene);
                    }
                    break;
                }
                "memory" => eprintln!("allocation,{label},{},{peak}", allocated(&app)),
                "gpu" | "wall" => measure(&mut app, &label, &pass),
                _ => panic!("use visual, memory, gpu or wall"),
            }
            check(&app, camera, scene);
        }
    }
}
