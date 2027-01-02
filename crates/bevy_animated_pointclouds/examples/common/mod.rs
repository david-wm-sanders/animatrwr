//! Offscreen host shared by the three examples. Each frame is 320 x 256 RGBA8.
use bevy::{
    app::PluginsState,
    camera::{Hdr, RenderTarget},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
};
#[cfg(feature = "static-cloud")]
use bevy_animated_pointclouds::static_cloud;
use bevy_animated_pointclouds::{
    AnimatedPointCloudPlugin, CloudAppExt, Registry, Route, SkinnedVoxels, VoxelCameraFade,
    VoxelCameraFadeRange, VoxelFallback, VoxelPath, VoxelRasterBudget, VoxelRasterCamera,
    VoxelRenderPreferences, VoxelRenderStatus, VoxelStandardCamera,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Resource)]
struct Pixels(Vec<u8>);
fn receive(event: On<ScreenshotCaptured>, mut commands: Commands) {
    if let Some(data) = &event.image.data {
        commands.insert_resource(Pixels(data.clone()));
    }
}

pub struct Scene {
    pub app: App,
    pub camera: Entity,
    image: Handle<Image>,
    profile: String,
    output: PathBuf,
}

impl Scene {
    pub fn new(animated: bool, mixed: bool) -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let profile = args.next().unwrap_or_else(|| "ultra".into());
        let output = args
            .next()
            .map_or_else(|| PathBuf::from("target/cloud-examples"), PathBuf::from);
        let prefs = match profile.as_str() {
            "low" => VoxelRenderPreferences::new(
                VoxelPath::VertexDirect,
                VoxelFallback::RequireRequested,
            ),
            "medium" | "ultra" => VoxelRenderPreferences::new(
                VoxelPath::ComputeDirect,
                VoxelFallback::RequireRequested,
            ),
            "high" => {
                VoxelRenderPreferences::compacted_with_fallback(VoxelFallback::RequireRequested)
            }
            _ => return Err("expected low|medium|high|ultra [output-directory]".into()),
        };
        let mut app = App::new();
        app.insert_resource(ClearColor(Color::srgb(0.10, 0.12, 0.16)))
            .insert_resource(prefs)
            .insert_resource(VoxelRasterBudget(256 << 20))
            .add_plugins(DefaultPlugins.set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            }));
        if mixed {
            app.add_plugins(bevy_msaa_oit::MsaaOitPlugin);
        }
        app.add_plugins(AnimatedPointCloudPlugin);
        #[cfg(feature = "static-cloud")]
        if !animated || mixed {
            app.add_plugins(static_cloud::StaticCloudPlugin);
        }
        if animated {
            app.try_register_cloud_layout::<SkinnedVoxels<32>>()?;
            let route = match profile.as_str() {
                "ultra" => Route::Raster,
                "low" => Route::Vertex,
                _ => Route::Compute,
            };
            app.world()
                .resource::<Registry>()
                .for_route::<SkinnedVoxels<32>>(route)?;
        }
        assert_eq!(app.get_added_plugins::<AnimatedPointCloudPlugin>().len(), 1);
        gpu_benchmark::install(&mut app, false);
        while app.plugins_state() == PluginsState::Adding {
            bevy::tasks::tick_global_task_pools_on_main_thread();
        }
        app.finish();
        app.cleanup();
        gpu_benchmark::supervision::admit(&mut app, "standalone clouds")?;
        let (camera, image) = camera(app.world_mut(), &profile, mixed)?;
        std::fs::create_dir_all(&output)?;
        app.update();
        if guarded() {
            gpu_benchmark::supervision::admit_timing(&mut app, "cloud readback")?;
            gpu_benchmark::supervision::boundary(&mut app, "before")?;
        }
        Ok(Self {
            app,
            camera,
            image,
            profile,
            output,
        })
    }

    pub fn capture(&mut self, name: &str, count: usize, partial: usize) -> Result<Vec<u8>> {
        let start = Instant::now();
        let mut ready = 0;
        loop {
            self.app.update();
            let status = self.app.world().resource::<VoxelRenderStatus>();
            let raster = status.raster(self.camera);
            let view = status.view(self.camera);
            if start.elapsed() > Duration::from_secs(30) {
                return Err(format!("timeout {raster:?} {view:?}").into());
            }
            let matched = match self.profile.as_str() {
                "ultra" => raster.is_some_and(|r| {
                    r.matches_request() && r.expected == count && r.partial == partial
                }),
                "high" => {
                    status.standard(self.camera)
                        && view.is_some_and(|v| v.matches_request() && v.compacted == 1)
                }
                _ => view.is_some_and(|v| v.matches_request() && v.submitted() == count),
            };
            if !matched
                || self
                    .app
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
            if ready == 10 {
                self.app
                    .world_mut()
                    .spawn(Screenshot::image(self.image.clone()))
                    .observe(receive);
            }
            if let Some(Pixels(bytes)) = self.app.world_mut().remove_resource::<Pixels>() {
                assert_eq!(bytes.len(), 320 * 256 * 4);
                assert!(
                    bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[..3].iter().any(|c| *c > 150))
                );
                std::fs::write(self.output.join(format!("{name}.rgba")), &bytes)?;
                info!("{name} {} {count} clouds, {partial} partial", self.profile);
                return Ok(bytes);
            }
        }
    }
    pub fn finish(mut self) -> Result {
        if guarded() {
            gpu_benchmark::supervision::boundary(&mut self.app, "after")?;
        }
        Ok(())
    }
}
fn guarded() -> bool {
    std::env::var_os("RWR_GPU_GUARD").is_some()
}

fn camera(world: &mut World, profile: &str, mixed: bool) -> Result<(Entity, Handle<Image>)> {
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
            fov: std::f32::consts::FRAC_PI_2,
            ..default()
        }),
        Transform::from_xyz(0., 0., 8.),
        Hdr,
        Msaa::Sample4,
        Tonemapping::None,
        DebandDither::Disabled,
    ));
    if profile == "ultra" {
        view.insert(VoxelRasterCamera);
    }
    if profile == "high" {
        view.insert(VoxelStandardCamera);
    }
    if mixed {
        view.insert((
            bevy_msaa_oit::MsaaOit::default(),
            VoxelCameraFade,
            VoxelCameraFadeRange::new(4., 14.).ok_or("invalid fade range")?,
        ));
    }
    let camera = view.id();
    Ok((camera, image))
}
