//! Exercise the viewer camera and UI together on a real image target.
use crate::plugins::{
    viewer::{DemoCharacter, ViewerPlugin, benchmark::BenchmarkProgress, camera::ViewerCamera, ui},
    windowless,
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    winit::WinitPlugin,
};
use bevy_voxel_anim::components::SkeletonData;
use std::time::{Duration, Instant};

pub(in crate::plugins::viewer) fn install(
    app: &mut App,
    size: UVec2,
    runner: ScheduleRunnerPlugin,
) {
    windowless::install(app, runner);
    app.add_plugins(ViewerPlugin).add_systems(
        PostStartup,
        move |mut target: Single<&mut RenderTarget, With<ViewerCamera>>,
              mut images: ResMut<Assets<Image>>| {
            let image =
                Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
            **target = RenderTarget::Image(images.add(image).into());
        },
    );
}

const SIZE: UVec2 = UVec2::new(800, 600);

#[test]
#[ignore = "requires a graphics adapter"]
fn windowless_viewer_renders_character_and_hud() {
    let mut app = App::new();
    install(&mut app, SIZE, ScheduleRunnerPlugin::default());
    assert!(!app.is_plugin_added::<WinitPlugin>());
    let start = Instant::now();
    app.add_systems(Last, move |world: &mut World| {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "viewer capture timed out"
        );
        assert_eq!(super::count::<Window>(world), 0);
        let Ok(pose) = world
            .query_filtered::<&SkeletonData, With<DemoCharacter>>()
            .single(world)
        else {
            return;
        };
        if pose.particle_positions.is_empty() || super::count::<Screenshot>(world) != 0 {
            return;
        }

        // The clip and the translations that populate its HUD row load independently.
        if !world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.contains("dancing, flossing"))
        {
            return;
        }
        let shot = viewer_shot(world);
        world.spawn(shot).observe(check_pixels);
    });
    assert_eq!(app.run(), AppExit::Success);
}

fn viewer_shot(world: &mut World) -> Screenshot {
    assert_eq!(super::count::<Camera3d>(world), 1);
    let (camera, target, msaa) = world
        .query_filtered::<
            (&Camera, &RenderTarget, &Msaa),
            (With<ViewerCamera>, With<IsDefaultUiCamera>),
        >()
        .single(world)
        .unwrap();
    assert_eq!(camera.physical_viewport_size(), Some(SIZE));
    assert_eq!(camera.logical_viewport_size(), Some(SIZE.as_vec2()));
    assert_eq!(camera.target_scaling_factor(), Some(1.));
    assert_eq!(*msaa, Msaa::Sample4);
    let shot = Screenshot::image(target.as_image().unwrap().clone());
    let panel = world
        .query_filtered::<&Node, With<ui::Status>>()
        .single(world)
        .unwrap();
    assert_eq!(panel.max_width, px(494));
    let tools = world
        .query_filtered::<&ComputedNode, With<ui::ToolPanel>>()
        .single(world)
        .unwrap();
    assert_eq!(tools.size(), SIZE.as_vec2());
    shot
}

fn check_pixels(event: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>) {
    let image = &event.image;
    assert_eq!(image.size(), SIZE);
    let data = image.data.as_deref().unwrap();
    let (pixels, tail) = data.as_chunks::<4>();
    assert!(tail.is_empty());
    assert_eq!(pixels.len(), 800 * 600);

    // The character, status text and bottom-left stats occupy disjoint regions.
    // Retry after readback if a pipeline or font was still loading.
    let bright = |x: std::ops::Range<usize>, y: std::ops::Range<usize>| {
        y.flat_map(|row| &pixels[row * 800 + x.start..row * 800 + x.end])
            .filter(|pixel| pixel[..3].iter().any(|&channel| channel > 160))
            .count()
    };
    if bright(300..500, 150..450) > 500
        && bright(12..300, 12..90) > 100
        && bright(12..300, 565..600) > 100
    {
        if let Some(path) = std::env::var_os("ANIMATRWR_VIEWER_TEST_PNG") {
            crate::plugins::photographrwr::output::save(
                std::path::Path::new(&path),
                false,
                SIZE.x,
                SIZE.y,
                &mut data.to_vec(),
            )
            .unwrap();
        }
        exit.write(AppExit::Success);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn windowless_progress_uses_the_space_reserved_for_tools() {
    let mut app = App::new();
    install(&mut app, SIZE, ScheduleRunnerPlugin::default());
    let start = Instant::now();
    app.init_resource::<BenchmarkProgress>().add_systems(
        Last,
        move |panels: Query<&Node, With<ui::Status>>,
              tools: Query<&ui::ToolPanel>,
              mut exit: MessageWriter<AppExit>| {
            assert!(start.elapsed() < Duration::from_secs(30));
            assert!(tools.is_empty());
            if panels
                .single()
                .is_ok_and(|panel| panel.max_width == px(776))
            {
                exit.write(AppExit::Success);
            }
        },
    );
    assert_eq!(app.run(), AppExit::Success);
}
