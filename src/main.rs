//! Standalone viewer and Photographrwr entry point.
mod cli;
mod packages;

use animatrwr::{
    ViewerPlugin,
    plugins::photographrwr::{
        run_headless_package_with_raster, run_headless_package_with_renderer,
    },
    plugins::viewer::{
        AnimationViewer, BenchmarkPreset, LabBenchPlugin, PartialGrid, ShowRotationCycle,
        ViewerLanguage, ViewerStartup,
        settings::{
            GraphicsProfile, SettingsSource, ViewerOverrides, ViewerPreferences, ViewerSettings,
        },
    },
};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode, WindowResolution};
use bevy_voxel_anim::{RotationSettings, VoxelAnimPlugin};
use cli::Request;
use rwr_catalog::{SelectionError, integration::PackageRequest};

const BENCHMARK_SIZE: UVec2 = UVec2::new(800, 600);

#[derive(Debug)]
struct ViewerRequest {
    settings: Option<Box<ViewerSettings>>,
    ultra: bool,
    preferences: bevy_voxel_anim::VoxelRenderPreferences,
    requested: (&'static str, &'static str),
    startup: Option<ViewerStartup>,
    package: PackageRequest,
    rotation: RotationSettings,
    language: Option<ViewerLanguage>,
    mode: ViewerMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewerMode {
    Interactive {
        window_size: Option<(u32, u32)>,
        show_rot_cycle: bool,
        no_oit_fades: bool,
        graphics: Option<GraphicsProfile>,
        vsync: Option<bool>,
        near_camera_fade: Option<bool>,
    },
    Benchmark {
        headless: bool,
        preset: BenchmarkPreset,
        partial_grid: bool,
        sticks: bool,
    },
}

fn viewer_window(mode: ViewerMode, vsync: bool) -> Window {
    let mut window = Window {
        title: if cfg!(debug_assertions) {
            "animatrwr (debug)"
        } else {
            "animatrwr"
        }
        .into(),
        present_mode: if vsync {
            bevy::window::PresentMode::Fifo
        } else {
            bevy::window::PresentMode::AutoNoVsync
        },
        ..default()
    };
    match mode {
        ViewerMode::Benchmark { .. } => {
            window.resolution = WindowResolution::new(BENCHMARK_SIZE.x, BENCHMARK_SIZE.y);
            window.present_mode = bevy::window::PresentMode::AutoNoVsync;
            window.resizable = false;
        }
        ViewerMode::Interactive {
            window_size: Some((width, height)),
            ..
        } => {
            window.resolution = WindowResolution::new(width, height);
        }
        ViewerMode::Interactive {
            window_size: None, ..
        } => {
            // Winit only knows the current monitor once the window exists.
            window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
        }
    }
    window
}

// Default viewing can start with the embedded character. Explicit extra roots
// must be discoverable, even when no initial package was chosen.
fn configure_viewer_sources(
    app: &mut App,
    request: &PackageRequest,
    benchmark: bool,
) -> Result<(), SelectionError> {
    let discovery = &request.discovery;
    let result = match discovery.discover() {
        Ok(roots) => request.configure_with_roots(app, roots),
        Err(error) if !discovery.asset_roots.is_empty() || !discovery.workshop_dirs.is_empty() => {
            return Err(error.into());
        }
        Err(error) => Err(error.into()),
    };
    if benchmark || request.package.is_some() {
        return result;
    }
    if let Err(error) = result {
        eprintln!("[discovery] {error} Using embedded character.");
    }
    Ok(())
}

fn main() -> AppExit {
    match cli::parse_with_root(std::env::args_os(), bevy::platform::dirs::preferences_dir)
        .unwrap_or_else(|error| error.exit())
    {
        Request::Viewer(request) => run_viewer(request),
        Request::Packages(discovery, command) => match packages::run(&discovery, command) {
            Ok(()) => AppExit::Success,
            Err(error) => {
                eprintln!("error: {error}");
                AppExit::error()
            }
        },
        Request::Render {
            ultra,
            package,
            photo,
            rotation,
            preferences,
        } => {
            if ultra {
                run_headless_package_with_raster(package, photo, rotation)
            } else {
                run_headless_package_with_renderer(package, photo, rotation, preferences)
            }
        }
    }
}

// Consume the snapshot that resolved graphics. Never read a second, potentially
// different file between validating the launch and constructing the window.
fn configure_settings(app: &mut App, request: &mut ViewerRequest) {
    let ViewerMode::Interactive {
        ref mut window_size,
        vsync,
        near_camera_fade,
        graphics,
        ..
    } = request.mode
    else {
        return;
    };
    let Some(settings) = request.settings.take() else {
        return;
    };
    if let SettingsSource::Blocked(error) = &settings.source {
        eprintln!(
            "[settings] {error}. Using embedded defaults. Check the settings file or use --no-settings."
        );
    }
    let saved = settings.saved;
    let launch = ViewerOverrides {
        window_size: window_size.map(Into::into),
        graphics,
        vsync,
        near_camera_fade,
        language: request.language,
    };
    let session = launch.resolve(saved, request.preferences);
    *window_size = (!session.fullscreen).then(|| session.window_size.into());
    app.insert_resource(launch)
        .insert_resource(*settings)
        .insert_resource(session);
}

fn run_viewer(mut request: ViewerRequest) -> AppExit {
    let benchmark = matches!(request.mode, ViewerMode::Benchmark { .. });
    // Keep this guard alive through discovery, device creation and app teardown.
    // A Bevy system cannot time out a driver that blocks the schedule itself.
    let _guard = benchmark.then(benchmark_watchdog);
    let mut app = App::new();
    configure_settings(&mut app, &mut request);
    app.insert_resource(request.preferences);
    if benchmark {
        report_request(&request);
    }
    if let Err(error) = prepare_viewer(&mut app, &request) {
        eprintln!("error: {error}");
        return AppExit::error();
    }
    if benchmark {
        // Bevy can panic while selecting an adapter or creating a device.
        // Keep the original diagnostic and discard the partially built app.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            install_viewer(&mut app, request.mode);
        }))
        .is_err()
        {
            eprintln!(
                "LAB BENCH could not initialise Bevy and the GPU. Check the graphics driver and WGPU_BACKEND."
            );
            return AppExit::error();
        }
        add_benchmark(&mut app, request.mode);
        LabBenchPlugin::run(&mut app)
    } else {
        install_viewer(&mut app, request.mode);
        app.run()
    }
}

#[expect(
    clippy::print_stdout,
    reason = "Preserve original CLI choices in benchmark metadata"
)]
fn report_request(request: &ViewerRequest) {
    let (graphics, submission) = request.requested;
    let resolved = if request.ultra {
        "compute-raster".to_owned()
    } else {
        request.preferences.path().to_string()
    };
    println!("LAB BENCH graphics={graphics} submission={submission} resolved={resolved}");
}

fn install_viewer(app: &mut App, mode: ViewerMode) {
    if matches!(mode, ViewerMode::Benchmark { headless: true, .. }) {
        ViewerPlugin::install_offscreen(app, BENCHMARK_SIZE, default());
    } else {
        let vsync = app
            .world()
            .get_resource::<ViewerPreferences>()
            .is_some_and(|p| p.vsync);
        let plugins = match mode {
            ViewerMode::Benchmark { .. } => animatrwr::plugins::synchronous_render_plugins(),
            ViewerMode::Interactive { .. } => DefaultPlugins.build(),
        };
        app.add_plugins((
            plugins.set(WindowPlugin {
                primary_window: Some(viewer_window(mode, vsync)),
                ..default()
            }),
            VoxelAnimPlugin,
            ViewerPlugin,
        ));
    }
}

fn benchmark_watchdog() -> std::sync::mpsc::Sender<()> {
    use std::{sync::mpsc, time::Duration};

    let (guard, done) = mpsc::channel();
    std::thread::spawn(move || {
        if matches!(
            done.recv_timeout(Duration::from_mins(5)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            eprintln!(
                "LAB BENCH exceeded the five-minute limit for startup, sampling and shutdown"
            );
            std::process::exit(1);
        }
    });
    guard
}

fn prepare_viewer(app: &mut App, request: &ViewerRequest) -> Result<(), SelectionError> {
    app.insert_resource(request.rotation);
    // The resolved Ultra profile opts the viewer camera into rasterisation.
    if request.ultra {
        app.insert_resource(animatrwr::plugins::ULTRA_RASTER_BUDGET);
    }
    if matches!(
        request.mode,
        ViewerMode::Interactive {
            no_oit_fades: true,
            ..
        }
    ) {
        app.insert_resource(animatrwr::plugins::viewer::DisableOitFades);
    }
    if let Some(startup) = &request.startup {
        app.insert_resource(startup.clone());
    }
    if matches!(
        request.mode,
        ViewerMode::Interactive {
            show_rot_cycle: true,
            ..
        }
    ) {
        app.insert_resource(ShowRotationCycle);
    }
    let session = app.world().get_resource::<ViewerPreferences>().copied();
    if session.is_some_and(|p| p.near_camera_fade) {
        let range = app
            .world()
            .resource::<ViewerSettings>()
            .camera_fade_override();
        app.add_systems(
            PostStartup,
            move |mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>| {
                let mut camera = commands.entity(*camera);
                camera.insert(bevy_voxel_anim::VoxelCameraFade);
                if let Some(range) = range {
                    camera.insert(range);
                }
            },
        );
    }
    if let Some(language) = session.map_or(request.language, |p| p.language) {
        app.insert_resource(language);
    }
    let benchmark = matches!(request.mode, ViewerMode::Benchmark { .. });
    configure_viewer_sources(app, &request.package, benchmark)
}

fn add_benchmark(app: &mut App, mode: ViewerMode) {
    if let ViewerMode::Benchmark {
        preset,
        partial_grid,
        sticks,
        ..
    } = mode
    {
        app.insert_resource(preset);
        if partial_grid {
            app.insert_resource(PartialGrid);
        }
        app.world_mut()
            .resource_mut::<AnimationViewer>()
            .show_sticks = sticks;
        app.add_plugins(LabBenchPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use animatrwr::plugins::photographrwr::{
        CapturedPhoto, PhotoRequest, PhotographrwrPlugin, PreparedPhoto, Selection,
    };
    use bevy::{
        asset::io::{AssetSourceBuilder, memory::MemoryAssetReader},
        camera::{RenderTarget, visibility::RenderLayers},
        render::{RenderApp, render_resource::TextureFormat, renderer::RenderDevice},
    };
    use rwr_catalog::integration::DiscoveredRwrFiles;
    use std::{
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    #[test]
    fn default_viewer_can_fall_back_but_explicit_selection_and_benchmarks_fail() {
        use rwr_catalog::{DiscoveryError, integration::RegisteredRoots};

        let dir = tempfile::tempdir().unwrap();
        let mut request = PackageRequest::default();
        request.discovery.rwr_dir = Some(dir.path().to_owned());
        std::fs::create_dir_all(dir.path().join("media/packages")).unwrap();
        let mut viewer = App::new();
        configure_viewer_sources(&mut viewer, &request, false).unwrap();
        assert!(viewer.world().contains_resource::<RegisteredRoots>());
        assert!(!viewer.world().contains_resource::<DiscoveredRwrFiles>());
        assert!(matches!(
            configure_viewer_sources(&mut App::new(), &request, true),
            Err(SelectionError::PackageNotFound(key)) if key == "game/vanilla"
        ));
        request.package = Some("game/missing".into());
        assert!(matches!(
            configure_viewer_sources(&mut App::new(), &request, false),
            Err(SelectionError::PackageNotFound(key)) if key == "game/missing"
        ));
        request.package = None;
        request
            .discovery
            .workshop_dirs
            .push(dir.path().join("absent"));
        assert!(matches!(
            configure_viewer_sources(&mut App::new(), &request, false),
            Err(SelectionError::Discovery(DiscoveryError::InvalidRoot {
                option: "--workshop-dir",
                ..
            }))
        ));
    }

    #[test]
    fn viewer_and_benchmark_window_defaults() {
        let interactive = |window_size| ViewerMode::Interactive {
            window_size,
            show_rot_cycle: false,
            no_oit_fades: false,
            graphics: None,
            vsync: None,
            near_camera_fade: None,
        };
        let fullscreen = viewer_window(interactive(None), true);
        assert_eq!(
            fullscreen.mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        );
        let sized = viewer_window(interactive(Some((910, 630))), false);
        assert_eq!(sized.present_mode, bevy::window::PresentMode::AutoNoVsync);
        assert_eq!(sized.mode, WindowMode::Windowed);
        assert_eq!(sized.physical_size(), UVec2::new(910, 630));
        assert!(sized.resizable);
        let bench = viewer_window(
            ViewerMode::Benchmark {
                headless: false,
                preset: BenchmarkPreset::Quick,
                partial_grid: false,
                sticks: false,
            },
            true,
        );
        assert_eq!(bench.mode, WindowMode::Windowed);
        assert_eq!(bench.physical_size(), UVec2::new(800, 600));
        assert_eq!(bench.present_mode, bevy::window::PresentMode::AutoNoVsync);
        assert!(!bench.resizable);
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "Both padding values are exactly representable"
    )]
    fn render_padding_defaults_to_five_percent_and_accepts_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("agent.png");
        let args = [
            "animatrwr",
            "render",
            "shot",
            "agent",
            "-o",
            output.to_str().unwrap(),
        ];
        assert_eq!(photo_request(args).padding, 5.);
        let custom = photo_request(args.into_iter().chain(["--padding", "10"]));
        assert_eq!(custom.padding, 10.);
    }

    fn photo_request<'a>(args: impl IntoIterator<Item = &'a str>) -> PhotoRequest {
        let Request::Render { photo, .. } = cli::parse_from(args).unwrap() else {
            panic!("expected a render request")
        };
        photo
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn photographrwr_loads_without_a_window() {
        capture_fixture(true);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn photographrwr_coloured_edges() {
        capture_fixture(false);
    }

    fn fixture_assets() -> MemoryAssetReader {
        let reader = MemoryAssetReader::default();
        let model = r#"<model>
            <voxels><voxel x="0" y="0" z="0" r="1" g="0" b="0"/></voxels>
            <skeletonVoxelBindings><group constraintIndex="0"><voxel index="0"/></group></skeletonVoxelBindings>
            <skeleton>
                <particle id="0" x="0" y="0" z="0"/>
                <particle id="1" x="0" y="1" z="0"/>
                <stick a="0" b="1"/>
            </skeleton>
        </model>"#;
        reader.root.insert_asset_text(Path::new("agent.xml"), model);
        reader.root.insert_asset_text(
            Path::new("blue.xml"),
            &model.replace(r#"r="1" g="0" b="0""#, r#"r="0" g="0" b="1""#),
        );
        reader.root.insert_asset_text(
            Path::new("clips.xml"),
            r#"<animations>
            <animation comment="still" end="1" loop="1">
                <frame time="0"><position x="0" y="0" z="0"/><position x="0" y="1" z="0"/></frame>
            </animation></animations>"#,
        );
        reader
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn photographrwr_overlay_preserves_voxels_and_edge_coverage() {
        skeleton_fixture("overlay", true);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn photographrwr_skeleton_excludes_voxels() {
        skeleton_fixture("only", false);
    }

    fn skeleton_fixture(mode: &str, overlay: bool) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pose.png");
        let request = photo_request([
            "animatrwr",
            "render",
            "shot",
            "blue",
            "--skeleton",
            mode,
            "--joint-markers",
            "--size",
            "256x256",
            "--output",
            path.to_str().unwrap(),
        ]);
        let reader = fixture_assets();
        let mut app = App::new();
        app.register_asset_source(
            "rwr",
            AssetSourceBuilder::new(move || Box::new(reader.clone())),
        )
        .insert_resource(DiscoveredRwrFiles::new(
            vec!["blue.xml".into()],
            Some("clips.xml".into()),
        ))
        .insert_resource(request)
        .add_plugins(PhotographrwrPlugin);
        assert_eq!(app.run(), AppExit::Success);
        let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        let samples = pixels.as_chunks::<4>().0;
        assert!(samples.contains(&[0; 4]));
        assert_eq!(samples.contains(&[0, 0, 255, 255]), overlay);
        // The first bone is linear RGB (1, 0.2, 0.2), stored as sRGB. The
        // transparent outline must retain single-resolve 4x MSAA coverage.
        assert!(samples.iter().any(|&[r, g, b, a]| a == 255
            && r == 255
            && g.abs_diff(124) <= 1
            && b.abs_diff(124) <= 1));
        assert!(
            samples
                .iter()
                .any(|&[r, g, b, a]| a == 255 && r == g && g == b && r > 120)
        );
        assert!(samples.iter().any(|p| (1..255).contains(&p[3])));
        assert!(
            samples
                .iter()
                .all(|p| matches!(p[3], 0 | 63..=64 | 127..=128 | 191..=192 | 255))
        );
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn photographrwr_catalogue_continues_after_a_failed_model() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path();
        let request = photo_request([
            "animatrwr",
            "render",
            "catalogue",
            "--size",
            "64x64",
            "--output",
            output.to_str().unwrap(),
        ]);
        let reader = fixture_assets();
        let mut app = App::new();
        app.register_asset_source(
            "rwr",
            AssetSourceBuilder::new(move || Box::new(reader.clone())),
        )
        .insert_resource(DiscoveredRwrFiles::new(
            vec!["agent.xml".into(), "missing.xml".into(), "blue.xml".into()],
            Some("clips.xml".into()),
        ))
        .insert_resource(request)
        .add_plugins(PhotographrwrPlugin);
        assert_eq!(app.run(), AppExit::error());
        assert!(!output.join("missing.png").exists());
        for (name, colour) in [
            ("agent.png", [255, 0, 0, 255]),
            ("blue.png", [0, 0, 255, 255]),
        ] {
            let file = std::io::BufReader::new(std::fs::File::open(output.join(name)).unwrap());
            let mut reader = png::Decoder::new(file).read_info().unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut pixels).unwrap();
            assert!(pixels.as_chunks::<4>().0.contains(&colour));
        }
    }

    #[expect(
        clippy::float_cmp,
        reason = "Capture must hold the player at exactly time zero"
    )]
    fn capture_fixture(outlined: bool) {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("agent.png");
        let request = photo_request([
            "animatrwr",
            "render",
            "shot",
            "AGENT",
            "-s",
            "640x480",
            // Fractional pixel boundaries exercise partial MSAA coverage.
            "--padding",
            "10.1",
            "--zoom",
            if outlined { "1" } else { "0.75" },
            "--output",
            output.to_str().unwrap(),
        ]);
        let reader = fixture_assets();
        let mut app = App::new();
        app.register_asset_source(
            "rwr",
            AssetSourceBuilder::new(move || Box::new(reader.clone())),
        )
        .insert_resource(DiscoveredRwrFiles::new(
            vec!["agent.xml".into()],
            Some("clips.xml".into()),
        ))
        .insert_resource(request)
        .add_plugins(PhotographrwrPlugin);
        if !outlined {
            app.add_systems(
                PostUpdate,
                expose_edges
                    .before(TransformSystems::Propagate)
                    .run_if(not(resource_exists::<PreparedPhoto>)),
            );
        }
        assert!(app.get_sub_app(RenderApp).is_some());
        assert!(!app.is_plugin_added::<bevy::winit::WinitPlugin>());
        assert!(!app.is_plugin_added::<ViewerPlugin>());
        assert!(!app.is_plugin_added::<LabBenchPlugin>());
        let loaded = Arc::new(AtomicBool::new(false));
        let observed = loaded.clone();
        let start = Instant::now();
        app.add_systems(
            Last,
            move |_: Res<RenderDevice>,
                  windows: Query<&Window>,
                  cameras: Query<(&Camera, &RenderTarget, &Msaa, &Projection, &RenderLayers), With<Camera3d>>,
                  draws: Query<&RenderLayers, With<bevy_voxel_anim::BillboardDraw>>,
                  images: Res<Assets<Image>>,
                  captured: Option<Res<CapturedPhoto>>,
                  prepared: Option<Res<PreparedPhoto>>,
                  selection: Option<Res<Selection>>,
                  players: Query<(&bevy_voxel_anim::components::AnimationPlayer, &Children)>| {
                assert!(windows.is_empty());
                assert!(start.elapsed() < Duration::from_secs(30));
                if let Some(PreparedPhoto::Character(entity)) = prepared.as_deref() {
                    if cameras.is_empty() {
                        assert!(captured.is_none());
                        return;
                    }
                    let (camera, target, msaa, projection, layers) = cameras.single().unwrap();
                    assert!(!layers.intersects(&RenderLayers::default()));
                    assert!(matches!(projection, Projection::Perspective(_)));
                    assert_eq!(*msaa, Msaa::Sample4);
                    assert!(matches!(camera.clear_color, ClearColorConfig::Custom(c) if c == Color::NONE));
                    let RenderTarget::Image(target) = target else {
                        panic!("expected an offscreen image target");
                    };
                    let image = images.get(&target.handle).unwrap();
                    assert_eq!(image.size(), UVec2::new(640, 480));
                    assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
                    assert_eq!(image.texture_descriptor.sample_count, 1);
                    let (player, children) = players.get(*entity).unwrap();
                    assert_eq!(children.len(), 1);
                    assert_eq!(draws.get(children[0]).unwrap(), layers);
                    assert_eq!(player.clip_name, selection.unwrap().clip);
                    assert_eq!(player.time, 0.0);
                    assert!(!player.playing);
                    if let Some(photo) = captured {
                        assert_eq!(photo.0.size(), UVec2::new(640, 480));
                        let pixels = photo.0.data.as_ref().unwrap();
                        assert!(pixels.chunks_exact(4).any(|p| p[3] == 0));
                        assert!(pixels.chunks_exact(4).any(|p| p[3] > 0));
                        observed.store(true, Ordering::Relaxed);
                    }
                }
            },
        );
        assert_eq!(app.run(), AppExit::Success);
        assert!(loaded.load(Ordering::Relaxed));
        assert_capture_pixels(&output, outlined);
    }

    // Expose the red surface to the transparent background at the silhouette.
    fn expose_edges(mut draws: Query<&mut bevy_voxel_anim::SkinnedUniforms>) {
        for mut draw in &mut draws {
            draw.outline_offset = 0.0;
        }
    }

    fn assert_capture_pixels(output: &std::path::Path, outlined: bool) {
        let file = std::io::BufReader::new(std::fs::File::open(output).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((frame.width, frame.height), (640, 480));
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        assert!(pixels.chunks_exact(4).any(|p| p == [0; 4]));
        assert!(pixels.chunks_exact(4).any(|p| p[3] > 0));
        let samples = pixels.as_chunks::<4>().0;
        // 480 * 10.1% = 48.48 pixels. The square is centred horizontally.
        let mut min = UVec2::MAX;
        let mut max = UVec2::ZERO;
        for (index, pixel) in (0_u32..).zip(samples) {
            if pixel[3] != 0 {
                let pos = UVec2::new(index % 640, index / 640);
                min = min.min(pos);
                max = max.max(pos);
            }
        }
        let inset = if outlined { 48 } else { 96 };
        assert_eq!(min, UVec2::new(80 + inset, inset));
        assert_eq!(max, UVec2::new(639, 479) - min);
        assert!(samples.contains(&[255, 0, 0, 255]));
        let mut edges = samples
            .iter()
            .filter(|p| (1..255).contains(&p[3]))
            .peekable();
        assert!(edges.peek().is_some());
        if outlined {
            assert!(samples.contains(&[0, 0, 0, 255]));
            assert!(edges.all(|p| p[..3] == [0, 0, 0]));
        } else {
            // Allow for quantisation of the resolved sRGB and alpha channels.
            assert!(edges.all(|p| p[0] >= 252 && p[1..3] == [0, 0]));
        }
    }
}
