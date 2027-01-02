//! Freeze the evaluated viewer draw for a transparent offscreen photograph.
use super::{
    ViewerMode,
    benchmark::BenchmarkProgress,
    camera::ViewerCamera,
    catalog::{DemoCharacter, ViewerSelection},
    ui::SearchState,
};
use crate::plugins::photographrwr::{
    CapturedPhoto,
    capture::{self, CaptureStage, CaptureView, PhotoDraws},
    output,
    shutdown::Preparation,
};
use bevy::{
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use bevy_voxel_anim::{
    VoxelDraws,
    components::{AnimationPlayer, VoxelModelRef},
};
use rwr_catalog::integration::{ActivePackage, CatalogLoading, LoadedCatalog};
use std::path::{Path, PathBuf};

#[derive(Resource)]
pub(super) struct Snapshot(PathBuf);

#[derive(Resource)]
struct ScreenshotDirectory(PathBuf);

#[derive(Resource)]
pub(super) struct Saving(Task<Result<PathBuf, String>>);

#[derive(Resource)]
pub(super) struct Notice {
    pub result: Result<PathBuf, Failure>,
}

/// Keep viewer failures translatable until the notice expires. Preserve
/// diagnostics supplied by the renderer and filesystem verbatim.
#[derive(Debug)]
pub(super) enum Failure {
    Camera,
    Viewport,
    Character,
    Model,
    Pixels,
    Technical(String),
}

impl Failure {
    pub fn diagnostic(&self) -> &str {
        match self {
            Self::Camera => "No viewer camera",
            Self::Viewport => "No visible viewport",
            Self::Character => "Character is not ready",
            Self::Model => "No selected model",
            Self::Pixels => "Missing screenshot pixels",
            Self::Technical(reason) => reason,
        }
    }
}

fn notify(commands: &mut Commands, result: Result<PathBuf, Failure>) {
    match &result {
        Ok(path) => info!("Saved {}", path.display()),
        Err(error) => warn!("Photograph failed: {}", error.diagnostic()),
    }
    commands.insert_resource(Notice { result });
}

pub(super) fn register(app: &mut App) {
    capture::register(app);
    app.insert_resource(ScreenshotDirectory("screenshots".into()));
    // Last sees this frame's final camera, propagated transforms and appearance.
    app.add_systems(
        Last,
        (
            snapshot
                .run_if(not(resource_exists::<BenchmarkProgress>))
                .run_if(not(resource_exists::<Snapshot>))
                .run_if(not(resource_exists::<Saving>)),
            finish.run_if(resource_exists::<Snapshot>),
            report.run_if(resource_exists::<Saving>),
        ),
    );
}

fn safe_part(value: &str) -> String {
    let mut name = String::new();
    for c in value.chars().take(80) {
        if c.is_ascii_alphanumeric() || c == '-' {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
    }
    let name = name.trim_end_matches('_');
    if name.is_empty() {
        "unknown".into()
    } else {
        name.into()
    }
}

fn shot_stem(package: Option<&str>, model: &str, clip: &str) -> String {
    let stem = format!("{}_{}", safe_part(model), safe_part(clip));
    match package {
        Some(key) if !key.eq_ignore_ascii_case("game/vanilla") => {
            format!("{}_{stem}", safe_part(key))
        }
        _ => stem,
    }
}

type PhotoCamera = (
    Entity,
    &'static Camera,
    &'static Projection,
    &'static GlobalTransform,
    &'static Msaa,
    Has<bevy_voxel_anim::VoxelStandardCamera>,
    Has<bevy_voxel_anim::VoxelRasterCamera>,
);

#[derive(bevy::ecs::system::SystemParam)]
struct Scene<'w, 's> {
    outlines: Option<Res<'w, bevy_voxel_anim::VoxelOutlineSettings>>,
    status: Option<Res<'w, bevy_voxel_anim::VoxelRenderStatus>>,
    package: Option<Res<'w, ActivePackage>>,
    loading: Res<'w, CatalogLoading>,
    directory: Res<'w, ScreenshotDirectory>,
    rotation: Res<'w, bevy_voxel_anim::RotationSettings>,
    selection: Res<'w, ViewerSelection>,
    catalog: Res<'w, LoadedCatalog>,
    camera: Query<'w, 's, PhotoCamera, With<ViewerCamera>>,
    glows: Query<'w, 's, &'static bevy_voxel_anim::VoxelSelectionGlow>,
    characters: Query<
        'w,
        's,
        (
            Entity,
            &'static AnimationPlayer,
            &'static VoxelModelRef,
            &'static Children,
            Has<DemoCharacter>,
        ),
    >,
    draws: VoxelDraws<'w, 's>,
}

fn snapshot(
    mut frame: ResMut<super::input::Frame>,
    mut commands: Commands,
    mode: Res<ViewerMode>,
    search: Res<SearchState>,
    scene: Scene,
) {
    if !frame.take_photo()
        || *mode != ViewerMode::SingleModel
        || search.open
        || !scene.loading.finished
    {
        return;
    }
    if let Err(error) = scene.freeze(&mut commands) {
        notify(&mut commands, Err(error));
    }
}

impl Scene<'_, '_> {
    fn freeze(&self, commands: &mut Commands) -> Result<(), Failure> {
        let (id, camera, projection, transform, msaa, high, ultra) =
            self.camera.single().map_err(|_| Failure::Camera)?;
        let size = camera
            .physical_viewport_size()
            .filter(|size| size.min_element() > 0)
            .ok_or(Failure::Viewport)?;
        let (subject, player, model, children, demo) = self
            .characters
            .iter()
            .find(|(id, .., demo)| {
                self.selection
                    .character
                    .map_or(*demo, |selected| selected == *id)
            })
            .ok_or(Failure::Character)?;
        let name = if demo {
            model
                .0
                .path()
                .and_then(|path| path.path().file_stem()?.to_str())
                .unwrap_or("embedded")
        } else {
            &self
                .catalog
                .models
                .get(self.selection.active)
                .ok_or(Failure::Model)?
                .0
        };
        let package = self
            .package
            .as_deref()
            .filter(|_| !demo)
            .map(|p| p.package.as_str());
        let stem = shot_stem(package, name, &player.clip_name);

        // F12 may arrive before the first visible frame. Freeze the pose now
        // and wait for a matching draw before accepting the screenshot.
        let frozen_path = self
            .status
            .as_ref()
            .and_then(|s| s.view(id))
            .and_then(|report| report.active().or(report.available));
        let snapshot = self
            .draws
            .snapshot(children)
            .map_err(|reason| Failure::Technical(reason.to_string()))?;
        // Mirror a known live fallback, but let a still-warming Standard
        // camera finish its own pipelines before accepting the photograph.
        let raster = self.status.as_ref().and_then(|s| s.raster(id));
        let route = if ultra
            && raster.is_none_or(|r| {
                use bevy_voxel_anim::VoxelRasterIssue::{Incomplete, Pending};
                matches!(r.issue, None | Some(Pending | Incomplete))
            }) {
            capture::Route::Ultra
        } else if high
            && snapshot.point_count() <= 65_536
            && frozen_path != Some(bevy_voxel_anim::VoxelPath::VertexDirect)
        {
            capture::Route::High
        } else {
            capture::Route::Classic
        };
        // Freeze the evaluated style, including any animated radius and strength.
        // The live selection can change or despawn before the readback completes.
        let glow = self.glows.get(subject).ok().copied().filter(|style| {
            matches!(route, capture::Route::High | capture::Route::Ultra) && style.is_active()
        });
        let points = snapshot.points();
        let point_count = snapshot.point_count();
        let billboard = snapshot.spawn_frozen(commands, capture::CAPTURE_LAYER);
        let mut preparation = Preparation::default();
        preparation.advance("preparing the viewer photograph");
        commands.insert_resource(preparation);
        info!("F12 rotation={} route={route:?}", *self.rotation);
        commands.insert_resource(Snapshot(self.directory.0.join(stem)));
        commands.insert_resource(PhotoDraws {
            point_count,
            glow,
            frozen: Some(capture::Frozen {
                path: frozen_path,
                route,
                outlines: self.outlines.as_deref().copied().unwrap_or_default(),
            }),
            transform: transform.compute_transform(),
            projection: projection.clone(),
            size,
            msaa: *msaa,
            billboard,
            points,
        });
        Ok(())
    }
}

fn finish(
    mut commands: Commands,
    snapshot: Res<Snapshot>,
    mut preparation: ResMut<Preparation>,
    draws: Res<PhotoDraws>,
    view: Option<Res<CaptureView>>,
    stage: Option<Res<CaptureStage>>,
    captured: Option<ResMut<CapturedPhoto>>,
) {
    if captured.is_none() && !preparation.stopped() {
        return;
    }
    commands.entity(draws.billboard).try_despawn();
    if let Some(view) = view {
        commands.entity(view.camera).try_despawn();
    }
    if let Some(CaptureStage::Pending(entity)) = stage.as_deref() {
        commands.entity(*entity).try_despawn();
    }
    commands.remove_resource::<Snapshot>();
    commands.remove_resource::<PhotoDraws>();
    commands.remove_resource::<CaptureView>();
    commands.remove_resource::<CaptureStage>();
    commands.remove_resource::<capture::ReadbackCheck>();
    commands.remove_resource::<CapturedPhoto>();
    commands.remove_resource::<Preparation>();
    if let Err(error) = preparation.finish() {
        notify(&mut commands, Err(Failure::Technical(error.to_string())));
        return;
    }
    let Some(mut pixels) = captured.and_then(|mut image| image.0.data.take()) else {
        return notify(&mut commands, Err(Failure::Pixels));
    };
    let base = snapshot.0.clone();
    let size = draws.size;
    commands.insert_resource(Saving(AsyncComputeTaskPool::get().spawn(async move {
        let path = next_path(&base).map_err(|e| e.to_string())?;
        output::save(&path, false, size.x, size.y, &mut pixels)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    })));
}

fn next_path(base: &Path) -> std::io::Result<PathBuf> {
    let stem = base
        .file_name()
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Missing screenshot filename",
            )
        })?
        .to_string_lossy();
    for number in 1u64.. {
        let path = base.with_file_name(format!("{stem}_{number:04}.png"));
        if !path.try_exists()? {
            return Ok(path);
        }
    }
    unreachable!()
}

fn report(mut commands: Commands, mut saving: ResMut<Saving>) {
    if let Some(result) = block_on(poll_once(&mut saving.0)) {
        commands.remove_resource::<Saving>();
        notify(&mut commands, result.map_err(Failure::Technical));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::viewer::{AnimationViewer, ViewerPlugin};
    use bevy::{
        app::ScheduleRunnerPlugin,
        render::{Render, RenderApp, RenderSystems},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn package_shots_distinguish_identical_stems_and_keep_vanilla_names() {
        let stem = |package| shot_stem(package, "soldier_a1", "still");
        assert_eq!(stem(None), "soldier_a1_still");
        assert_eq!(stem(Some("game/vanilla")), stem(None));
        assert_eq!(
            stem(Some("game/vanilla.winter")),
            "game_vanilla_winter_soldier_a1_still"
        );
        assert_eq!(
            stem(Some("workshop/123/vanilla.winter")),
            "workshop_123_vanilla_winter_soldier_a1_still"
        );
        assert_eq!(
            stem(Some("mods/../bad:*?\\name")),
            "mods_bad_name_soldier_a1_still"
        );
        let long = "x".repeat(300);
        assert!(shot_stem(Some(&long), &long, &long).len() + "_0001.png".len() <= 255);
    }

    #[test]
    fn safe_names_preserve_existing_shots() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            next_path(Path::new("")).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(safe_part("../dancing, flossing:*?"), "dancing_flossing");
        assert_eq!(safe_part("..."), "unknown");
        let base = dir.path().join("agent_still");
        let first = next_path(&base).unwrap();
        assert_eq!(first, dir.path().join("agent_still_0001.png"));
        std::fs::write(first, b"existing").unwrap();
        assert_eq!(
            next_path(&base).unwrap(),
            dir.path().join("agent_still_0002.png")
        );
    }

    const REFERENCE_SIZE: UVec2 = UVec2::new(320, 240);

    fn setup_capture(app: &mut App, directory: &Path, size: UVec2) {
        ViewerPlugin::install_offscreen(
            app,
            size,
            ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)),
        );
        app.insert_resource(AnimationViewer {
            show_ui: true,
            show_sticks: true,
        })
        .insert_resource(ScreenshotDirectory(directory.to_owned()));
        capture::supervise(app);
    }

    fn tap(world: &mut World, key: KeyCode) {
        for state in [
            bevy::input::ButtonState::Pressed,
            bevy::input::ButtonState::Released,
        ] {
            crate::plugins::viewer::tests::send_world_key(world, key, "", state, false);
        }
    }

    fn assert_frozen_buffers(world: &World, root: Entity) {
        let buffers = |child| {
            world
                .get::<bevy_voxel_anim::BillboardBuffers>(child)
                .unwrap()
        };
        let frozen = buffers(world.resource::<PhotoDraws>().billboard);
        let live = buffers(world.get::<Children>(root).unwrap()[0]);
        assert_eq!(frozen.points, live.points);
        assert_ne!(frozen.poses, live.poses);
    }

    // Match render shot soldier_cowboy_pink -a running -t 0.2 --size 320x240
    // --target 0,28,0 --distance 100. The glow case moves the live camera after the shutter.
    #[test]
    #[ignore = "supervised F12 and Photographrwr comparison with vanilla assets"]
    fn f12_standard_reference() {
        check_standard_reference(REFERENCE_SIZE, false);
    }

    #[test]
    #[ignore = "supervised F12 and Photographrwr --glow comparison with vanilla assets"]
    fn f12_glow_reference() {
        check_standard_reference(REFERENCE_SIZE, true);
    }

    #[test]
    #[ignore = "supervised simultaneous 4K Ultra viewer and frozen F12 cameras"]
    fn f12_ultra_4k_reference() {
        assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
        assert_eq!(std::env::var("RWR_VIEW_PROFILE").unwrap(), "ultra");
        check_standard_reference(UVec2::new(3840, 2160), false);
    }

    fn check_standard_reference(size: UVec2, glow: bool) {
        use bevy_voxel_anim::{VoxelRenderPreferences, VoxelRenderStatus, VoxelSelectionGlow};
        let mut app = App::new();
        let root = PathBuf::from(std::env::var_os("RWR_DIR").unwrap());
        let output = PathBuf::from(std::env::var_os("RWR_CAMERA_OUTPUT").unwrap());
        let ultra = match std::env::var("RWR_VIEW_PROFILE").unwrap().as_str() {
            "ultra" => true,
            "high" => false,
            _ => panic!("select high or ultra"),
        };
        rwr_catalog::integration::configure_rwr_source(&mut app, Some(&root));
        app.insert_resource(crate::plugins::viewer::ViewerStartup {
            model: Some("soldier_cowboy_pink".into()),
            animation: Some("running".into()),
            time: 0.2,
            paused: true,
        });
        if ultra {
            app.insert_resource(crate::plugins::ULTRA_RASTER_BUDGET)
                .insert_resource(VoxelRenderPreferences::new(
                    bevy_voxel_anim::VoxelPath::ComputeDirect,
                    default(),
                ));
        } else {
            app.insert_resource(VoxelRenderPreferences::compacted());
        }
        setup_capture(&mut app, &output, size);
        app.add_systems(
            PostUpdate,
            (move |mut camera: Single<&mut Transform, With<ViewerCamera>>,
                   snapshot: Option<Res<Snapshot>>| {
                let x = if glow && snapshot.is_some() { 12. } else { 0. };
                **camera = Transform::from_xyz(x, 28., 100.);
            })
            .before(TransformSystems::Propagate),
        );
        let start = Instant::now();
        let mut sent = false;
        let mut composed = false;
        let mut changed = false;
        let mut moved = false;
        app.add_systems(PostUpdate, move |world: &mut World| {
            assert!(start.elapsed() < Duration::from_secs(45));
            let live = world
                .query_filtered::<Entity, With<ViewerCamera>>()
                .single(world)
                .unwrap();
            let status = world.resource::<VoxelRenderStatus>();
            let ready = |camera| {
                if ultra {
                    status
                        .raster(camera)
                        .is_some_and(|r| r.matches_request() && r.composed == 1)
                } else {
                    status.standard(camera)
                }
            };
            if sent {
                assert!(ready(live), "photograph interrupted live composition");
                moved |= world.get::<GlobalTransform>(live).unwrap().translation().x > 10.;
                composed |= world
                    .get_resource::<CaptureView>()
                    .is_some_and(|view| ready(view.camera));
                if glow && !changed && world.contains_resource::<Snapshot>() {
                    let subject = world.resource::<ViewerSelection>().character.unwrap();
                    world.entity_mut(subject).insert(VoxelSelectionGlow {
                        radius: 4.,
                        colour: LinearRgba::new(1., 0., 0., 0.25),
                        ..default()
                    });
                    changed = true;
                }
                if let Some(notice) = world.remove_resource::<Notice>() {
                    assert!(notice.result.is_ok(), "{:?}", notice.result);
                    assert!(composed);
                    assert_eq!(changed, glow);
                    assert_eq!(moved, glow);
                    world.write_message(AppExit::Success);
                }
            } else if ready(live) {
                assert_eq!(
                    world.get::<Camera>(live).unwrap().physical_viewport_size(),
                    Some(size)
                );
                if glow {
                    let subject = world.resource::<ViewerSelection>().character.unwrap();
                    world
                        .entity_mut(subject)
                        .insert(VoxelSelectionGlow::default());
                }
                tap(world, KeyCode::F12);
                sent = true;
            }
        });
        assert_eq!(app.run(), AppExit::Success);
    }

    #[test]
    #[ignore = "requires a graphics adapter and an installed vanilla catalogue"]
    fn f12_preserves_frozen_ranges_across_model_switches() {
        check_frozen_ranges(bevy_voxel_anim::VoxelRenderPreferences::new(
            bevy_voxel_anim::VoxelPath::ComputeIndirect,
            bevy_voxel_anim::VoxelFallback::Allow,
        ));
    }

    #[test]
    #[ignore = "requires a graphics adapter and an installed vanilla catalogue"]
    fn f12_preserves_direct_capture_during_gpu_visibility() {
        check_frozen_ranges(bevy_voxel_anim::VoxelRenderPreferences::gpu_indirect(
            bevy_voxel_anim::VoxelFallback::Allow,
        ));
    }

    #[test]
    #[ignore = "requires Vulkan or DX12 and an installed vanilla catalogue"]
    fn f12_preserves_direct_capture_during_voxel_compaction() {
        check_frozen_ranges(bevy_voxel_anim::VoxelRenderPreferences::compacted());
    }

    fn observed_direct_capture(world: &World) -> bool {
        let Some(view) = world.get_resource::<CaptureView>() else {
            return false;
        };
        assert!(
            world
                .get::<bevy::render::view::NoIndirectDrawing>(view.camera)
                .is_some()
        );
        world
            .resource::<bevy_voxel_anim::VoxelRenderStatus>()
            .view(view.camera)
            .is_some_and(|report| {
                assert_eq!(report.indirect, 0);
                report.compute > 0
            })
    }

    // Change the live preview between matching F12 captures.
    fn preview_after_shot(world: &mut World, shots: usize) {
        use bevy_voxel_anim::diagnostics::{VisibilityDiagnostics, VisibilityMode};
        if let Some(mut live) = world.get_resource_mut::<VisibilityDiagnostics>() {
            live.mode = match shots {
                1 => VisibilityMode::Points,
                3 => VisibilityMode::Depth,
                _ => VisibilityMode::Off,
            };
        }
    }

    fn check_frozen_ranges(request: bevy_voxel_anim::VoxelRenderPreferences) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        let root = std::env::var_os("RWR_DIR").map(PathBuf::from);
        rwr_catalog::integration::configure_rwr_source(&mut app, root.as_deref());
        app.insert_resource(request);
        setup_capture(&mut app, dir.path(), REFERENCE_SIZE);

        let (send, counts) = std::sync::mpsc::channel();
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            (move |groups: Res<bevy_voxel_anim::VoxelBindGroups>| {
                send.send(groups.len()).unwrap();
            })
            .in_set(RenderSystems::Cleanup),
        );

        // Capture A twice and B twice. Switch live models during the second
        // capture in each pair, while the offscreen camera still needs it.
        let start = Instant::now();
        let mut shots = Vec::new();
        let mut pending = false;
        let mut switch = None;
        let mut initial = None;
        let mut direct_capture = false;
        app.add_systems(
            Update,
            (|mut players: Query<&mut AnimationPlayer>| {
                for mut player in &mut players {
                    player.playing = false;
                    player.time = 0.;
                }
            })
            .after(bevy_voxel_anim::VoxelAnimSet::Spawn)
            .before(bevy_voxel_anim::VoxelAnimSet::Animate),
        );
        app.add_systems(PostUpdate, move |world: &mut World| {
            assert!(start.elapsed() < Duration::from_secs(40));
            if !world.resource::<CatalogLoading>().finished {
                return;
            }
            let selection = world.resource::<ViewerSelection>();
            let Some(entity) = selection.character else {
                return;
            };
            if world.get::<Children>(entity).is_none() {
                return;
            }
            let active = selection.active;
            let first = *initial.get_or_insert(active);
            if world.contains_resource::<Snapshot>()
                && let Some(key) = switch.take()
            {
                assert_frozen_buffers(world, entity);
                tap(world, key);
            }
            direct_capture |= request.direct_capture() && observed_direct_capture(world);
            if let Some(notice) = world.remove_resource::<Notice>() {
                assert!(!request.direct_capture() || direct_capture);
                direct_capture = false;
                let file = notice.result.unwrap();
                shots.push(std::fs::read(file).unwrap());
                preview_after_shot(world, shots.len());
                assert!(switch.is_none());
                match shots.len() {
                    2 => {
                        assert_ne!(active, first);
                        assert_eq!(shots[0], shots[1]);
                    }
                    4 => {
                        assert_eq!(active, first);
                        assert_ne!(shots[0], shots[2]);
                        assert_eq!(shots[2], shots[3]);
                        assert_eq!(world.query::<&Camera3d>().iter(world).count(), 1);
                        world.write_message(AppExit::Success);
                        return;
                    }
                    _ => {}
                }
                pending = false;
            }
            if !pending {
                switch = match shots.len() {
                    1 => Some(KeyCode::KeyM),
                    3 => Some(KeyCode::KeyK),
                    _ => None,
                };
                tap(world, KeyCode::F12);
                pending = true;
            }
        });
        assert_eq!(app.run(), AppExit::Success);
        let mut history: Vec<_> = counts.try_iter().collect();
        history.dedup();
        // Each capture adds a frozen draw and retires it after readback.
        assert_eq!(
            history.iter().filter(|&&n| n == 2).count(),
            4,
            "{history:?}"
        );
        assert_eq!(history.iter().max(), Some(&2));
        assert_eq!(history.last(), Some(&1));
    }

    // Change the live silhouette during the second photograph and restore it
    // before requesting the third. The frozen image must match both controls.
    fn change_live_appearance(world: &mut World, changed: bool) {
        use bevy_voxel_anim::{SkinnedUniforms, components::SkinnedBillboard};
        let mut draws = world.query_filtered::<&mut SkinnedUniforms, With<SkinnedBillboard>>();
        let mut appearance = draws.single_mut(world).unwrap();
        *appearance = SkinnedUniforms::default();
        if changed {
            appearance.point_size = 3.;
            appearance.outline_color = Vec4::new(1., 0., 1., 1.);
            appearance.outline_offset = 1.;
            appearance.outline_depth_offset = 0.5;
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn f12_preserves_pose_excludes_overlays_and_releases_draws() {
        check_moving_capture(bevy_voxel_anim::VoxelRenderPreferences::default(), None);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn f12_preserves_pose_and_custom_ink_on_transparency() {
        check_moving_capture(
            bevy_voxel_anim::VoxelRenderPreferences::default(),
            Some(bevy_voxel_anim::VoxelOutlineSettings {
                colour: Vec3::Y,
                thickness: 2.,
                ..default()
            }),
        );
    }

    #[test]
    #[ignore = "requires Vulkan or DX12"]
    fn f12_preserves_moving_pose_during_voxel_compaction() {
        check_moving_capture(
            bevy_voxel_anim::VoxelRenderPreferences::compacted(),
            Some(test_ink()),
        );
    }

    fn test_ink() -> bevy_voxel_anim::VoxelOutlineSettings {
        bevy_voxel_anim::VoxelOutlineSettings {
            colour: Vec3::Y,
            minimum_width: 2.,
            ..default()
        }
    }

    #[test]
    #[ignore = "requires Ultra support"]
    fn f12_preserves_moving_pose_during_compute_rasterisation() {
        check_moving_capture(
            bevy_voxel_anim::VoxelRenderPreferences::new(
                bevy_voxel_anim::VoxelPath::ComputeDirect,
                default(),
            ),
            Some(test_ink()),
        );
    }

    fn check_moving_capture(
        request: bevy_voxel_anim::VoxelRenderPreferences,
        ink: Option<bevy_voxel_anim::VoxelOutlineSettings>,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.insert_resource(request);
        if request.path() == bevy_voxel_anim::VoxelPath::ComputeDirect {
            app.insert_resource(crate::plugins::ULTRA_RASTER_BUDGET);
        }
        setup_capture(&mut app, dir.path(), REFERENCE_SIZE);
        let start = Instant::now();
        let mut shots = 0;
        let mut initial_time = 0.;
        let mut pending = false;
        app.add_systems(PostUpdate, move |world: &mut World| {
            assert!(start.elapsed() < Duration::from_secs(40));
            let world_has_snapshot = world.contains_resource::<Snapshot>();
            if let Some(mut settings) = ink {
                // Hide the live ink while shot two is in flight. The frozen
                // draw must retain its original width and colour.
                settings.enabled = !(shots == 2 && world_has_snapshot);
                if !settings.enabled {
                    settings.minimum_width = 1.;
                    settings.thickness = 0.25;
                }
                world.insert_resource(settings);
            }
            if let Ok((entity, mut player)) = world
                .query_filtered::<(Entity, &mut AnimationPlayer), With<DemoCharacter>>()
                .single_mut(world)
            {
                if shots == 0 {
                    player.playing = false;
                    initial_time = player.time;
                } else if shots == 2 && world_has_snapshot {
                    player.playing = true;
                    change_live_appearance(world, true);
                } else if shots == 3 && world_has_snapshot {
                    // The frozen draw must finish without the live character.
                    world.despawn(entity);
                }
            } else if shots != 3 {
                return;
            }
            if let Some(notice) = world.remove_resource::<Notice>() {
                assert!(notice.result.is_ok(), "{:?}", notice.result);
                assert_eq!(world.query::<&Camera3d>().iter(world).count(), 1);
                assert_eq!(
                    world
                        .query::<&bevy_voxel_anim::BillboardDraw>()
                        .iter(world)
                        .count(),
                    usize::from(shots != 3)
                );
                if shots == 3 {
                    world.write_message(AppExit::Success);
                    return;
                }
                if shots == 2 {
                    let mut player = world
                        .query::<&mut AnimationPlayer>()
                        .single_mut(world)
                        .unwrap();
                    assert_ne!(player.time.to_bits(), initial_time.to_bits());
                    player.playing = false;
                    player.time = initial_time;
                    change_live_appearance(world, false);
                }
                *world.resource_mut::<AnimationViewer>() = AnimationViewer {
                    show_ui: false,
                    show_sticks: false,
                };
                pending = false;
                return;
            }
            // A real key message is consumed on the following PreUpdate.
            // Wait for completion before queuing the next one.
            if pending {
                return;
            }
            if shots == 0
                && world
                    .query::<&Camera>()
                    .single(world)
                    .unwrap()
                    .physical_viewport_size()
                    .is_none()
            {
                return;
            }

            tap(world, KeyCode::F12);
            shots += 1;
            pending = true;
        });
        assert_eq!(app.run(), AppExit::Success);
        check_snapshots(dir.path(), ink.is_some());
    }

    fn check_snapshots(dir: &Path, custom_ink: bool) {
        let mut files = std::fs::read_dir(dir)
            .unwrap()
            .map(|file| file.unwrap().path())
            .collect::<Vec<_>>();
        files.sort();
        assert_eq!(files.len(), 3);
        let expected = std::fs::read(&files[0]).unwrap();
        for path in &files[1..] {
            assert!(
                std::fs::read(path).unwrap() == expected,
                "{}",
                path.display()
            );
        }
        let mut reader = png::Decoder::new(std::io::BufReader::new(
            std::fs::File::open(&files[0]).unwrap(),
        ))
        .read_info()
        .unwrap();
        assert_eq!((reader.info().width, reader.info().height), (320, 240));
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        let (pixels, _) = pixels.as_chunks::<4>();
        assert!(pixels.iter().any(|p| p[3] == 0));
        assert!(pixels.iter().any(|p| p[3] == 255));
        assert!(pixels.iter().all(|p| p[3] != 0 || *p == [0; 4]));
        assert!(pixels.iter().any(|p| (1..255).contains(&p[3])));
        if custom_ink {
            assert!(
                pixels
                    .iter()
                    .any(|p| p[0] < 10 && p[1] > 245 && p[2] < 10 && p[3] == 255)
            );
        }
    }
}
