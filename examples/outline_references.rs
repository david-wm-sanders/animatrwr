//! Capture the installed vanilla viewer or compare two sets of RGB references.
//! Run `cargo run --example outline_references -- --help` for options.
#[path = "outline_references/images.rs"]
mod images;

use animatrwr::{
    ViewerPlugin,
    plugins::viewer::{AnimationViewer, ToggleGrid},
};
use bevy::{
    camera::{RenderTarget, visibility::VisibleEntities},
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, RenderApp,
        render_resource::PipelineCache,
        sync_world::RenderEntity,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::WindowResolution,
    winit::WinitSettings,
};
use bevy_voxel_anim::{
    BillboardCapture, BillboardDraw,
    components::SkeletonData,
    prelude::{AnimationPlayer, AnimationSet, VoxelAnimPlugin, VoxelAnimSet, VoxelAnimationAsset},
};
use clap::Parser;
use rwr_catalog::integration::{DiscoveredRwrFiles, configure_rwr_source};
use std::{
    any::TypeId,
    path::PathBuf,
    time::{Duration, Instant},
};

const SIZE: UVec2 = UVec2::new(800, 600);
const SHOTS: [&str; 8] = [
    "grid",
    "agent-front",
    "panda-front",
    "close",
    "distant",
    "oblique",
    "side",
    "crossed",
];

#[path = "../src/cli/graphics.rs"]
mod graphics;

/// Capture eight outline references or compare decoded RGB pixels without a GPU.
#[derive(Parser)]
struct Options {
    #[command(flatten)]
    graphics: graphics::GraphicsArgs,
    /// Optional Running With Rifles installation directory.
    root: Option<PathBuf>,
    /// Capture an image target without opening a window (default).
    #[arg(long, conflicts_with = "windowed")]
    headless: bool,
    /// Use a visible window for the control capture.
    #[arg(long)]
    windowed: bool,
    /// Directory for captures or mismatch evidence. Existing images are never replaced.
    #[arg(long, default_value = "target/outline-references")]
    output: PathBuf,
    /// Compare two capture directories or two individual RGB PNGs.
    #[arg(long, num_args = 2, value_names = ["CONTROL", "CANDIDATE"],
          conflicts_with_all = ["root","headless","windowed"])]
    compare: Option<Vec<PathBuf>>,
}

#[derive(Resource)]
struct Capture {
    start: Instant,
    output: PathBuf,
    entered: bool,
    pair: Option<[Entity; 2]>,
    shot: usize,
    camera: Option<Entity>,
    ready: bool,
    pending: Option<Entity>,
    previous: Vec<u8>,
}

fn main() -> AppExit {
    match run(Options::parse()) {
        Ok(()) => AppExit::Success,
        Err(error) => {
            eprintln!("Outline references failed: {error}");
            AppExit::error()
        }
    }
}

fn run(options: Options) -> images::Result<()> {
    if let Some(paths) = options.compare {
        return images::compare(&paths[0], &paths[1], &options.output);
    }
    let mut app = App::new();
    let preferences = options
        .graphics
        .resolve(bevy_voxel_anim::VoxelFallback::RequireRequested)?;
    eprintln!(
        "Graphics {:?} resolved to {}",
        options.graphics.labels(),
        preferences.path()
    );
    app.insert_resource(preferences);
    configure_rwr_source(&mut app, options.root.as_deref());
    if !app.world().contains_resource::<DiscoveredRwrFiles>() {
        return Err("RWR installation required".into());
    }
    for name in SHOTS {
        let path = options.output.join(format!("{name}.png"));
        if path.try_exists()? {
            return Err(
                format!("{} already exists. Choose a fresh --output", path.display()).into(),
            );
        }
    }
    if options.windowed {
        eprintln!("Capturing window, 800x600, 4x MSAA");
        app.add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: WindowResolution::new(SIZE.x, SIZE.y)
                        .with_scale_factor_override(1.),
                    resizable: false,
                    ..default()
                }),
                ..default()
            }),
            VoxelAnimPlugin,
            ViewerPlugin,
        ))
        .insert_resource(WinitSettings::continuous());
    } else {
        eprintln!("Capturing image target, 800x600, 4x MSAA");
        ViewerPlugin::install_offscreen(&mut app, SIZE, default());
    }
    app.insert_resource(AnimationViewer {
        show_ui: false,
        show_sticks: false,
    })
    .insert_resource(Capture {
        start: Instant::now(),
        output: options.output.clone(),
        entered: false,
        pair: None,
        shot: 0,
        camera: None,
        ready: false,
        pending: None,
        previous: Vec::new(),
    })
    .add_systems(Update, enter_grid.before(VoxelAnimSet::Controls))
    .add_systems(
        Update,
        configure_scene
            .after(VoxelAnimSet::Controls)
            .before(VoxelAnimSet::Animate),
    )
    .add_systems(Last, request);
    app.sub_app_mut(RenderApp)
        .add_systems(ExtractSchedule, observe_draws);
    if !app.run().is_success() {
        return Err("capture aborted".into());
    }
    // Closing a window early can return success from the runner.
    for name in SHOTS {
        images::read(&options.output.join(format!("{name}.png")))?;
    }
    Ok(())
}

fn enter_grid(
    mut state: ResMut<Capture>,
    mut grid: MessageWriter<ToggleGrid>,
    mut players: Query<
        (&mut AnimationPlayer, &AnimationSet),
        Without<animatrwr::plugins::viewer::DemoCharacter>,
    >,
    animations: Res<Assets<VoxelAnimationAsset>>,
) {
    if state.entered {
        return;
    }
    let Ok((mut player, set)) = players.single_mut() else {
        return;
    };
    if animations
        .get(&set.0)
        .is_some_and(|data| data.name_to_index.contains_key("running"))
    {
        player.clip_name = "running".into();
        player.time = 0.1;
        player.playing = false;
        grid.write(ToggleGrid);
        state.entered = true;
    }
}

type SceneCamera = (With<Camera3d>, Without<AnimationPlayer>);

fn configure_scene(
    mut state: ResMut<Capture>,
    files: Res<DiscoveredRwrFiles>,
    mut characters: Query<(Entity, &mut Transform, &mut Visibility), With<AnimationPlayer>>,
    mut cameras: Query<(Entity, &mut Transform, &mut Msaa), SceneCamera>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.entered || state.pending.is_some() || characters.iter().count() < 2 {
        return;
    }
    let Some(&name) = SHOTS.get(state.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    // Catalogue order is row-major. Resolve names once before moving any roots.
    let pair = if let Some(pair) = state.pair {
        pair
    } else {
        let mut grid: Vec<_> = characters
            .iter()
            .map(|(id, t, _)| (t.translation, id))
            .collect();
        if grid.len() != files.models().len() {
            eprintln!("A complete vanilla catalogue is required");
            exit.write(AppExit::error());
            return;
        }
        grid.sort_by(|(a, _), (b, _)| a.z.total_cmp(&b.z).then(a.x.total_cmp(&b.x)));
        let [Some(agent), Some(panda)] = ["soldier_agent_female", "costume_panda"].map(|model| {
            files
                .models()
                .iter()
                .position(|p| p.file_stem().is_some_and(|s| s == model))
                .map(|i| grid[i].1)
        }) else {
            eprintln!("Missing soldier_agent_female or costume_panda reference model");
            exit.write(AppExit::error());
            return;
        };
        state.pair = Some([agent, panda]);
        [agent, panda]
    };
    if state.camera.is_none() && name != "grid" {
        for (id, mut transform, mut visibility) in &mut characters {
            let agent = id == pair[0];
            let both = name.ends_with("-front");
            *visibility = if agent || (both && id == pair[1]) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if agent || id == pair[1] {
                let near = agent == (name == "agent-front");
                transform.translation = if both {
                    Vec3::new(
                        if agent { -6. } else { 6. },
                        0.,
                        if near { 14. } else { -14. },
                    )
                } else {
                    Vec3::ZERO
                };
            }
        }
    }
    let (target, offset) = match name {
        "grid" => (Vec3::new(0., 25., 32.5), Vec3::new(30., 9., 146.)),
        "distant" => (Vec3::Y * 26., Vec3::Z * 215.),
        "oblique" => (Vec3::Y * 26., Vec3::new(57., 30., 58.)),
        "crossed" => (Vec3::Y * 26., Vec3::new(-72., 0., 40.)),
        "side" => (Vec3::Y * 26., Vec3::new(84., 0., 7.)),
        "close" => (Vec3::Y * 26., Vec3::Z * 82.),
        _ => (Vec3::Y * 26., Vec3::Z * 106.),
    };
    let Ok((camera, mut transform, mut msaa)) = cameras.single_mut() else {
        eprintln!("Expected one viewer camera");
        exit.write(AppExit::error());
        return;
    };
    msaa.set_if_neq(Msaa::Sample4);
    *transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    state.camera = Some(camera);
}

// The renderer acknowledges one billboard per camera per frame. Keep the pose
// fixed and check every visible child, including indirect group followers.
#[derive(Default)]
struct DrawCheck {
    shot: Option<usize>,
    visible: Vec<Entity>,
    confirmed: usize,
}

fn observe_draws(
    mut main: ResMut<MainWorld>,
    mut commands: Commands,
    pipelines: Res<PipelineCache>,
    captures: Query<&BillboardCapture>,
    mut check: Local<DrawCheck>,
) {
    let state = main.resource::<Capture>();
    let Some(camera) = state.camera else { return };
    if state.pending.is_some() {
        return;
    }
    let (Some(render), Some(visible)) = (
        main.get::<RenderEntity>(camera),
        main.get::<VisibleEntities>(camera),
    ) else {
        return;
    };
    let render = render.id();
    let mut draws = visible.get(TypeId::of::<BillboardDraw>()).to_vec();
    draws.sort_unstable();
    if check.shot != Some(state.shot) || check.visible != draws {
        check.shot = Some(state.shot);
        check.visible = draws;
        check.confirmed = 0;
    } else if let Some(&entity) = check.visible.get(check.confirmed)
        && captures
            .get(render)
            .is_ok_and(|capture| capture.submitted(entity))
    {
        check.confirmed += 1;
    }
    if let Some(&entity) = check.visible.get(check.confirmed) {
        commands
            .entity(render)
            .insert(BillboardCapture::new(entity));
    }
    let expected = match SHOTS[state.shot] {
        "grid" => check.visible.len() > 1,
        "agent-front" | "panda-front" => check.visible.len() == 2,
        _ => check.visible.len() == 1,
    };
    // This extraction still renders a complete frame before Last can request readback.
    main.resource_mut::<Capture>().ready = expected
        && check.confirmed == check.visible.len()
        && pipelines.waiting_pipelines().next().is_none();
}

fn request(
    mut state: ResMut<Capture>,
    cameras: Query<(&Camera, &RenderTarget)>,
    poses: Query<(&AnimationPlayer, Option<&SkeletonData>)>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if state.start.elapsed() > Duration::from_secs(90) {
        eprintln!(
            "Timed out waiting for the catalogue, draws or readback at shot {}",
            state.shot
        );
        exit.write(AppExit::error());
        return;
    }
    if !state.ready || state.pending.is_some() {
        return;
    }
    let Some((camera, target)) = state.camera.and_then(|id| cameras.get(id).ok()) else {
        return;
    };
    if camera.physical_viewport_size() != Some(SIZE)
        || poses.iter().any(|(player, pose)| {
            player.playing
                || player.clip_name != "running"
                || player.time.to_bits() != 0.1_f32.to_bits()
                || pose.is_none_or(|pose| pose.particle_positions.is_empty())
        })
    {
        eprintln!("Unexpected camera size or pose at {}", SHOTS[state.shot]);
        exit.write(AppExit::error());
        return;
    }
    let shot = match target {
        RenderTarget::Image(image) => Screenshot::image(image.handle.clone()),
        RenderTarget::Window(_) => Screenshot::primary_window(),
        _ => {
            exit.write(AppExit::error());
            return;
        }
    };
    state.pending = Some(commands.spawn(shot).observe(save).id());
}

fn save(
    event: On<ScreenshotCaptured>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    if state.pending != Some(event.entity) {
        eprintln!("Stale screenshot for shot {}", state.shot);
        exit.write(AppExit::error());
        return;
    }
    let path = state.output.join(format!("{}.png", SHOTS[state.shot]));
    let result = images::capture(&event.image, &path, &state.previous);
    match result {
        Ok(rgb) => {
            eprintln!("Saved {}", path.display());
            state.previous = rgb;
            state.shot += 1;
            state.pending = None;
            state.camera = None;
            state.ready = false;
        }
        Err(error) => {
            eprintln!("Cannot save {}: {error}", path.display());
            exit.write(AppExit::error());
        }
    }
}
