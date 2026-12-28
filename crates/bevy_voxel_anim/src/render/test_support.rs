//! Shared offscreen fixtures. Callers choose which renderer plugins to install.
pub(super) mod admission;
pub(super) mod camera;
pub(super) mod culling;
pub(super) mod raster;
pub(super) mod scale;
pub(super) mod scene;
pub(super) mod shader;
pub(super) mod surface;
pub(super) mod tile_lists;
pub(super) mod tile_queue;
pub(super) mod tiling;
pub(super) mod winners;

use bevy::{
    camera::RenderTarget,
    prelude::*,
    render::{
        RenderPlugin,
        render_resource::TextureFormat,
        renderer::initialize_renderer,
        settings::{RenderResources, WgpuSettings},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
};
use gpu_benchmark::supervision;
use wgpu::Features;

// Remove selected capabilities before device creation to exercise real fallback paths.
pub(super) fn device() -> RenderResources {
    let waves = Features::SUBGROUP | Features::SUBGROUP_BARRIER | Features::SUBGROUP_VERTEX;
    let disabled = match std::env::var("RWR_STRATEGY_DISABLE").as_deref() {
        Err(std::env::VarError::NotPresent) => Features::empty(),
        Ok("waves") => waves,
        Ok(mode @ ("packed" | "all")) => {
            let packed = Features::SHADER_INT64
                | Features::TEXTURE_INT64_ATOMIC
                | Features::SHADER_INT64_ATOMIC_ALL_OPS
                | Features::SHADER_INT64_ATOMIC_MIN_MAX;
            if mode == "all" {
                packed | waves
            } else {
                packed
            }
        }
        _ => panic!("expected waves, packed or all"),
    };
    let settings = WgpuSettings {
        disabled_features: (!disabled.is_empty()).then_some(disabled),
        ..default()
    };
    let gpu = bevy::tasks::block_on(initialize_renderer(
        settings.backends.unwrap(),
        None,
        &settings,
    ));
    assert!(!gpu.0.features().intersects(disabled));
    eprintln!(
        "strategy_device,{:?},{:?},{disabled:?}",
        gpu.3.get_info(),
        settings.dx12_shader_compiler
    );
    gpu
}

pub(super) fn supervised_with(gpu: &RenderResources, configure: impl FnOnce(&mut App)) -> App {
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
            render_creation: gpu.clone().into(),
            ..default()
        },
        ImagePlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::camera::CameraPlugin,
        bevy::light::LightPlugin,
        bevy::core_pipeline::CorePipelinePlugin,
        bevy::pbr::PbrPlugin::default(),
        bevy::gizmos::GizmoPlugin,
    ));
    configure(&mut app);
    let profile = app.is_plugin_added::<bevy::render::diagnostic::RenderDiagnosticsPlugin>();
    gpu_benchmark::install(&mut app, profile);
    while app.plugins_state() == bevy::app::PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app
}

pub(super) fn supervised_device(
    configure: impl FnOnce(&mut App, RenderResources),
    run: fn(&mut App),
) {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let gpu = device();
    let mut app = supervised_with(&gpu, |app| configure(app, gpu.clone()));
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    supervision::admit_timing(&mut app, "offscreen-views").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    run(&mut app);
    supervision::boundary(&mut app, "after").unwrap();
}

pub(super) fn target(app: &mut App, width: u32, height: u32) -> RenderTarget {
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

pub(super) fn update_until(app: &mut App, ready: impl Fn(&App) -> bool) {
    for _ in 0..300 {
        app.update();
        if ready(app) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("Headless renderer fixture timed out");
}

#[derive(Resource)]
struct Pixels(Vec<u8>);

pub(super) fn screenshot(app: &mut App, camera: Entity) -> Vec<u8> {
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
