//! Same viewer as F12, driving a deterministic camera instead of window input.
use super::*;
use animatrwr::plugins::viewer::ViewerStartup;
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::diagnostics::{VisibilityDiagnostics, VisibilityMode, VisibilityReading};
use bevy_voxel_anim::{
    VoxelFallback, VoxelPath, VoxelRenderPreferences, VoxelRenderStatus, VoxelStandardCamera,
};

fn points(catalog: &LoadedCatalog, models: &Assets<VoxelModelAsset>) -> (u32, u32) {
    let count =
        |h: &Handle<VoxelModelAsset>| u32::try_from(models.get(h).unwrap().point_count).unwrap();
    let (_, cowboy) = catalog
        .models
        .iter()
        .find(|(name, _)| name == "soldier_cowboy_pink")
        .unwrap();
    (
        count(cowboy),
        catalog.models.iter().map(|(_, h)| count(h)).sum(),
    )
}

#[test]
#[ignore = "requires Vulkan or DX12 indirect draws and the vanilla catalogue"]
fn high_matches_medium_through_camera_and_grid_changes() {
    compare_views(true);
}

#[test]
#[ignore = "requires Vulkan or DX12 indirect draws and the vanilla catalogue"]
fn high_matches_medium_during_playback() {
    compare_views(false);
}

fn compare_views(paused: bool) {
    let medium = VoxelRenderPreferences::new(VoxelPath::ComputeIndirect, VoxelFallback::Allow);
    let control = render(medium, paused);
    let high = render(VoxelRenderPreferences::compacted(), paused);
    if paused {
        // Repeat the same pose as shot 9 with each preview and then turn it off.
        assert_ne!(high[14], high[9]);
        assert_ne!(high[15], high[9]);
        assert_ne!(high[15], high[14]);
        assert_eq!(high[16], high[9]);
    }
    for (i, (a, b)) in control.iter().zip(&high).enumerate() {
        assert_eq!(a.len(), b.len());
        let differences = a.iter().zip(b).filter(|(x, y)| x != y).count();
        assert_eq!(differences, 0, "different channel values on shot {i}");
    }
}

#[derive(Resource, Default)]
struct Sequence {
    shot: usize,
    wait: Option<u8>,
    shots: usize,
}

const SHOTS: usize = 14;

fn viewer(request: VoxelRenderPreferences, paused: bool) -> App {
    let mut app = App::new();
    let root = std::env::var_os("RWR_DIR").map(std::path::PathBuf::from);
    assert!(try_configure_rwr_source(&mut app, root.as_deref()).is_ok());
    app.insert_resource(request)
        .insert_resource(ViewerStartup {
            model: Some("soldier_cowboy_pink".into()),
            animation: Some("running".into()),
            paused,
            time: 0.35,
        })
        .insert_resource(AnimationViewer {
            show_ui: false,
            show_sticks: false,
        });
    ViewerPlugin::install_offscreen(
        &mut app,
        UVec2::new(800, 600),
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)),
    );
    let start = Instant::now();
    app.add_systems(Last, move || {
        assert!(start.elapsed() < Duration::from_mins(1));
    });
    app
}

#[test]
#[ignore = "requires Vulkan or DX12 indirect draws and the vanilla catalogue"]
fn playing_partial_grid_keeps_refreshing_visibility_counts() {
    use gpu_benchmark::supervision::{self, Phase};
    let mut app = viewer(VoxelRenderPreferences::compacted(), false);
    supervision::install_if_supervised(&mut app);
    app.world_mut().resource_mut::<VisibilityDiagnostics>().mode = VisibilityMode::Counts;
    let mut entered = false;
    let mut frames = 0;
    let mut readings = std::collections::BTreeSet::new();
    let mut sizes = std::collections::BTreeSet::new();
    let mut missing = 0;
    let observe = move |mut camera: Single<(Entity, &mut Transform), With<Camera3d>>,
                        status: Res<VoxelRenderStatus>,
                        catalog: Res<LoadedCatalog>,
                        models: Res<Assets<VoxelModelAsset>>,
                        live: Res<VisibilityDiagnostics>,
                        phase: Option<ResMut<Phase>>,
                        mut grid: MessageWriter<ToggleGrid>,
                        mut exit: MessageWriter<AppExit>| {
        let Some(report) = status.view(camera.0) else {
            return;
        };
        if !entered {
            if report.compacted == 1 {
                if let Some(mut phase) = phase {
                    *phase = Phase::Measuring;
                }
                grid.write(ToggleGrid);
                entered = true;
            }
            return;
        }
        // Only the animation moves. Bounds crossing the frustum change the draw list.
        let target = Vec3::Y * 29.;
        *camera.1 = Transform::from_translation(target + Vec3::new(240., 315., 240.))
            .looking_at(target, Vec3::Y);
        frames += 1;
        if frames <= 60 {
            return;
        }
        assert!(
            status.standard(camera.0),
            "expected single-layer Standard draws"
        );
        assert!(
            report.matches_request()
                && (2..catalog.models.len()).contains(&report.expected)
                && report.compacted == report.indirect
                && report.indirect > 0
        );
        sizes.insert(report.compacted);
        if let VisibilityReading::Sample {
            retained,
            submitted,
        } = live.reading
        {
            assert!(
                0 < retained && retained <= submitted && submitted < points(&catalog, &models).1
            );
            readings.insert((retained, submitted));
        } else {
            missing += 1;
        }
        if frames == 180 {
            info!(
                "Playing grid: {sizes:?} members, {} distinct readings, {missing} missing frames",
                readings.len()
            );
            assert!(sizes.len() > 1, "fixture did not exercise frustum changes");
            assert_eq!(missing, 0, "visibility dropped during playback");
            assert!(readings.len() > 1, "visibility froze during playback");
            if let Some(mut phase) = phase {
                *phase = Phase::Finished;
            }
            exit.write(AppExit::Success);
        }
    };
    app.add_systems(Update, observe.after(VoxelAnimSet::Animate));
    assert_eq!(app.run(), AppExit::Success);
}

fn render(request: VoxelRenderPreferences, paused: bool) -> Vec<Vec<u8>> {
    let shots = if paused && request.compacts_voxels() {
        SHOTS + 3
    } else {
        SHOTS
    };
    let mut app = viewer(request, paused);
    // Medium uses Classic. Exercise the same two layers on High for this comparison.
    // Standard has its own full-draw control in the renderer tests.
    app.add_systems(
        Last,
        |mut commands: Commands, cams: Query<Entity, With<VoxelStandardCamera>>| {
            for cam in &cams {
                commands.entity(cam).remove::<VoxelStandardCamera>();
            }
        },
    );
    if !paused {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(16),
        ))
        .add_systems(Update, synchronise_playback.before(VoxelAnimSet::Animate));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    app.insert_resource(Frames(tx))
        .insert_resource(Sequence {
            shot: 0,
            shots,
            wait: Some(40),
        })
        .add_systems(Update, drive.after(VoxelAnimSet::Animate));
    assert_eq!(app.run(), AppExit::Success);
    let images: Vec<_> = rx.try_iter().collect();
    assert_eq!(images.len(), shots);
    images
}

// GPU readback can take a different number of updates on each path. Seek once
// per shot, then let normal playback advance for the same number of updates.
fn synchronise_playback(sequence: Res<Sequence>, mut players: Query<&mut AnimationPlayer>) {
    if sequence.wait == Some(8) {
        for mut player in &mut players {
            player.time = 0.;
        }
    } else if sequence.wait == Some(0) {
        assert!(!players.is_empty());
        assert!(players.iter().all(|p| p.playing && p.time > 0.));
    }
}

fn check_reading(
    i: usize,
    reading: VisibilityReading,
    catalog: &LoadedCatalog,
    models: &Assets<VoxelModelAsset>,
    partial: bool,
) {
    let (cowboy, total) = points(catalog, models);
    let valid = match reading {
        VisibilityReading::Bypassed => i == 4,
        VisibilityReading::Sample {
            submitted,
            retained,
        } if i != 4 => {
            assert!(retained > 0 && retained <= submitted);
            match i {
                5 => submitted == total,
                // Both the closer camera and portrait aspect cull characters.
                6 | 8 => partial && submitted > cowboy && submitted < total,
                _ => submitted == cowboy,
            }
        }
        _ => false,
    };
    assert!(valid, "unexpected live visibility at shot {i}: {reading:?}");
}

#[expect(
    clippy::too_many_arguments,
    reason = "Drive the camera and check both render reports for each capture"
)]
fn drive(
    mut commands: Commands,
    mut sequence: ResMut<Sequence>,
    loading: Res<CatalogLoading>,
    catalog: Res<LoadedCatalog>,
    models: Res<Assets<VoxelModelAsset>>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<
        (
            Entity,
            &mut Transform,
            &mut RenderTarget,
            &mut Msaa,
            &mut Projection,
        ),
        With<Camera3d>,
    >,
    status: Res<VoxelRenderStatus>,
    request: Res<VoxelRenderPreferences>,
    mut live: Option<ResMut<VisibilityDiagnostics>>,
) {
    let Some(wait) = sequence.wait else { return };
    if !loading.finished {
        return;
    }
    let (id, mut transform, mut target, mut samples, mut projection) = camera.into_inner();
    let i = sequence.shot;
    // Only the paused comparison waits for asynchronous diagnostic samples.
    if let Some(settings) = live.as_mut()
        && sequence.shots > SHOTS
    {
        settings.mode = match i {
            14 => VisibilityMode::Points,
            15 => VisibilityMode::Depth,
            16 => VisibilityMode::Off,
            _ => VisibilityMode::Counts,
        };
    }
    if wait == 14 && matches!(i, 1 | 5 | 8) {
        let (w, h) = match i {
            1 => (1280, 720),
            5 => (800, 600),
            _ => (421, 613),
        };
        *target = RenderTarget::Image(
            images
                .add(Image::new_target_texture(
                    w,
                    h,
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                ))
                .into(),
        );
    }
    let offset = match i {
        1 => Vec3::new(22., 7., 45.),
        2 => Vec3::new(22.01, 7., 45.),
        3 => Vec3::new(0., 0., 30.),
        5 | 8 => Vec3::new(1250., 1550., 1250.),
        6 => Vec3::new(240., 315., 240.),
        // At 613 px tall, main/outline widths at the target are about
        // 14/18 px then 20/25 px. Cross 16 px one layer at a time.
        10 => Vec3::Z * 80.,
        11 => Vec3::Z * 56.,
        // Keep the extreme close-ups from the 64 px trial.
        12 => Vec3::Z * 20.,
        13 => Vec3::Z * 14.,
        _ => Vec3::Z * 108.,
    };
    let centre = Vec3::Y * 29.;
    *transform = Transform::from_translation(centre + offset).looking_at(centre, Vec3::Y);
    // Slice through the torso and then force an unsupported sample pattern.
    if let Projection::Perspective(p) = &mut *projection {
        p.near = if i == 3 { 30. } else { 0.1 };
    }
    *samples = if i == 4 { Msaa::Off } else { Msaa::Sample4 };
    sequence.wait = wait.checked_sub(1);
    if wait == 0 {
        if let Some(settings) = live.as_ref()
            && settings.mode != VisibilityMode::Off
        {
            if settings.reading == VisibilityReading::Pending {
                sequence.wait = Some(0);
                return;
            }
            check_reading(
                i,
                settings.reading,
                &catalog,
                &models,
                status
                    .view(id)
                    .is_some_and(|r| r.expected < catalog.models.len()),
            );
        }
        let report = status.view(id);
        assert!(
            !status.standard(id),
            "Classic comparison must draw both layers"
        );
        let compact = *request == VoxelRenderPreferences::compacted() && i != 4;
        assert!(
            report.is_some_and(|r| r.matches_request()
                && (r.expected > 1) == matches!(i, 5 | 6 | 8)
                && r.compacted == if compact { r.indirect } else { 0 }),
            "unexpected shot {i} report {report:?}"
        );
        assert!(target.as_image().is_some());
        if let Some(image) = target.as_image() {
            commands
                .spawn(Screenshot::image(image.clone()))
                .observe(collect);
        }
    }
}

fn collect(
    event: On<ScreenshotCaptured>,
    frames: Res<Frames>,
    mut sequence: ResMut<Sequence>,
    mut grid: MessageWriter<ToggleGrid>,
    mut exit: MessageWriter<AppExit>,
) {
    let pixels = event.image.data.as_deref().unwrap_or_default();
    assert!(pixels.chunks_exact(4).any(|p| p != &pixels[..4]));
    assert!(frames.0.send(pixels.to_vec()).is_ok());
    sequence.shot += 1;
    if matches!(sequence.shot, 5 | 7 | 8 | 9) {
        grid.write(ToggleGrid);
    }
    if sequence.shot == sequence.shots {
        exit.write(AppExit::Success);
    } else {
        sequence.wait = Some(14);
    }
}
