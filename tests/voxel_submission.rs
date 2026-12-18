//! Compare the same paused LAB BENCH view with and without indirect drawing.
//! Enable bevy_voxel_anim/experimental-multi-draw and check the render trace
//! for submission and centre reuse. Unsupported adapters exercise fallback.
use animatrwr::{
    ViewerPlugin,
    plugins::viewer::{AnimationViewer, ToggleGrid},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::{
            NoIndirectDrawing,
            screenshot::{Screenshot, ScreenshotCaptured},
        },
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use bevy_voxel_anim::{VoxelAnimPlugin, VoxelAnimSet, components::AnimationPlayer};
use rwr_catalog::integration::{CatalogLoading, LoadedCatalog, try_configure_rwr_source};
use std::time::{Duration, Instant};

#[derive(Resource)]
struct Comparison {
    image: Handle<Image>,
    entered: bool,
    shot: usize,
    wait: Option<u8>,
    reference: Option<Vec<u8>>,
    previous: Option<Vec<u8>>,
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<Camera3d>>,
) {
    let image = images.add(Image::new_target_texture(
        800,
        600,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands
        .entity(*camera)
        .insert((RenderTarget::Image(image.clone().into()), NoIndirectDrawing));
    commands.insert_resource(Comparison {
        image,
        entered: false,
        shot: 0,
        wait: Some(30),
        reference: None,
        previous: None,
    });
}

fn enter(
    mut state: ResMut<Comparison>,
    loading: Res<CatalogLoading>,
    mut players: Query<&mut AnimationPlayer>,
    mut grid: MessageWriter<ToggleGrid>,
) {
    if state.entered || !loading.finished {
        return;
    }
    if let Ok(mut player) = players.single_mut() {
        player.playing = false;
        player.clip_name = "running".into();
        player.time = 0.35;
        grid.write(ToggleGrid);
        state.entered = true;
    }
}

fn capture(
    mut commands: Commands,
    mut state: ResMut<Comparison>,
    catalog: Res<LoadedCatalog>,
    status: Res<bevy_voxel_anim::VoxelRenderStatus>,
    players: Query<&AnimationPlayer>,
    camera: Single<(Entity, &mut Transform), With<Camera3d>>,
) {
    let Some(wait) = state.wait else { return };
    if !state.entered || players.iter().len() < 2 {
        return;
    }
    assert_eq!(players.iter().len(), catalog.models.len());
    assert!(players.iter().all(|p| !p.playing));
    let (id, mut transform) = camera.into_inner();
    let target = Vec3::Y * 27.5;
    let offset = match state.shot / 2 {
        0 => Vec3::new(1250., 1550., 1250.),
        1 => Vec3::new(1060., 1550., 1410.),
        _ => Vec3::new(240., 315., 240.),
    };
    *transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    if wait == 8 {
        if state.shot.is_multiple_of(2) {
            commands.entity(id).insert(NoIndirectDrawing);
        } else {
            commands.entity(id).remove::<NoIndirectDrawing>();
        }
    }
    state.wait = wait.checked_sub(1);
    if wait == 0 {
        let report = status.view(id);
        assert!(
            report.is_some_and(|r| r.expected > 0
                && r.submitted() == r.expected
                && r.active() == r.available
                && (!state.shot.is_multiple_of(2) || r.indirect == 0)),
            "unexpected grid submission {report:?}"
        );
        info!("Grid comparison shot {} {report:?}", state.shot);
        commands
            .spawn(Screenshot::image(state.image.clone()))
            .observe(compare);
    }
}

fn compare(
    event: On<ScreenshotCaptured>,
    mut state: ResMut<Comparison>,
    mut exit: MessageWriter<AppExit>,
) {
    let pixels = event.image.data.as_deref().unwrap_or_default();
    assert_eq!(pixels.len(), 800 * 600 * 4);
    if let Some(reference) = state.reference.take() {
        assert!(pixels == reference, "Image mismatch on shot {}", state.shot);
        state.previous = Some(reference);
    } else {
        assert!(pixels.chunks_exact(4).any(|p| p != &pixels[..4]));
        assert!(
            state.previous.as_deref() != Some(pixels),
            "Camera did not move"
        );
        state.reference = Some(pixels.to_vec());
    }
    state.shot += 1;
    if state.shot == 6 {
        exit.write(AppExit::Success);
    } else {
        state.wait = Some(8);
    }
}

#[test]
#[ignore = "requires a graphics adapter and installed vanilla catalogue"]
fn paused_grid_matches_direct_draws_after_camera_motion_and_culling() {
    let mut app = App::new();
    app.insert_resource(bevy_voxel_anim::VoxelRenderPreferences::new(
        bevy_voxel_anim::VoxelPath::ComputeIndirect,
        bevy_voxel_anim::VoxelFallback::Allow,
    ));
    let root = std::env::var_os("RWR_DIR").map(std::path::PathBuf::from);
    try_configure_rwr_source(&mut app, root.as_deref()).unwrap();
    let start = Instant::now();
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)),
        VoxelAnimPlugin,
        ViewerPlugin,
    ))
    .insert_resource(AnimationViewer {
        show_ui: false,
        show_sticks: false,
    })
    .add_systems(PostStartup, setup)
    .add_systems(
        Update,
        (
            enter.before(VoxelAnimSet::Controls),
            capture.after(VoxelAnimSet::Animate),
        ),
    )
    .add_systems(Last, move || {
        assert!(start.elapsed() < Duration::from_mins(1));
    });
    assert_eq!(app.run(), AppExit::Success);
}
