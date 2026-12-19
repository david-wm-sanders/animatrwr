//! Compare the same paused LAB BENCH view with and without indirect drawing.
//! The optional visibility probe compares GPU slot masks against the same
//! frame's CPU visibility. Only this diagnostic test reads the masks back.
use animatrwr::{
    ViewerPlugin,
    plugins::viewer::{AnimationViewer, ToggleGrid},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        render_resource::{BufferDescriptor, BufferUsages, MapMode, PollType, TextureFormat},
        renderer::{RenderDevice, RenderQueue},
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

#[cfg(feature = "visibility-probe")]
#[path = "voxel_submission/interactive.rs"]
mod interactive;

#[derive(Component)]
struct ProbeCamera;

type MainCamera = (With<Camera3d>, Without<ProbeCamera>);

#[derive(Resource)]
struct Coverage(std::sync::mpsc::Sender<(u32, Vec<u32>)>);

fn probe_cameras(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    // Look across the origin from one side, then away from the entire grid.
    for (index, z) in [-200., -5000.].into_iter().enumerate() {
        let target = images.add(Image::new_target_texture(
            128,
            128,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
        commands.spawn((
            Camera3d::default(),
            ProbeCamera,
            Camera {
                order: isize::try_from(index).unwrap_or_default() + 1,
                ..default()
            },
            RenderTarget::Image(target.into()),
            Transform::from_xyz(0., 27., z),
        ));
    }
}

// Diagnostic-only blocking readback. No mapping or polling in the plugin.
fn verify_masks(
    masks: Res<bevy_voxel_anim::VoxelVisibilityMasks>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    coverage: Res<Coverage>,
) {
    let Some((buffer, expected, stride)) = masks.comparison() else {
        return;
    };
    let size = size_of_val(expected) as u64;
    let staging = device.create_buffer(&BufferDescriptor {
        label: Some("visibility comparison"),
        size,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    slice.map_async(MapMode::Read, |result| assert!(result.is_ok()));
    assert!(device.poll(PollType::wait_indefinitely()).is_ok());
    let mapped = slice.get_mapped_range();
    assert!(mapped.is_ok());
    let Ok(bytes) = mapped else {
        return;
    };
    let actual: Vec<_> = bytes
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    assert_eq!(actual, expected);
    let mut masks = actual.chunks_exact(stride);
    let Some(union) = masks.next() else {
        return;
    };
    let counts: Vec<_> = masks
        .map(|mask| mask.iter().map(|x| x.count_ones()).sum::<u32>())
        .collect();
    let total: u32 = union.iter().map(|x| x.count_ones()).sum();
    if counts.len() == 3 && total > 1 {
        assert!(coverage.0.send((total, counts)).is_ok());
    }
}

#[derive(Resource)]
struct Frames(std::sync::mpsc::Sender<Vec<u8>>);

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
    path: Res<GridPath>,
) {
    let image = images.add(Image::new_target_texture(
        800,
        600,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands
        .entity(*camera)
        .insert(RenderTarget::Image(image.clone().into()));
    if !path.compact() {
        commands.entity(*camera).insert(NoIndirectDrawing);
    }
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
    (catalog, path): (Res<LoadedCatalog>, Res<GridPath>),
    status: Res<bevy_voxel_anim::VoxelRenderStatus>,
    players: Query<&AnimationPlayer>,
    draws: Query<(&bevy_voxel_anim::BillboardDraw, &ViewVisibility)>,
    camera: Single<(Entity, &mut Transform), MainCamera>,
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
        0 => Vec3::new(240., 315., 240.),
        1 => Vec3::new(1250., 1550., 1250.),
        _ => Vec3::new(1060., 1550., 1410.),
    };
    *transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    if wait == 8 && !path.compact() {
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
                && (path.compact() || !state.shot.is_multiple_of(2) || r.indirect == 0)),
            "unexpected grid submission {report:?}"
        );
        #[cfg(feature = "visibility-probe")]
        if path.compact() {
            assert!(report.is_some_and(|r| r.compacted as usize == r.expected));
        }
        if report.is_some_and(|r| r.available == Some(bevy_voxel_anim::VoxelPath::GpuIndirect)) {
            // The third camera points away from the entire grid. Its counted
            // draw must still be issued, even though no CPU draw could lead it.
            assert!(status.views().iter().any(|r| r.expected == 0
                && r.available == Some(bevy_voxel_anim::VoxelPath::GpuIndirect)
                && r.calls > 0
                && r.submitted() == 0));
        }
        // In this fixture all characters are eligible. Compare the required
        // spans independently of retained buffer capacity after grid entry.
        let all: usize = draws.iter().map(|(d, _)| d.point_count).sum();
        let visible: usize = draws
            .iter()
            .filter(|(_, v)| v.get())
            .map(|(d, _)| d.point_count)
            .sum();
        info!(
            "Grid comparison shot {} centres={visible}/{all} {report:?}",
            state.shot
        );
        commands
            .spawn(Screenshot::image(state.image.clone()))
            .observe(compare);
    }
}

fn compare(
    event: On<ScreenshotCaptured>,
    frames: Res<Frames>,
    mut state: ResMut<Comparison>,
    mut exit: MessageWriter<AppExit>,
) {
    let pixels = event.image.data.as_deref().unwrap_or_default();
    assert_eq!(pixels.len(), 800 * 600 * 4);
    if let Some(reference) = state.reference.take() {
        assert!(pixels == reference, "Image mismatch on shot {}", state.shot);
        assert!(frames.0.send(reference.clone()).is_ok());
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
    run_grid(GridPath::Baseline);
}

#[test]
#[ignore = "requires a compute-capable adapter and installed vanilla catalogue"]
fn gpu_visibility_matches_moving_grid_and_secondary_cameras() {
    let reference = run_grid(GridPath::Probe);
    let masked = run_grid(GridPath::Masked);
    assert!(
        reference == masked,
        "GPU-masked images differ from CPU visibility"
    );
}

#[cfg(feature = "visibility-probe")]
#[test]
#[ignore = "requires Vulkan indirect draws and the vanilla catalogue"]
fn compacted_grid_matches_unfiltered_draws_in_the_opaque_phase() {
    let reference = run_grid(GridPath::Baseline);
    let compact = run_grid(GridPath::Compact);
    assert!(reference == compact, "compacted LAB BENCH images differ");
}

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
enum GridPath {
    Baseline,
    Probe,
    Masked,
    #[cfg(feature = "visibility-probe")]
    Compact,
}

impl GridPath {
    fn compact(self) -> bool {
        match self {
            Self::Baseline | Self::Probe | Self::Masked => false,
            #[cfg(feature = "visibility-probe")]
            Self::Compact => true,
        }
    }
}

fn run_grid(path: GridPath) -> Vec<Vec<u8>> {
    use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences};
    let mut app = App::new();
    let (frames, images) = std::sync::mpsc::channel();
    let probe = matches!(path, GridPath::Probe | GridPath::Masked);
    app.insert_resource(path).insert_resource(Frames(frames));
    #[cfg(feature = "visibility-probe")]
    if path.compact() {
        app.insert_resource(bevy_voxel_anim::diagnostics::CompactBenchmark);
    }
    if probe {
        app.init_resource::<bevy_voxel_anim::VoxelVisibilityProbe>();
    }
    app.insert_resource(if path == GridPath::Masked {
        VoxelRenderPreferences::gpu_indirect(VoxelFallback::Allow)
    } else {
        VoxelRenderPreferences::new(
            VoxelPath::ComputeIndirect,
            if path.compact() {
                VoxelFallback::RequireRequested
            } else {
                VoxelFallback::Allow
            },
        )
    });
    let root = std::env::var_os("RWR_DIR").map(std::path::PathBuf::from);
    let source = try_configure_rwr_source(&mut app, root.as_deref());
    assert!(source.is_ok(), "{source:?}");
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
    if probe {
        app.add_systems(PostStartup, probe_cameras.after(setup));
        let (send, recv) = std::sync::mpsc::channel();
        app.sub_app_mut(RenderApp)
            .insert_resource(Coverage(send))
            .add_systems(Render, verify_masks.in_set(RenderSystems::Cleanup));
        assert_eq!(app.run(), AppExit::Success);
        let frames: Vec<_> = recv.try_iter().collect();
        assert!(frames.len() >= 10);
        assert!(frames.iter().all(|(_, counts)| counts.contains(&0)));
        assert!(frames.iter().any(|(total, counts)| counts.contains(total)));
        assert!(
            frames
                .iter()
                .any(|(total, counts)| counts.iter().all(|n| n < total))
        );
        let mut sets: Vec<_> = frames.iter().collect();
        sets.dedup();
        info!(
            "Verified {} grid frames (union, per camera) {sets:?}",
            frames.len()
        );
    } else {
        assert_eq!(app.run(), AppExit::Success);
    }
    let shots: Vec<_> = images.try_iter().collect();
    assert_eq!(shots.len(), 3);
    shots
}
