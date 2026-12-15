//! Capture fixed views of the installed vanilla catalogue using the real viewer.
//! Run with `cargo run --example outline_references --features bevy/dynamic_linking`.
use animatrwr::{
    ViewerPlugin,
    plugins::viewer::{AnimationViewer, ToggleGrid},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::WindowResolution,
    winit::WinitSettings,
};
use bevy_voxel_anim::prelude::{
    AnimationPlayer, AnimationSet, VoxelAnimPlugin, VoxelAnimSet, VoxelAnimationAsset,
};
use rwr_catalog::integration::{DiscoveredRwrFiles, configure_rwr_source};
use std::{fs, path::Path};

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

#[derive(Resource, Default)]
struct Capture {
    entered: bool,
    pair: Option<[Entity; 2]>,
    shot: usize,
    frames: usize,
    saving: bool,
}

fn main() -> AppExit {
    let mut app = App::new();
    let root = std::env::args_os().nth(1);
    configure_rwr_source(&mut app, root.as_deref().map(Path::new));
    if !app.world().contains_resource::<DiscoveredRwrFiles>() {
        eprintln!("RWR installation required");
        return AppExit::error();
    }
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                resolution: WindowResolution::new(800, 600).with_scale_factor_override(1.),
                resizable: false,
                ..default()
            }),
            ..default()
        }),
        VoxelAnimPlugin,
        ViewerPlugin::default(),
    ))
    .insert_resource(AnimationViewer {
        show_ui: false,
        show_sticks: false,
    })
    .insert_resource(WinitSettings::continuous())
    .init_resource::<Capture>()
    .add_systems(Update, enter_grid.before(VoxelAnimSet::Controls))
    .add_systems(
        Update,
        capture
            .after(VoxelAnimSet::Controls)
            .before(VoxelAnimSet::Animate),
    )
    .run()
}

fn enter_grid(
    mut state: ResMut<Capture>,
    mut grid: MessageWriter<ToggleGrid>,
    mut players: Query<(&mut AnimationPlayer, &AnimationSet)>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    time: Res<Time<Real>>,
) {
    assert!(
        time.elapsed_secs() < 90.,
        "Timed out waiting for catalogue or GPU capture"
    );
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

fn capture(
    mut state: ResMut<Capture>,
    files: Res<DiscoveredRwrFiles>,
    mut characters: Query<(Entity, &mut Transform, &mut Visibility), With<AnimationPlayer>>,
    mut cameras: Query<(&mut Transform, &mut Msaa), SceneCamera>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.entered || state.saving || characters.iter().count() < 2 {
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
    if state.frames == 0 && name != "grid" {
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
    let Ok((mut transform, mut msaa)) = cameras.single_mut() else {
        eprintln!("Expected one viewer camera");
        exit.write(AppExit::error());
        return;
    };
    msaa.set_if_neq(Msaa::Sample4);
    *transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    state.frames += 1;
    if state.frames == if state.shot == 0 { 120 } else { 15 } {
        state.saving = true;
        commands.spawn(Screenshot::primary_window()).observe(save);
    }
}

#[expect(
    clippy::print_stdout,
    reason = "Report the path of each saved reference"
)]
fn save(
    event: On<ScreenshotCaptured>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let path = Path::new("target/outline-references").join(format!("{}.png", SHOTS[state.shot]));
    if let Err(error) = save_png(&event.image, &path) {
        eprintln!("Cannot save {}: {error}", path.display());
        exit.write(AppExit::error());
        return;
    }
    println!("Saved {}", path.display());
    state.shot += 1;
    state.frames = 0;
    state.saving = false;
}

fn save_png(image: &Image, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let image = image.clone().try_into_dynamic()?.to_rgb8();
    if image.dimensions() != (800, 600) {
        return Err("Expected an 800 by 600 screenshot".into());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut encoder = png::Encoder::new(fs::File::create(path)?, 800, 600);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(image.as_raw())?;
    writer.finish()?;
    Ok(())
}
