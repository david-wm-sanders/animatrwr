//! Standalone viewer and Photographrwr entry point.
mod cli;
mod packages;

use animatrwr::{
    ViewerPlugin,
    plugins::photographrwr::run_headless_package_with_rotation,
    plugins::viewer::{AnimationViewer, BenchmarkPreset, LabBenchPlugin},
};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode, WindowResolution};
use bevy_voxel_anim::VoxelAnimPlugin;
use cli::Cli;
use rwr_catalog::{SelectionError, discovery::DiscoveryOptions, integration::PackageRequest};

fn viewer_window(benchmark: bool, window_size: Option<(u32, u32)>) -> Window {
    let mut window = Window {
        title: if cfg!(debug_assertions) {
            "animatrwr (debug)"
        } else {
            "animatrwr"
        }
        .into(),
        present_mode: bevy::window::PresentMode::Fifo,
        ..default()
    };
    if benchmark {
        window.resolution = WindowResolution::new(800, 600);
        window.present_mode = bevy::window::PresentMode::AutoNoVsync;
        window.resizable = false;
    } else if let Some((width, height)) = window_size {
        window.resolution = WindowResolution::new(width, height);
    } else {
        // Winit only knows the current monitor once the window exists.
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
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
    let mut args = Cli::parse_validated();
    if args.packages.list_packages
        || args.packages.check_package
        || args.packages.check_all_packages
    {
        return match packages::run(args.packages, args.rwr_dir) {
            Ok(()) => AppExit::Success,
            Err(message) => {
                eprintln!("error: {message}");
                AppExit::error()
            }
        };
    }
    let request = PackageRequest {
        discovery: DiscoveryOptions {
            rwr_dir: args.rwr_dir.take(),
            workshop_dirs: std::mem::take(&mut args.packages.workshop_dir),
            asset_roots: std::mem::take(&mut args.packages.asset_root),
        },
        package: args.packages.package.take(),
        animations_from: args.packages.animations_from.take(),
    };
    let rotation = args.rotation_settings();
    if args.render {
        return run_headless_package_with_rotation(request, args.into_request(), rotation);
    }
    let benchmark = args.benchmark;
    let mut app = App::new();
    app.insert_resource(rotation);
    if args.show_rot_cycle {
        app.insert_resource(animatrwr::plugins::viewer::ShowRotationCycle);
    }
    if let Some(language) = args.language {
        app.insert_resource(language);
    }
    if let Err(error) = configure_viewer_sources(&mut app, &request, benchmark) {
        eprintln!("error: {error}");
        return AppExit::error();
    }
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(viewer_window(benchmark, args.window_size)),
            ..default()
        }),
        VoxelAnimPlugin,
        ViewerPlugin,
    ));
    if benchmark {
        if args.standard {
            app.insert_resource(BenchmarkPreset::Standard);
        }
        if args.partial_grid {
            app.insert_resource(animatrwr::plugins::viewer::PartialGrid);
        }
        app.world_mut()
            .resource_mut::<AnimationViewer>()
            .show_sticks = args.sticks;
        app.add_plugins(LabBenchPlugin);
    }
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use animatrwr::plugins::photographrwr::{
        CapturedPhoto, PhotographrwrPlugin, PreparedPhoto, Selection,
    };
    use bevy::{
        asset::io::{AssetSourceBuilder, memory::MemoryAssetReader},
        camera::{RenderTarget, visibility::RenderLayers},
        render::{RenderApp, render_resource::TextureFormat, renderer::RenderDevice},
    };
    use clap::Parser;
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
        let fullscreen = viewer_window(false, None);
        assert_eq!(
            fullscreen.mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        );
        let sized = viewer_window(false, Some((910, 630)));
        assert_eq!(sized.mode, WindowMode::Windowed);
        assert_eq!(sized.physical_size(), UVec2::new(910, 630));
        assert!(sized.resizable);
        let bench = viewer_window(true, None);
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
        let args = [
            "animatrwr",
            "--render",
            "--model",
            "agent",
            "--output",
            "agent.png",
        ];
        let default = Cli::try_parse_from(args).unwrap().into_request();
        assert_eq!(default.padding, 5.);
        let custom = Cli::try_parse_from(args.into_iter().chain(["--padding", "10"]))
            .unwrap()
            .into_request();
        assert_eq!(custom.padding, 10.);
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
        skeleton_fixture("--sticks", true);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn photographrwr_skeleton_excludes_voxels() {
        skeleton_fixture("--sticks-only", false);
    }

    fn skeleton_fixture(mode: &str, overlay: bool) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pose.png");
        let request = Cli::try_parse_from([
            "animatrwr",
            "--render",
            "--model",
            "blue",
            mode,
            "--joint-markers",
            "--width",
            "256",
            "--height",
            "256",
            "--output",
            path.to_str().unwrap(),
        ])
        .unwrap()
        .into_request();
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
        let request = Cli::try_parse_from([
            "animatrwr",
            "--render",
            "--all-models",
            "--width",
            "64",
            "--height",
            "64",
            "--output",
            output.to_str().unwrap(),
        ])
        .unwrap()
        .into_request();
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
        let request = Cli::try_parse_from([
            "animatrwr",
            "--render",
            "--model",
            "AGENT",
            "--width",
            "640",
            "--height",
            "480",
            // Fractional pixel boundaries exercise partial MSAA coverage.
            "--padding",
            "10.1",
            "--zoom",
            if outlined { "1" } else { "0.75" },
            "--output",
            output.to_str().unwrap(),
        ])
        .unwrap()
        .into_request();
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
