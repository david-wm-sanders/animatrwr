//! Exercise the viewer camera and UI together on a real image target.
mod colour;

use crate::plugins::viewer::{
    DemoCharacter, ViewerLanguage, ViewerPlugin,
    benchmark::{BenchmarkProgress, Phase},
    camera::ViewerCamera,
    i18n::{Hud, Languages, Locale},
    photo::Notice,
    ui,
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
    winit::WinitPlugin,
};
use bevy_voxel_anim::{
    components::SkeletonData,
    prelude::{AnimationPlayer, VoxelAnimSet},
};
use std::time::{Duration, Instant};

const SIZE: UVec2 = UVec2::new(800, 600);

#[test]
#[ignore = "requires a graphics adapter"]
fn windowless_viewer_renders_character_and_hud() {
    let mut app = App::new();
    ViewerPlugin::install_offscreen(&mut app, SIZE, ScheduleRunnerPlugin::default());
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
    let shot = camera_shot(world);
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

fn camera_shot(world: &mut World) -> Screenshot {
    camera_shot_at(world, SIZE)
}

fn camera_shot_at(world: &mut World, size: UVec2) -> Screenshot {
    assert_eq!(super::count::<Camera3d>(world), 1);
    let (camera, target, msaa) = world
        .query_filtered::<
            (&Camera, &RenderTarget, &Msaa),
            (With<ViewerCamera>, With<IsDefaultUiCamera>),
        >()
        .single(world)
        .unwrap();
    assert_eq!(camera.physical_viewport_size(), Some(size));
    assert_eq!(camera.logical_viewport_size(), Some(size.as_vec2()));
    assert_eq!(camera.target_scaling_factor(), Some(1.));
    assert_eq!(*msaa, Msaa::Sample4);
    Screenshot::image(target.as_image().unwrap().clone())
}

fn check_pixels(event: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>) {
    if !viewer_visible(&event.image) {
        return;
    }
    if let Some(path) = std::env::var_os("ANIMATRWR_VIEWER_TEST_PNG") {
        crate::plugins::photographrwr::output::save(
            std::path::Path::new(&path),
            false,
            SIZE.x,
            SIZE.y,
            &mut event.image.data.clone().unwrap(),
        )
        .unwrap();
    }
    exit.write(AppExit::Success);
}

fn viewer_visible(image: &Image) -> bool {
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
    bright(300..500, 150..450) > 500
        && bright(12..300, 12..90) > 100
        && bright(12..300, 565..600) > 100
}

#[test]
#[ignore = "requires a graphics adapter"]
fn hud_reference_english() {
    hud_reference(Locale::EnGb);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn hud_reference_expanded() {
    hud_reference(Locale::EnXa);
}

// Use the embedded character so the two locales can be checked without an installation.
fn hud_reference(language: Locale) {
    let mut app = App::new();
    app.insert_resource(language.to_string().parse::<ViewerLanguage>().unwrap())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 60.,
        )))
        .insert_resource(BenchmarkProgress {
            phase: Phase::SingleWarmup,
            current: 20,
            total: 30,
            ..default()
        });
    ViewerPlugin::install_offscreen(&mut app, SIZE, default());
    app.add_systems(
        Update,
        (|mut players: Query<&mut AnimationPlayer, With<DemoCharacter>>| {
            if let Ok(mut player) = players.single_mut() {
                player.time = 0.1;
                player.playing = false;
            }
        })
        .before(VoxelAnimSet::Animate),
    );
    let start = Instant::now();
    app.add_systems(Last, move |world: &mut World| {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{language} HUD timed out"
        );
        assert_eq!(super::count::<Window>(world), 0);
        assert!(!world.contains_resource::<Notice>());
        if super::count::<Screenshot>(world) != 0
            || super::count::<SkeletonData>(world) != 1
            || world.resource::<Languages>().locale() != language
        {
            return;
        }
        let mut labels = world.query::<&Text>();
        let phase = world.resource::<Hud>().msg_benchmark_phase_single_warmup();
        if ![
            phase.as_str(),
            "[20/30]",
            "dancing, flossing",
            "60.0",
            "16.67",
        ]
        .iter()
        .all(|part| labels.iter(world).any(|text| text.contains(*part)))
        {
            return;
        }
        let shot = camera_shot(world);
        world.spawn(shot).observe(check_hud);
    });
    app.init_resource::<PreviousHud>();
    assert_eq!(app.run(), AppExit::Success);
}

#[derive(Resource, Default)]
struct PreviousHud(Vec<u8>);

fn check_hud(
    event: On<ScreenshotCaptured>,
    languages: Res<Languages>,
    mut previous: ResMut<PreviousHud>,
    mut exit: MessageWriter<AppExit>,
) {
    if !viewer_visible(&event.image) {
        previous.0.clear();
        return;
    }
    let rgb = event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .to_rgb8()
        .into_raw();
    if previous.0 != rgb {
        previous.0 = rgb;
        return;
    }
    if let Some(output) = std::env::var_os("ANIMATRWR_HUD_OUTPUT") {
        std::fs::create_dir_all(&output).unwrap();
        let language = languages.locale();
        let path = std::path::Path::new(&output).join(format!("hud-{language}.png"));
        let file = std::fs::File::create_new(path).unwrap();
        let mut encoder = png::Encoder::new(file, SIZE.x, SIZE.y);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgb).unwrap();
        writer.finish().unwrap();
    }
    exit.write(AppExit::Success);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn windowless_progress_uses_the_space_reserved_for_tools() {
    let mut app = App::new();
    ViewerPlugin::install_offscreen(&mut app, SIZE, ScheduleRunnerPlugin::default());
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
