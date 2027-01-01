//! A headless, deterministic 4× MSAA comparison. See README.md for the complete matrix.
mod fixture;
mod metrics;

use animatrwr::{
    ViewerPlugin,
    plugins::viewer::{AnimationViewer, ToggleGrid},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{render_resource::TextureFormat, view::NoIndirectDrawing},
    window::ExitCondition,
    winit::WinitPlugin,
};
use bevy_voxel_anim::{
    VoxelFallback, VoxelPath, VoxelRenderPreferences, diagnostics::VisibilityProbe, prelude::*,
};
use clap::{Parser, ValueEnum};
use rwr_catalog::integration::{CatalogLoading, LoadedCatalog, try_configure_rwr_source};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const WARMUP: u32 = 40;

#[derive(Resource, Parser)]
struct Options {
    #[arg(value_enum)]
    scene: Scene,
    #[arg(value_enum)]
    size: Size,
    /// Fresh directory for this scene.
    output: PathBuf,
    /// Replay compacted indirect commands against unfiltered posed billboards.
    #[arg(long)]
    redraw: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Size {
    Small,
    Large,
}
impl Size {
    fn pixels(self) -> UVec2 {
        match self {
            Self::Small => UVec2::new(800, 600),
            Self::Large => UVec2::new(1920, 1080),
        }
    }
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq)]
enum Scene {
    Near,
    Far,
    Full,
    Partial,
    Controls,
}

impl Scene {
    fn count(self, grid: usize) -> usize {
        match self {
            Self::Full | Self::Partial => grid,
            Self::Controls => 2,
            _ => 1,
        }
    }
    fn tile(self) -> u32 {
        match self {
            Self::Full => 8,
            Self::Partial => 16,
            _ => 64,
        }
    }
    fn offset(self) -> Vec3 {
        let grid = Vec3::new(0.65, 0.8, 0.65);
        match self {
            Self::Full => grid * 1933.75,
            Self::Partial => grid * (1933.75 * 0.3),
            Self::Near => Vec3::Z * 82.,
            Self::Far => Vec3::Z * 215.,
            Self::Controls => Vec3::Z * 106.,
        }
    }
    fn pose(self, i: u16, redraw: bool) -> Option<(String, f32, f32)> {
        if self == Self::Controls {
            if !redraw && i >= 4 {
                return None;
            }
            let label =
                ["isolated", "hidden", "tied", "front", "empty", "restored"].get(usize::from(i))?;
            return Some(((*label).to_owned(), 0., 0.));
        }
        match i {
            0..=1 => Some((format!("pause{i}"), 0., 0.)),
            2..=13 => Some((format!("play{:02}", i - 1), f32::from(i - 1) / 30., 0.)),
            14..=25 => Some((
                format!("orbit{:02}", i - 13),
                12. / 30.,
                f32::from(i - 13) * 1.5,
            )),
            _ => None,
        }
    }
}

#[derive(Resource, Default)]
struct Run {
    ready: bool,
    models: usize,
    points: usize,
    wait: u32,
    tick: u16,
    other: Option<Entity>,
    pending: Option<String>,
}

fn setup(
    mut cmd: Commands,
    mut images: ResMut<Assets<Image>>,
    cam: Single<Entity, With<Camera3d>>,
    opts: Res<Options>,
) {
    let size = opts.size.pixels();
    let target = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let mut camera = cmd.entity(*cam);
    camera.insert((RenderTarget::Image(target.into()), Msaa::Sample4));
    if opts.redraw {
        camera.remove::<NoIndirectDrawing>();
    } else {
        camera.insert(NoIndirectDrawing);
    }
}

fn init(
    mut cmd: Commands,
    mut state: ResMut<Run>,
    opts: Res<Options>,
    (loading, catalog): (Res<CatalogLoading>, Res<LoadedCatalog>),
    (models, clips): (
        Res<Assets<VoxelModelAsset>>,
        Res<Assets<VoxelAnimationAsset>>,
    ),
    mut players: Query<(&VoxelModelRef, &AnimationSet, &mut AnimationPlayer)>,
    mut grid: MessageWriter<ToggleGrid>,
) -> Result {
    if state.ready || !loading.finished {
        return Ok(());
    }
    let Ok((model, set, mut player)) = players.single_mut() else {
        return Ok(());
    };
    let Some((name, _)) = catalog.models.iter().find(|(_, h)| h == &model.0) else {
        return Err("missing vanilla model".into());
    };
    state.models = catalog.models.len();
    state.points = fixture::record(&opts.output.join("fixture.tsv"), &catalog, &models, &clips)?;
    if name != "soldier_agent_female" || models.get(&model.0).map(|m| m.point_count) != Some(2009) {
        return Err("the reference requires soldier_agent_female with 2,009 voxels".into());
    }
    player.playing = false;
    player.time = 0.35;
    "running".clone_into(&mut player.clip_name);
    match opts.scene {
        Scene::Full | Scene::Partial => {
            grid.write(ToggleGrid);
        }
        Scene::Controls => {
            state.other = Some(spawn_voxel_character_with_playback(
                &mut cmd,
                model.0.clone(),
                set.0.clone(),
                Transform::from_xyz(0., 0., -26.),
                player.clone(),
            ));
        }
        Scene::Near | Scene::Far => {}
    }
    state.ready = true;
    Ok(())
}

fn control_position(tick: u16, rear: bool) -> Vec3 {
    match (tick, rear) {
        (0, false) | (3 | 5, true) | (4, _) => Vec3::X * 500.,
        (2, _) | (_, false) => Vec3::ZERO,
        (_, true) => -Vec3::Z * 26.,
    }
}

fn frame(
    mut probe: ResMut<VisibilityProbe>,
    mut state: ResMut<Run>,
    opts: Res<Options>,
    mut players: Query<
        (Entity, &AnimationSet, &mut AnimationPlayer, &mut Transform),
        Without<Camera3d>,
    >,
    assets: Res<Assets<VoxelAnimationAsset>>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let scene = opts.scene;
    if !state.ready || players.iter().len() != scene.count(state.models) {
        return Ok(());
    }
    if let Some(label) = &state.pending {
        let Some(result) = probe.frame() else {
            return Ok(());
        };
        let expected = match scene {
            Scene::Partial => {
                assert!((2..state.models).contains(&result.draws.len()));
                result.draws.len()
            }
            Scene::Controls if state.tick == 4 => 0,
            Scene::Controls if matches!(state.tick, 0 | 3 | 5) => 1,
            _ => scene.count(state.models),
        };
        assert_eq!(result.draws.len(), expected);
        if scene == Scene::Full {
            assert_eq!(
                result.draws.iter().map(|d| d.points).sum::<u32>() as usize,
                state.points
            );
        }
        assert_eq!(result.redraw.is_some(), opts.redraw);
        metrics::save(
            &opts.output,
            label,
            result,
            scene == Scene::Controls || state.tick < 2,
        )?;
        state.pending = None;
        state.tick += 1;
    }
    let Some((label, dt, angle)) = scene.pose(state.tick, opts.redraw) else {
        exit.write(AppExit::Success);
        return Ok(());
    };
    for (id, set, mut player, mut pose) in &mut players {
        let lib = assets.get(&set.0).ok_or("missing animation library")?;
        let clip = &lib.clips[*lib
            .name_to_index
            .get("running")
            .ok_or("missing running clip")?];
        "running".clone_into(&mut player.clip_name);
        player.playing = false;
        player.time = (0.35 + dt * clip.speed).rem_euclid(clip.end_time);
        if scene == Scene::Controls {
            pose.translation = control_position(state.tick, Some(id) == state.other);
        }
    }
    let centre = Vec3::Y * 27.5;
    **camera = Transform::from_translation(
        centre + Quat::from_rotation_y(angle.to_radians()) * scene.offset(),
    )
    .looking_at(centre, Vec3::Y);
    if state.wait < WARMUP {
        state.wait += 1;
        return Ok(());
    }
    if label == "empty" {
        probe.capture_empty();
    } else {
        probe.capture();
    }
    state.pending = Some(label);
    Ok(())
}

fn main() -> Result<AppExit> {
    let opts = Options::parse();
    std::fs::create_dir(&opts.output)?;
    let mut app = App::new();
    let root = std::env::var_os("RWR_DIR").map(PathBuf::from);
    try_configure_rwr_source(&mut app, root.as_deref())?;
    let start = Instant::now();
    let probe = VisibilityProbe::new(opts.size.pixels(), opts.scene.tile());
    app.insert_resource(VoxelRenderPreferences::new(
        VoxelPath::ComputeDirect,
        VoxelFallback::RequireRequested,
    ))
    .insert_resource(if opts.redraw {
        probe.with_redraw()
    } else {
        probe
    })
    .insert_resource(opts)
    .init_resource::<Run>()
    .add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(12)),
        VoxelAnimPlugin,
        ViewerPlugin,
    ))
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_secs_f64(1. / 30.),
    ))
    .insert_resource(AnimationViewer {
        show_ui: false,
        show_sticks: false,
    })
    .add_systems(PostStartup, setup)
    .add_systems(
        Update,
        (
            init.before(VoxelAnimSet::Controls),
            frame
                .after(VoxelAnimSet::Controls)
                .before(VoxelAnimSet::Animate),
        ),
    )
    .add_systems(Last, move || {
        assert!(start.elapsed() < Duration::from_secs(90), "audit timeout");
    });
    Ok(app.run())
}
