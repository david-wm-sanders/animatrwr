//! Viewer schedule checks run without a window. Offscreen captures require a GPU.
mod offscreen;
mod startup;
use super::{AnimationViewer, DemoCharacter, catalog::ViewerSelection};
use crate::ViewerPlugin;
use bevy::{prelude::*, render::storage::ShaderBuffer};
use bevy_rwr_assets::{
    VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use bevy_voxel_anim::{
    VoxelAnimPlugin, VoxelGeometryCache,
    components::{
        AnimationFinished, AnimationPlayer, AnimationSet, PendingVoxelCharacter, SkeletonData,
        SkinnedBillboard, VoxelSpawnFailed,
    },
    spawn_voxel_character,
};
use rwr_catalog::integration::LoadedCatalog;

fn core_app(mut app: App) -> App {
    use bevy::feathers::constants::fonts::{MONO, REGULAR};

    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_resource::<bevy::clipboard::Clipboard>()
        .init_resource::<bevy::text::FontCx>()
        .init_resource::<bevy::text::LayoutCx>()
        .init_resource::<bevy::picking::events::PointerState>()
        .init_resource::<UiScale>()
        .add_message::<bevy::input::keyboard::KeyboardInput>()
        .add_message::<bevy::picking::events::PointerRelease>()
        .add_message::<bevy::window::Ime>()
        .add_plugins((
            bevy::input_focus::InputFocusPlugin,
            bevy::ui_widgets::TextInputPlugin,
        ))
        .add_systems(
            PreUpdate,
            dispatch_without_window
                .in_set(bevy::input_focus::InputFocusSystems::Dispatch)
                .after(bevy::input::InputSystems),
        )
        .add_plugins(bevy::scene::ScenePlugin)
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>()
        .init_asset::<Font>()
        .init_asset_loader::<bevy::text::FontLoader>()
        .add_plugins(VoxelAnimPlugin);
    // Stand in for Feathers' embedded fonts without installing its render plugins.
    let registry = app
        .world()
        .resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>();
    for uri in [MONO, REGULAR] {
        let path = std::path::Path::new(uri.trim_start_matches("embedded://"));
        registry.insert_asset(path.to_owned(), path, bevy::text::DEFAULT_FONT_DATA);
    }
    // Cursor movement and grapheme deletion need a real glyph layout.
    let font = Font::from_bytes(bevy::text::DEFAULT_FONT_DATA.to_vec());
    let mut fonts = app.world_mut().resource_mut::<bevy::text::FontCx>();
    fonts.collection.register_fonts(font.data, None);
    fonts.set_sans_serif_family("Fira Mono").unwrap();
    fonts.set_serif_family("Fira Mono").unwrap();
    app
}

// InputDispatchPlugin needs a primary window. Send the same events to
// Bevy's text input observer in the windowless schedule fixtures.
fn dispatch_without_window(
    mut events: MessageReader<bevy::input::keyboard::KeyboardInput>,
    focus: Res<bevy::input_focus::InputFocus>,
    windows: Query<(), With<bevy::window::PrimaryWindow>>,
    mut commands: Commands,
) {
    for event in events.read() {
        if windows.is_empty()
            && let Some(entity) = focus.get()
        {
            commands.trigger(bevy::input_focus::FocusedInput::new(
                entity,
                event.clone(),
                Entity::PLACEHOLDER,
            ));
        }
    }
}

fn demo_model() -> VoxelModelAsset {
    parse_voxel_model(include_str!("../../assets/soldier_agent_female_xmas.model")).unwrap()
}

fn demo_animations() -> VoxelAnimationAsset {
    parse_animation_asset(include_str!("../../assets/soldier.animations")).unwrap()
}

fn assets(world: &mut World) -> (Handle<VoxelModelAsset>, Handle<VoxelAnimationAsset>) {
    (
        world
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(demo_model()),
        world
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(demo_animations()),
    )
}

fn count<T: Component>(world: &mut World) -> usize {
    world.query::<&T>().iter(world).count()
}

fn visible_text(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn frame_stats(world: &mut World) -> String {
    let text = world
        .query_filtered::<&Text, With<super::ui::FrameStats>>()
        .single(world)
        .unwrap();
    visible_text(text)
}

fn status_cells(world: &mut World) -> Vec<String> {
    let (panel, children, background) = world
        .query_filtered::<(&Node, &Children, &BackgroundColor), With<super::ui::Status>>()
        .single(world)
        .unwrap();
    assert_eq!(panel.display, Display::Grid);
    assert_eq!(panel.width, Val::Auto);
    assert!((background.0.alpha() - 0.6).abs() < 0.001);
    children
        .iter()
        .filter(|&id| world.get::<Node>(id).unwrap().display != Display::None)
        .map(|id| {
            let node = world.get::<Node>(id).unwrap();
            if node.grid_column == GridPlacement::default() {
                assert_eq!(
                    world.get::<TextLayout>(id).unwrap().linebreak,
                    bevy::text::LineBreak::NoWrap
                );
            }
            visible_text(world.get::<Text>(id).unwrap())
        })
        .collect()
}

fn assert_hud_voxels(world: &mut World, expected: usize) {
    // Each draw reads its source range once per layer. The HUD counts voxels once.
    let mut draws =
        world.query_filtered::<&bevy_voxel_anim::BillboardDraw, With<SkinnedBillboard>>();
    assert_eq!(
        draws
            .iter(world)
            .map(|draw| draw.point_count)
            .sum::<usize>(),
        expected
    );
    let expected_line = format!("Voxels: {expected} gpu");
    let metrics = frame_stats(world);
    assert!(metrics.starts_with("FPS: "));
    assert!(
        metrics
            .replace(',', "")
            .ends_with(&format!(" | {expected_line}")),
        "{metrics}"
    );
}

#[test]
fn core_spawns_one_draw_and_reports_completion_once_without_viewer() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    assert!(!world.contains_resource::<AnimationViewer>());
    let (model, animation) = assets(world);
    world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .get_mut(&animation)
        .unwrap()
        .clips[0]
        .looped = false;
    let id = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "dancing, flossing",
        Transform::IDENTITY,
    );
    world.flush();
    world.get_mut::<PendingVoxelCharacter>(id).unwrap().time = 3.0;
    app.update();
    let world = app.world_mut();
    assert!(world.get::<PendingVoxelCharacter>(id).is_none());
    assert!(world.get::<SkeletonData>(id).is_some());
    assert_eq!(count::<SkinnedBillboard>(world), 1);
    assert!(!world.get::<AnimationPlayer>(id).unwrap().playing);
    let mut reader = world.resource::<Messages<AnimationFinished>>().get_cursor();
    let finished: Vec<_> = reader
        .read(world.resource::<Messages<AnimationFinished>>())
        .collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].entity, id);
    app.update();
    assert_eq!(
        reader
            .read(app.world().resource::<Messages<AnimationFinished>>())
            .count(),
        0
    );
}

pub(super) fn embedded_viewer(app: App) -> App {
    embedded_viewer_with(app, |_| {})
}

pub(super) fn embedded_viewer_with(app: App, configure: impl FnOnce(&mut App)) -> App {
    let mut app = core_app(app);
    app.add_message::<bevy::window::RequestRedraw>()
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::gizmos::GizmoPlugin,
            ViewerPlugin,
        ));
    configure(&mut app);
    app.finish();
    app.cleanup();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        app.update();
        if count::<SkeletonData>(app.world_mut()) == 1 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "embedded demo failed to load"
        );
        std::thread::yield_now();
    }
    app
}

fn viewer_with_catalog() -> App {
    with_catalog(embedded_viewer(App::new()))
}

pub(super) fn with_catalog(mut app: App) -> App {
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<DemoCharacter>>()
        .single(world)
        .unwrap();
    let (model, animations) = assets(world);
    *world.resource_mut::<LoadedCatalog>() = LoadedCatalog {
        models: vec![("first".into(), model.clone()), ("second".into(), model)],
        animations: Some(animations),
    };
    *world.resource_mut::<ViewerSelection>() = ViewerSelection {
        active: 1,
        character: Some(id),
    };
    app
}

#[test]
fn configure_set_spawns_a_full_detail_paused_pose_in_one_update() {
    use bevy_voxel_anim::{BoneBounds, VoxelCount, sample_paused_pose};
    use bevy_voxel_anim::{VoxelSpawnSet, spawn_voxel_character_with_playback};
    let mut app = core_app(App::new());
    app.add_plugins(TransformPlugin);
    let (model, clips) = assets(app.world_mut());
    let transform = Transform::from_xyz(5., 0., 0.);
    app.add_systems(
        Update,
        (move |mut commands: Commands| {
            spawn_voxel_character_with_playback(
                &mut commands,
                model.clone(),
                clips.clone(),
                transform,
                AnimationPlayer {
                    clip_name: "0".into(),
                    time: 0.25,
                    playing: false,
                    speed: 1.,
                },
            );
        })
        .in_set(VoxelSpawnSet::Configure),
    );
    app.update();
    let world = app.world_mut();
    assert_eq!(count::<PendingVoxelCharacter>(world), 0);
    assert_eq!(count::<SkinnedBillboard>(world), 1);
    let (pose, &VoxelCount(count), bounds, world_transform) = world
        .query::<(&SkeletonData, &VoxelCount, &BoneBounds, &GlobalTransform)>()
        .single(world)
        .unwrap();
    assert_eq!(count, demo_model().points.len());
    assert_eq!(world_transform.translation(), transform.translation);
    let mut expected = SkeletonData::default();
    sample_paused_pose(
        &mut expected,
        &demo_model(),
        &demo_animations().clips[0],
        0.25,
    );
    assert_eq!(pose.skin_matrices, expected.skin_matrices);
    assert!(
        !bounds
            .world_corners(&pose.skin_matrices, world_transform)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn f6_keeps_the_rotation_selection_between_views() {
    use bevy_voxel_anim::{RotationMethod::*, RotationSettings};
    let mut app = with_catalog(embedded_viewer_with(App::new(), |app| {
        app.insert_resource(super::ShowRotationCycle);
    }));
    let world = app.world_mut();
    for (key, expected, count) in [
        (KeyCode::F6, CorrectedSlerp, 1),
        (KeyCode::KeyX, CorrectedSlerp, 2),
        (KeyCode::F6, ShortestArc, 2),
        (KeyCode::KeyX, ShortestArc, 1),
        (KeyCode::F6, LocalTransport, 1),
    ] {
        press_shortcut(world, key);
        assert_eq!(world.resource::<RotationSettings>().method, expected);
        assert_eq!(world.query::<&SkeletonData>().iter(world).count(), count);
    }
}

#[test]
fn grid_defers_poses_except_for_stick_overlays_and_single_view() {
    use bevy_voxel_anim::PoseEvaluationPolicy;
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    press_shortcut(world, KeyCode::KeyX);
    for sticks in [false, true, false] {
        world.resource_mut::<super::AnimationViewer>().show_sticks = sticks;
        world.run_schedule(Update);
        let expected = if sticks {
            PoseEvaluationPolicy::Always
        } else {
            PoseEvaluationPolicy::WhenVisible
        };
        let mut policies = world.query::<&PoseEvaluationPolicy>();
        assert_eq!(policies.iter(world).count(), 2);
        assert!(policies.iter(world).all(|p| *p == expected));
    }
    press_shortcut(world, KeyCode::KeyX);
    assert_eq!(count::<PoseEvaluationPolicy>(world), 0);
}

#[cfg(feature = "ultra-fade-trace-cpu")]
#[test]
fn fade_trace_labels_follow_grid_reentry_without_naming_the_roots() {
    use super::stress_test::StressTestState;
    use bevy_voxel_anim::diagnostics::UltraFadeTraceLabels;
    // The fixture deliberately shares one asset between two catalogue entries.
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    for _ in 0..2 {
        press_shortcut(world, KeyCode::KeyX);
        world.run_schedule(PostUpdate);
        let labels = &world.resource::<UltraFadeTraceLabels>().0;
        assert_eq!(labels.len(), 2);
        for (index, name) in ["first", "second"].into_iter().enumerate() {
            let root = world
                .resource::<StressTestState>()
                .character(index)
                .unwrap();
            assert_eq!(labels[&root], name);
            assert!(world.get::<Name>(root).is_none());
        }
        press_shortcut(world, KeyCode::KeyX);
        world.run_schedule(PostUpdate);
        let labels = &world.resource::<UltraFadeTraceLabels>().0;
        let root = world.resource::<ViewerSelection>().character.unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[&root], "second");
    }
}

#[test]
fn repeated_models_reuse_one_buffer_across_single_and_grid_views() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    // Both catalogue slots use the same model handle.
    let points = demo_model().points.len();
    press_shortcut(world, KeyCode::KeyX);
    assert_hud_voxels(world, 2 * points);
    let cache = world.resource::<VoxelGeometryCache>();
    let (hits, misses, payload) = (cache.hits(), cache.misses(), cache.payload_bytes());
    for (characters, extra_hits) in [(1, 1), (2, 3), (1, 4)] {
        press_shortcut(world, KeyCode::KeyX);
        assert_hud_voxels(world, characters * points);
        let cache = world.resource::<VoxelGeometryCache>();
        assert_eq!(cache.hits(), hits + extra_hits);
        assert_eq!(cache.misses(), misses);
        assert_eq!(cache.payload_bytes(), payload);
    }
}

#[test]
fn space_replays_finished_clips_and_resumes_mid_clip() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let handle = world.get::<AnimationSet>(id).unwrap().0.clone();
    let end = {
        let mut animations = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let clip = &mut animations.get_mut(&handle).unwrap().clips[0];
        clip.looped = false;
        clip.end_time
    };
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_millis(100));
    let space = |world: &mut World| press_shortcut(world, KeyCode::Space);
    for (speed, finish, first_step) in [(1.0, end, 0.1), (-1.0, 0.0, end - 0.1)] {
        let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
        player.speed = speed;
        player.time = finish - speed * 0.05;
        player.playing = true;
        world.run_schedule(Update);
        assert!(!world.get::<AnimationPlayer>(id).unwrap().playing);
        space(world);
        let player = world.get::<AnimationPlayer>(id).unwrap();
        assert!(player.playing);
        assert!((player.time - first_step).abs() < 1e-5);
        space(world);
        assert!(!world.get::<AnimationPlayer>(id).unwrap().playing);
        space(world);
        let player = world.get::<AnimationPlayer>(id).unwrap();
        assert!((player.time - (first_step + speed * 0.1)).abs() < 1e-5);
    }
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "Follow the same players through mode changes and check the exact clamped endpoint"
)]
fn loop_mode_wraps_without_completion_and_carries_through_the_grid() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let single = world.get::<AnimationSet>(id).unwrap().0.clone();
    let grid = world
        .resource::<LoadedCatalog>()
        .animations
        .clone()
        .unwrap();
    let end = {
        let mut animations = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        for handle in [&single, &grid] {
            animations.get_mut(handle).unwrap().clips[0].looped = false;
        }
        animations.get(&single).unwrap().clips[0].end_time
    };
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_millis(100));
    let mut finished = world
        .resource::<Messages<AnimationFinished>>()
        .get_cursor_current();
    let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
    player.time = end - 0.05;
    player.playing = true;
    world.run_schedule(Update);
    assert!(!world.resource::<bevy_voxel_anim::LoopMode>().0);
    assert_eq!(
        finished
            .read(world.resource::<Messages<AnimationFinished>>())
            .count(),
        1
    );

    press_shortcut(world, KeyCode::KeyL);
    assert!(world.resource::<bevy_voxel_anim::LoopMode>().0);
    let player = world.get::<AnimationPlayer>(id).unwrap();
    assert!(player.playing);
    assert!((player.time - 0.1).abs() < 1e-5);
    world.get_mut::<AnimationPlayer>(id).unwrap().time = end - 0.05;
    press_shortcut(world, KeyCode::KeyX);
    assert!(world.resource::<bevy_voxel_anim::LoopMode>().0);
    let mut players = world.query::<&mut AnimationPlayer>();
    assert_eq!(players.iter(world).count(), 2);
    for mut player in players.iter_mut(world) {
        assert!(player.playing);
        assert!((player.time - 0.05).abs() < 1e-5);
        player.time = end - 0.05;
    }
    assert_eq!(
        finished
            .read(world.resource::<Messages<AnimationFinished>>())
            .count(),
        0
    );

    press_shortcut(world, KeyCode::KeyL);
    assert!(!world.resource::<bevy_voxel_anim::LoopMode>().0);
    assert!(
        players
            .iter(world)
            .all(|player| !player.playing && player.time == end)
    );
    assert_eq!(
        finished
            .read(world.resource::<Messages<AnimationFinished>>())
            .count(),
        2
    );
    press_shortcut(world, KeyCode::KeyL);
    assert!(
        players
            .iter(world)
            .all(|player| player.playing && (player.time - 0.1).abs() < 1e-5)
    );
    press_shortcut(world, KeyCode::KeyX);
    assert!(world.resource::<bevy_voxel_anim::LoopMode>().0);
    assert!(players.single(world).unwrap().playing);

    press_shortcut(world, KeyCode::KeyL);
    let mut player = players.single_mut(world).unwrap();
    player.speed = -1.0;
    player.time = 0.05;
    world.run_schedule(Update);
    let player = players.single(world).unwrap();
    assert_eq!((player.time, player.playing), (0.0, false));
    press_shortcut(world, KeyCode::KeyL);
    let player = players.single(world).unwrap();
    assert!(player.playing);
    assert!((player.time - (end - 0.1)).abs() < 1e-5);

    press_shortcut(world, KeyCode::Space);
    let paused_time = players.single(world).unwrap().time;
    press_shortcut(world, KeyCode::KeyL);
    press_shortcut(world, KeyCode::KeyL);
    let player = players.single(world).unwrap();
    assert_eq!((player.time, player.playing), (paused_time, false));
}

#[test]
fn hud_reports_a_failed_selection_and_model_switching_recovers() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let mut empty = demo_model();
    empty.points.clear();
    empty.point_count = 0;
    let empty = world.resource_mut::<Assets<VoxelModelAsset>>().add(empty);
    world.resource_mut::<LoadedCatalog>().models[0].1 = empty;
    let next = |world: &mut World| {
        press_shortcut(world, KeyCode::KeyM);
    };
    next(world);
    assert_eq!(count::<VoxelSpawnFailed>(world), 1);
    let status = status_cells(world);
    assert!(status.iter().any(|s| s == "first"));
    assert!(
        status
            .iter()
            .any(|s| s.contains("No renderable voxels. Choose another model."))
    );
    super::i18n::show_expanded_text(&mut app);
    let world = app.world_mut();
    let status = status_cells(world);
    assert!(
        status
            .iter()
            .any(|s| s.contains("Spåwn") && s.contains("réñðéråblé") && s.contains("Çhöösé")),
        "{status:?}"
    );
    world.init_resource::<super::benchmark::BenchmarkProgress>();
    app.update();
    let world = app.world_mut();
    assert!(status_cells(world).iter().any(|cell| cell == "first"));
    assert!(frame_stats(world).ends_with(" | [Vöxëls: 0 gpu ··]"));
    world.remove_resource::<super::benchmark::BenchmarkProgress>();
    next(world);
    assert_eq!(count::<VoxelSpawnFailed>(world), 0);
    assert_eq!(count::<SkinnedBillboard>(world), 1);
    assert!(
        !status_cells(world)
            .iter()
            .any(|cell| cell.contains("Spåwn"))
    );
}

#[test]
fn missing_clip_translates_in_place_then_a_picker_choice_retries_the_same_model() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let old = world.resource::<ViewerSelection>().character.unwrap();
    world.despawn(old);
    let catalog = world.resource::<LoadedCatalog>();
    let model = catalog.models[1].1.clone();
    let animations = catalog.animations.clone().unwrap();
    let failed = spawn_voxel_character(
        &mut world.commands(),
        model,
        animations,
        "Missing_Clip",
        Transform::IDENTITY,
    );
    world.resource_mut::<ViewerSelection>().character = Some(failed);
    app.update();
    let status = status_cells(app.world_mut());
    assert!(
        status
            .iter()
            .any(|s| s.contains("Clip “Missing_Clip” is missing. Choose another clip.")),
        "{status:?}"
    );
    super::i18n::show_expanded_text(&mut app);
    let world = app.world_mut();
    let status = status_cells(world);
    assert!(
        status
            .iter()
            .any(|s| s.contains("Missing_Clip") && s.contains("mïššïñĝ")),
        "{status:?}"
    );
    assert!(world.get::<VoxelSpawnFailed>(failed).is_some());
    assert_eq!(count::<AnimationPlayer>(world), 0);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::KeyD, "dancing");
    type_key(&mut app, KeyCode::Enter, "");
    app.update();
    let world = app.world_mut();
    let selection = world.resource::<ViewerSelection>();
    assert_eq!(selection.active, 1);
    let player = world
        .get::<AnimationPlayer>(selection.character.unwrap())
        .unwrap();
    assert_eq!(player.clip_name, "dancing, flossing");
    assert_eq!(count::<VoxelSpawnFailed>(world), 0);
    assert!(
        !status_cells(world)
            .iter()
            .any(|s| s.contains("Missing_Clip"))
    );
}

#[test]
fn broad_search_selects_late_rows_and_updates_the_orbit_after_model_changes() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let mut small = demo_model();
    small.rest_pose_center = Vec3::new(0., 8., 0.);
    let small = world.resource_mut::<Assets<VoxelModelAsset>>().add(small);
    let catalog = world.resource::<LoadedCatalog>();
    let animation = catalog.animations.clone().unwrap();
    let original = world.resource::<ViewerSelection>().character.unwrap();
    world.get_mut::<AnimationSet>(original).unwrap().0 = animation.clone();
    {
        let mut animations = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let clips = &mut *animations.get_mut(&animation).unwrap();
        let first = clips.clips[0].clone();
        for i in 0..30 {
            clips
                .name_to_index
                .insert(format!("action{i:02}"), clips.clips.len());
            clips.clips.push(first.clone());
        }
    }
    world
        .resource_mut::<LoadedCatalog>()
        .models
        .push(("tiny".into(), small));
    let select = |world: &mut World, label: &str| {
        press_shortcut(world, KeyCode::KeyF);
        let row = world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .find(|(text, _)| text.as_str() == label)
            .unwrap()
            .1
            .parent();
        world.trigger(bevy::ui_widgets::Activate { entity: row });
        world.run_schedule(PreUpdate);
        world.run_schedule(Update);
        assert!(!world.resource::<super::ui::SearchState>().open);
    };
    let check_center = |world: &mut World, center: Vec3| {
        let camera = world.query_filtered::<&Transform, With<bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera>>()
            .single(world).unwrap();
        assert!(
            camera
                .forward()
                .as_vec3()
                .abs_diff_eq((center - camera.translation).normalize(), 1e-5)
        );
    };
    select(world, "ANIMATION  -  action29");
    assert_eq!(
        world.get::<AnimationPlayer>(original).unwrap().clip_name,
        "action29"
    );
    select(world, "MODEL  -  tiny");
    assert_eq!(world.resource::<ViewerSelection>().active, 2);
    let tiny_center = Vec3::Y * 8.;
    check_center(world, tiny_center);
    let soldier_center = demo_model().rest_pose_center;
    for (key, center) in [
        (KeyCode::KeyK, soldier_center),
        (KeyCode::KeyM, tiny_center),
    ] {
        press_shortcut(world, key);
        check_center(world, center);
    }
    for _ in 0..2 {
        press_shortcut(world, KeyCode::KeyX);
    }
    check_center(world, tiny_center);
    app.update();
    check_center(app.world_mut(), tiny_center);
}

pub(super) fn type_key(app: &mut App, code: KeyCode, text: &str) {
    queue_key(app, code, text, false);
    app.update();
}

// Exercise the real input pipeline while keeping the test's simulation clock fixed.
fn press_shortcut(world: &mut World, code: KeyCode) {
    use bevy::input::ButtonState::{Pressed, Released};
    send_world_key(world, code, "", Pressed, false);
    world.run_schedule(PreUpdate);
    world.run_schedule(Update);
    send_world_key(world, code, "", Released, false);
    world.run_schedule(PreUpdate);
}

fn queue_key(app: &mut App, code: KeyCode, text: &str, repeat: bool) {
    use bevy::input::ButtonState;
    for state in [ButtonState::Pressed, ButtonState::Released] {
        send_key(
            app,
            code,
            text,
            state,
            repeat && state == ButtonState::Pressed,
        );
    }
}

fn send_key(
    app: &mut App,
    code: KeyCode,
    text: &str,
    state: bevy::input::ButtonState,
    repeat: bool,
) {
    send_world_key(app.world_mut(), code, text, state, repeat);
}

pub(super) fn send_world_key(
    world: &mut World,
    code: KeyCode,
    text: &str,
    state: bevy::input::ButtonState,
    repeat: bool,
) {
    use bevy::input::keyboard::{Key, KeyboardInput};
    let window = world
        .query_filtered::<Entity, With<bevy::window::PrimaryWindow>>()
        .single(world)
        .unwrap_or(Entity::PLACEHOLDER);
    world.write_message(KeyboardInput {
        key_code: code,
        logical_key: match code {
            KeyCode::Escape => Key::Escape,
            KeyCode::Backspace => Key::Backspace,
            KeyCode::F11 => Key::F11,
            KeyCode::ArrowLeft => Key::ArrowLeft,
            KeyCode::ArrowRight => Key::ArrowRight,
            KeyCode::ArrowUp => Key::ArrowUp,
            KeyCode::ArrowDown => Key::ArrowDown,
            KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
            KeyCode::Space => Key::Space,
            KeyCode::Tab => Key::Tab,
            KeyCode::Home => Key::Home,
            KeyCode::End => Key::End,
            _ => Key::Character(text.into()),
        },
        text: (!text.is_empty()).then(|| text.into()),
        state,
        repeat,
        window,
    });
}

#[test]
fn colour_action_merges_clicks_and_key_edges_without_repeating() {
    use super::input::Control;
    use bevy::input::ButtonState::{Pressed, Released};
    let mut app = embedded_viewer(App::new());
    let bones = |app: &App| {
        app.world()
            .resource::<bevy_voxel_anim::VoxelRenderSettings>()
            .bone_colors
    };
    assert!(!bones(&app));
    for expected in [true, false] {
        app.world_mut().write_message(Control::Colours);
        app.update();
        assert_eq!(bones(&app), expected);
    }
    send_key(&mut app, KeyCode::KeyC, "c", Pressed, false);
    app.world_mut().write_message(Control::Colours);
    app.update();
    assert!(bones(&app));
    send_key(&mut app, KeyCode::KeyC, "c", Pressed, true);
    app.update();
    assert!(bones(&app));
    send_key(&mut app, KeyCode::KeyC, "c", Released, false);
    app.update();
    type_key(&mut app, KeyCode::KeyC, "c");
    assert!(!bones(&app));
}

#[test]
fn unavailable_colour_clicks_are_discarded() {
    use super::input::Control;
    use bevy::window::PrimaryWindow;
    let mut app = embedded_viewer(App::new());
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let click = |app: &mut App| {
        app.world_mut().write_message(Control::Colours);
        app.update();
        assert!(
            !app.world()
                .resource::<bevy_voxel_anim::VoxelRenderSettings>()
                .bone_colors
        );
    };
    type_key(&mut app, KeyCode::KeyH, "h");
    click(&mut app);
    type_key(&mut app, KeyCode::KeyH, "h");
    type_key(&mut app, KeyCode::KeyF, "f");
    click(&mut app);
    type_key(&mut app, KeyCode::Escape, "");
    app.update();
    app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
    click(&mut app);
    app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
    app.update();
    app.world_mut()
        .init_resource::<super::benchmark::BenchmarkProgress>();
    click(&mut app);
    app.world_mut()
        .remove_resource::<super::benchmark::BenchmarkProgress>();
    app.update();
    assert!(
        !app.world()
            .resource::<bevy_voxel_anim::VoxelRenderSettings>()
            .bone_colors
    );
}

#[test]
fn hovering_tools_blocks_grid_scroll_but_keeps_keyboard_movement() {
    use bevy::camera_controller::free_camera::FreeCameraState;
    use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy::picking::hover::Hovered;
    let mut app = viewer_with_catalog();
    type_key(&mut app, KeyCode::KeyX, "x");
    let panel = app
        .world_mut()
        .spawn((super::ui::ToolPanel, Hovered(true)))
        .id();
    let state = |world: &mut World| {
        let camera = world.query::<&FreeCameraState>().single(world).unwrap();
        (camera.speed_multiplier, camera.velocity)
    };
    let scroll = MouseWheel {
        phase: bevy::input::touch::TouchPhase::Moved,
        unit: MouseScrollUnit::Line,
        x: 0.,
        y: 1.,
        window: Entity::PLACEHOLDER,
    };
    let initial = state(app.world_mut()).0;
    app.world_mut().write_message(scroll);
    app.update();
    assert!((state(app.world_mut()).0 - initial).abs() < f32::EPSILON);
    send_world_key(
        app.world_mut(),
        KeyCode::KeyW,
        "w",
        bevy::input::ButtonState::Pressed,
        false,
    );
    app.update();
    assert!(state(app.world_mut()).1.length_squared() > 0.);
    app.world_mut().entity_mut(panel).insert(Hovered(false));
    app.world_mut().write_message(scroll);
    app.update();
    assert!(state(app.world_mut()).0 > initial);
}

#[test]
fn orbit_keys_held_across_search_wait_for_a_fresh_press() {
    use bevy::input::ButtonState::{Pressed, Released};
    let mut app = viewer_with_catalog();
    let motion = |app: &App| app.world().resource::<super::input::Frame>().horizontal;
    send_world_key(app.world_mut(), KeyCode::KeyA, "a", Pressed, false);
    app.update();
    assert!(motion(&app) < 0.);
    type_key(&mut app, KeyCode::KeyF, "f");
    assert!(app.world().resource::<super::ui::SearchState>().open);
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);
    type_key(&mut app, KeyCode::Escape, "");
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);
    send_world_key(app.world_mut(), KeyCode::KeyA, "a", Released, false);
    app.update();
    send_world_key(app.world_mut(), KeyCode::KeyA, "a", Pressed, false);
    app.update();
    assert!(motion(&app) < 0.);
    assert_eq!(super::input::Control::Next.shortcut(), "N / ArrowRight");
}

#[test]
fn clip_aliases_coalesce_and_modal_edges_do_not_dispatch() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let handle = world
        .query::<&AnimationSet>()
        .single(world)
        .unwrap()
        .0
        .clone();
    {
        let mut assets = app
            .world_mut()
            .resource_mut::<Assets<VoxelAnimationAsset>>();
        let mut data = assets.get_mut(&handle).unwrap();
        data.clips = vec![data.clips[0].clone(); 3];
        data.name_to_index = ["0", "1", "2"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| (name.into(), i))
            .collect();
    }
    let clip = |world: &mut World| {
        world
            .query::<&AnimationPlayer>()
            .single(world)
            .unwrap()
            .clip_name
            .clone()
    };
    queue_key(&mut app, KeyCode::KeyN, "n", false);
    type_key(&mut app, KeyCode::ArrowRight, "");
    assert_eq!(clip(app.world_mut()), "1");
    type_key(&mut app, KeyCode::ArrowLeft, "");
    assert_eq!(clip(app.world_mut()), "0");
    queue_key(&mut app, KeyCode::KeyF, "f", false);
    type_key(&mut app, KeyCode::KeyN, "n");
    queue_key(&mut app, KeyCode::Escape, "", false);
    type_key(&mut app, KeyCode::KeyP, "p");
    assert_eq!(clip(app.world_mut()), "0");
}

#[test]
fn fullscreen_shortcut_fires_once_and_remembers_resized_window() {
    use bevy::input::ButtonState::{Pressed, Released};
    use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

    let mut app = embedded_viewer(App::new());
    let fullscreen = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
    let id = app
        .world_mut()
        .spawn((
            Window {
                mode: fullscreen,
                focused: true,
                ..default()
            },
            PrimaryWindow,
        ))
        .id();
    app.update();
    let window = |app: &App| {
        let window = app.world().get::<Window>(id).unwrap();
        (window.mode, window.physical_size())
    };
    send_key(&mut app, KeyCode::F11, "", Pressed, false);
    app.update();
    assert_eq!(window(&app), (WindowMode::Windowed, UVec2::new(1280, 720)));
    app.update();
    send_key(&mut app, KeyCode::F11, "", Pressed, true);
    app.update();
    assert_eq!(window(&app).0, WindowMode::Windowed);
    send_key(&mut app, KeyCode::F11, "", Released, false);
    app.update();
    app.world_mut()
        .get_mut::<Window>(id)
        .unwrap()
        .resolution
        .set_physical_resolution(925, 617);
    type_key(&mut app, KeyCode::F11, "");
    assert_eq!(window(&app).0, fullscreen);
    app.update();
    app.world_mut()
        .get_mut::<Window>(id)
        .unwrap()
        .resolution
        .set_physical_resolution(1920, 1080);
    type_key(&mut app, KeyCode::F11, "");
    assert_eq!(window(&app), (WindowMode::Windowed, UVec2::new(925, 617)));
}

#[test]
fn fullscreen_shortcut_respects_modal_focus_and_timed_runs() {
    use bevy::window::{PrimaryWindow, WindowMode};
    let mut app = embedded_viewer(App::new());
    let id = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.update();
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::F11, "");
    assert!(app.world().resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::Escape, "");
    let mode = |app: &App| app.world().get::<Window>(id).unwrap().mode;
    assert_eq!(mode(&app), WindowMode::Windowed);
    app.world_mut().get_mut::<Window>(id).unwrap().focused = false;
    send_key(
        &mut app,
        KeyCode::F11,
        "",
        bevy::input::ButtonState::Pressed,
        false,
    );
    app.update();
    app.world_mut().get_mut::<Window>(id).unwrap().focused = true;
    app.update();
    assert_eq!(mode(&app), WindowMode::Windowed);
    send_key(
        &mut app,
        KeyCode::F11,
        "",
        bevy::input::ButtonState::Released,
        false,
    );
    app.update();
    app.world_mut()
        .init_resource::<super::benchmark::BenchmarkProgress>();
    type_key(&mut app, KeyCode::F11, "");
    assert_eq!(mode(&app), WindowMode::Windowed);
}

#[test]
fn picker_keyboard_focus_tracks_filtered_rows_until_confirmed() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let mut catalog = world.resource_mut::<LoadedCatalog>();
    let model = catalog.models[0].1.clone();
    // The non-matching model sorts between the two matching rows.
    catalog.models = ["alpha dog", "beta cat", "gamma dog"]
        .map(|name| (name.into(), model.clone()))
        .into();
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::KeyD, "dog");
    assert_eq!(app.world().resource::<ViewerSelection>().active, 1);

    queue_key(&mut app, KeyCode::ArrowDown, "", true);
    app.update();
    assert_eq!(app.world().resource::<ViewerSelection>().active, 1);
    type_key(&mut app, KeyCode::NumpadEnter, "");
    assert_eq!(app.world().resource::<ViewerSelection>().active, 2);
    assert!(!app.world().resource::<super::ui::SearchState>().open);

    // A query edit and confirmation in the same frame must resolve the new matches.
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::KeyG, "gamma");
    for _ in 0..5 {
        queue_key(&mut app, KeyCode::Backspace, "", false);
    }
    queue_key(&mut app, KeyCode::KeyD, "dog", false);
    queue_key(&mut app, KeyCode::ArrowUp, "", false);
    queue_key(&mut app, KeyCode::Enter, "", false);
    app.update();
    assert_eq!(app.world().resource::<ViewerSelection>().active, 0);
    assert!(!app.world().resource::<super::ui::SearchState>().open);
}

#[test]
fn picker_empty_query_and_no_matches_require_a_highlight_to_confirm() {
    let mut app = viewer_with_catalog();
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Enter, "");
    assert!(app.world().resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::KeyZ, "z");
    type_key(&mut app, KeyCode::ArrowDown, "");
    type_key(&mut app, KeyCode::Enter, "");
    assert!(app.world().resource::<super::ui::SearchState>().open);

    type_key(&mut app, KeyCode::Backspace, "");
    type_key(&mut app, KeyCode::Enter, "");
    assert!(app.world().resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::ArrowDown, "");
    type_key(&mut app, KeyCode::Escape, "");
    assert_eq!(app.world().resource::<ViewerSelection>().active, 1);

    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::KeyF, "fir");
    type_key(&mut app, KeyCode::Enter, "");
    assert_eq!(app.world().resource::<ViewerSelection>().active, 0);

    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::ArrowUp, "");
    type_key(&mut app, KeyCode::Enter, "");
    assert_eq!(app.world().resource::<ViewerSelection>().active, 1);
}

#[test]
fn picker_reuses_rows_and_ignores_hidden_choices() {
    let mut app = viewer_with_catalog();
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    let row = |world: &mut World, name: &str| {
        world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .find(|(text, _)| text.as_str() == name)
            .unwrap()
            .1
            .parent()
    };
    let first = row(world, "MODEL  -  first");
    let second = row(world, "MODEL  -  second");
    type_key(&mut app, KeyCode::KeyF, "FiR");
    let world = app.world_mut();
    assert_eq!(world.get::<Node>(first).unwrap().display, Display::Flex);
    assert_eq!(world.get::<Node>(second).unwrap().display, Display::None);
    world.trigger(bevy::ui_widgets::Activate { entity: second });
    app.update();
    let world = app.world_mut();
    assert!(world.resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::KeyZ, "z");
    let world = app.world_mut();
    assert_eq!(world.get::<Node>(first).unwrap().display, Display::None);
    assert!(
        world
            .query::<(&Text, &Node)>()
            .iter(world)
            .any(|(text, node)| text.as_str() == "No matches" && node.display == Display::Flex)
    );
    type_key(&mut app, KeyCode::Escape, "");
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    assert_eq!(row(world, "MODEL  -  first"), first);
    assert_eq!(world.get::<Node>(second).unwrap().display, Display::Flex);
}

#[test]
fn benchmark_progress_keeps_the_model_and_counters_visible() {
    use super::benchmark::Phase;
    let mut app = viewer_with_catalog();
    app.update();
    let mut progress = super::benchmark::BenchmarkProgress::default();
    for (phase, current, total, stage) in [
        (Phase::PlayingWarmup, 1, 30, "Playing warmup [1/30]"),
        (Phase::Playing, 83, 250, "Playing [83/250]"),
        (Phase::Paused, 1, 250, "Paused [1/250]"),
        (Phase::Transitions, 2, 3, "Grid transitions [2/3]"),
    ] {
        progress.phase = phase;
        progress.current = current;
        progress.total = total;
        app.insert_resource(progress);
        app.update();
        let world = app.world_mut();
        let text = frame_stats(world);
        let cells = status_cells(world);
        assert_eq!(cells[..3], ["Model:", "[2/2] second", "Clip:"]);
        assert!(text.contains(" | Voxels: 2,009 gpu"));
        assert!(
            cells
                .iter()
                .any(|cell| cell.trim_end() == format!("Benchmark: Quick\n{stage}"))
        );
        assert!(text.contains("FPS: "));
        progress = world.remove_resource().unwrap();
    }
}

#[test]
fn hud_rows_are_stable_across_frame_times_and_refresh_after_hiding() {
    let mut app = viewer_with_catalog();
    let hud = |world: &mut World| {
        let visibility = world
            .query_filtered::<&Visibility, With<super::ui::Status>>()
            .single(world)
            .unwrap();
        let visible = *visibility;
        let (_, node, timing_visibility, parent) = world
            .query_filtered::<(&Text, &Node, &Visibility, Option<&ChildOf>), With<super::ui::FrameStats>>()
            .single(world).unwrap();
        assert!(parent.is_none());
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!((node.left, node.bottom), (px(12), px(8)));
        assert_eq!(*timing_visibility, visible);
        (frame_stats(world), visible)
    };
    app.update();
    let (before, _) = hud(app.world_mut());
    let initial_cells = status_cells(app.world_mut());
    let mut smaller = demo_model();
    let smaller_count = smaller.points.len() / 2;
    smaller.points.truncate(smaller_count);
    smaller.point_count = smaller.points.len();
    let world = app.world_mut();
    let smaller = world.resource_mut::<Assets<VoxelModelAsset>>().add(smaller);
    world.resource_mut::<LoadedCatalog>().models[0].1 = smaller;
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(100),
    ));
    app.update();
    let (after, _) = hud(app.world_mut());
    assert_ne!(before, after);
    let cells = status_cells(app.world_mut());
    assert_eq!(cells[..3], ["Model:", "[2/2] second", "Clip:"]);
    assert!(cells[3].starts_with('['));
    assert!(after.ends_with(" | Voxels: 2,009 gpu"));
    assert_eq!(initial_cells, cells);
    type_key(&mut app, KeyCode::KeyH, "h");
    assert_eq!(hud(app.world_mut()).1, Visibility::Hidden);
    type_key(&mut app, KeyCode::KeyM, "m");
    type_key(&mut app, KeyCode::KeyC, "c");
    type_key(&mut app, KeyCode::Space, " ");
    type_key(&mut app, KeyCode::KeyH, "h");
    let (_, visibility) = hud(app.world_mut());
    assert_eq!(visibility, Visibility::Inherited);
    assert_eq!(
        status_cells(app.world_mut())[..2],
        ["Model:", "[1/2] first"]
    );
    assert_hud_voxels(app.world_mut(), smaller_count);
    assert!(
        status_cells(app.world_mut())
            .iter()
            .all(|s| !s.contains("(paused)"))
    );
    assert!(
        app.world()
            .resource::<bevy_voxel_anim::VoxelRenderSettings>()
            .bone_colors
    );
}

#[test]
fn grid_search_switches_every_player_and_keeps_the_clip_on_exit() {
    use bevy::camera_controller::free_camera::FreeCameraState;
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let handle = world
        .resource::<LoadedCatalog>()
        .animations
        .clone()
        .unwrap();
    {
        let mut assets = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let mut animation = assets.get_mut(&handle).unwrap();
        let clip = animation.clips[0].clone();
        animation.clips.push(clip);
        animation.name_to_index.insert("wave".into(), 1);
    }
    type_key(&mut app, KeyCode::KeyX, "x");
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    assert!(
        !world
            .query::<&FreeCameraState>()
            .single(world)
            .unwrap()
            .enabled
    );
    assert!(
        !world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.starts_with("MODEL  -"))
    );
    type_key(&mut app, KeyCode::KeyW, "w");
    type_key(&mut app, KeyCode::Enter, "");
    let world = app.world_mut();
    assert!(!world.resource::<super::ui::SearchState>().open);
    assert!(
        world
            .query::<&FreeCameraState>()
            .single(world)
            .unwrap()
            .enabled
    );
    assert_eq!(count::<AnimationPlayer>(world), 2);
    for player in world.query::<&AnimationPlayer>().iter(world) {
        assert_eq!(player.clip_name, "wave");
        assert!(player.playing);
    }
    type_key(&mut app, KeyCode::KeyX, "x");
    let world = app.world_mut();
    assert_eq!(
        world
            .query::<&AnimationPlayer>()
            .single(world)
            .unwrap()
            .clip_name,
        "wave"
    );
}

#[test]
fn typing_xmas_keeps_the_picker_open_until_escape() {
    let mut app = viewer_with_catalog();
    for (code, text) in [
        (KeyCode::KeyF, "f"),
        (KeyCode::KeyX, "x"),
        (KeyCode::KeyM, "m"),
        (KeyCode::KeyA, "a"),
        (KeyCode::KeyS, "s"),
    ] {
        type_key(&mut app, code, text);
    }
    let world = app.world_mut();
    assert!(world.resource::<super::ui::SearchState>().open);
    assert!(
        world
            .query::<&bevy::text::EditableText>()
            .iter(world)
            .any(|text| text.value() == "xmas")
    );
    assert!(*world.resource::<super::ViewerMode>() == super::ViewerMode::SingleModel);
    assert_eq!(world.resource::<ViewerSelection>().active, 1);
    type_key(&mut app, KeyCode::Escape, "");
    assert!(!app.world().resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::KeyX, "x");
    assert!(*app.world().resource::<super::ViewerMode>() == super::ViewerMode::StressTest);
}

#[expect(clippy::float_cmp, reason = "Check the exact configured far plane")]
fn assert_viewer_camera(world: &mut World, grid_size: Option<usize>) {
    use bevy::camera::visibility::RenderLayers;
    assert_eq!(
        world.resource::<ClearColor>().0,
        Color::srgb(0.1, 0.1, 0.12)
    );
    let far = grid_size.map_or(1000.0, |n| {
        super::stress_test::Grid::new(n).camera_distance() * 4.0
    });
    let (camera, projection, layers) = world
        .query_filtered::<(&Camera, &Projection, Option<&RenderLayers>), With<Camera3d>>()
        .single(world)
        .expect("one scene camera for voxel draws");
    assert!(matches!(camera.clear_color, ClearColorConfig::Default));
    assert!(layers.is_none());
    let Projection::Perspective(p) = projection else {
        panic!("expected perspective")
    };
    assert_eq!(p.far, far);
    let mut draws = world.query_filtered::<Option<&RenderLayers>, With<SkinnedBillboard>>();
    assert_eq!(draws.iter(world).count(), grid_size.unwrap_or(1));
    assert!(draws.iter(world).all(|layers| layers.is_none()));
}

#[test]
fn automated_grid_requests_coalesce_and_never_write_keyboard_state() {
    let mut app = viewer_with_catalog();
    app.init_resource::<super::benchmark::BenchmarkProgress>();
    type_key(&mut app, KeyCode::KeyX, "x");
    assert_eq!(count::<SkeletonData>(app.world_mut()), 1);
    for expected in [2, 1] {
        app.world_mut().write_message(super::ToggleGrid);
        app.world_mut().write_message(super::ToggleGrid);
        app.update();
        assert_eq!(count::<SkeletonData>(app.world_mut()), expected);
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.just_pressed(KeyCode::KeyX) && !keys.pressed(KeyCode::KeyX));
    }
}

#[test]
fn grid_resets_the_orbit_near_plane_before_rendering() {
    use bevy::camera::CameraProjection;
    use bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;

    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let (camera, mut orbit) = world
        .query::<(Entity, &mut PanOrbitCamera)>()
        .single_mut(world)
        .unwrap();
    // A distant orbit left the first grid visit clipping at 761 units.
    orbit.last_anchor_depth = -15_220.0;
    world.run_schedule(PreUpdate);
    assert!(
        matches!(world.get::<Projection>(camera), Some(Projection::Perspective(p)) if p.near > 760.0)
    );

    for _ in 0..2 {
        press_shortcut(world, KeyCode::KeyX);
        let Some(Projection::Perspective(p)) = world.get::<Projection>(camera) else {
            panic!("expected perspective");
        };
        assert!((p.near - 0.1).abs() < f32::EPSILON);
        // A point halfway through the default fade must survive depth clipping.
        let clip = p.get_clip_from_view() * Vec4::new(0., 0., -22.5, 1.);
        assert!(0. < clip.z && clip.z <= clip.w);
        press_shortcut(world, KeyCode::KeyX);
    }
}

#[test]
fn viewer_loads_fallback_and_round_trips_the_grid() {
    let mut app = viewer_with_catalog();
    app.update();
    let world = app.world_mut();
    let points_per_character = demo_model().points.len();
    assert_hud_voxels(world, points_per_character);
    assert_viewer_camera(world, None);
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
    player.playing = false;
    player.time = 0.75;
    player.speed = -0.5;
    for expected in [2, 1, 2, 1] {
        let world = app.world_mut();
        press_shortcut(world, KeyCode::KeyX);
        assert_viewer_camera(world, (expected == 2).then_some(expected));
        assert_eq!(count::<SkeletonData>(world), expected);
        assert_eq!(count::<SkinnedBillboard>(world), expected);
        assert_hud_voxels(world, expected * points_per_character);
        assert_eq!(world.resource::<ViewerSelection>().active, 1);
        assert_eq!(
            count::<bevy::camera_controller::free_camera::FreeCamera>(world),
            usize::from(expected == 2)
        );
        assert_eq!(
            count::<bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera>(world),
            usize::from(expected == 1)
        );
        for player in world.query::<&AnimationPlayer>().iter(world) {
            assert_eq!(player.clip_name, "dancing, flossing");
            assert_eq!(
                (player.playing, player.time, player.speed),
                (false, 0.75, -0.5)
            );
        }
    }
}

#[test]
#[ignore = "requires an installed copy of RWR, optionally specified with RWR_DIR"]
fn installed_catalog_and_grid() {
    let mut app = App::new();
    let path = std::env::var_os("RWR_DIR").map(std::path::PathBuf::from);
    rwr_catalog::integration::configure_rwr_source(&mut app, path.as_deref());
    exercise_catalogue(app);
}

#[test]
#[ignore = "requires installed RWR packages, Workshop optional"]
#[expect(
    clippy::print_stdout,
    reason = "Report installed catalogue checks and measurements under --nocapture"
)]
fn installed_package_viewer_and_grid() {
    use rwr_catalog::{PackageIndex, discovery::DiscoveryOptions, integration::PackageRequest};
    let discovery = DiscoveryOptions {
        rwr_dir: std::env::var_os("RWR_DIR").map(Into::into),
        ..default()
    };
    let index = PackageIndex::new(&discovery.discover().unwrap()).unwrap();
    for (key, library) in [
        (None, None),
        (Some("game/vanilla.winter"), Some("game/vanilla")),
        (Some("game/ww2_base"), None),
        (Some("workshop/2263465540/running_from_exterminatus"), None),
    ] {
        if let Some(key) = key
            && !index.packages().iter().any(|p| p.key.as_str() == key)
        {
            println!("Skipping absent package {key}");
            continue;
        }
        let mut app = App::new();
        PackageRequest {
            discovery: discovery.clone(),
            package: key.map(str::to_owned),
            animations_from: library.map(str::to_owned),
        }
        .configure(&mut app)
        .unwrap();
        exercise_catalogue(app);
    }
}

fn start_viewer(app: App) -> App {
    let mut app = core_app(app);
    app.add_message::<bevy::window::RequestRedraw>()
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::gizmos::GizmoPlugin,
            ViewerPlugin,
        ));
    app.finish();
    app.cleanup();
    app
}

pub(super) fn external_viewer(app: App) -> App {
    let mut app = start_viewer(app);
    let candidates = app
        .world()
        .resource::<rwr_catalog::integration::DiscoveredRwrFiles>()
        .models()
        .len();
    assert!(candidates > 0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app
        .world()
        .resource::<ViewerSelection>()
        .character
        .is_none()
    {
        app.update();
        assert!(
            std::time::Instant::now() < deadline,
            "no external character"
        );
        std::thread::yield_now();
    }
    app
}

#[expect(
    clippy::print_stdout,
    reason = "Report installed catalogue checks and measurements under --nocapture"
)]
fn assert_point_page(world: &mut World, models: usize, points: usize) {
    let mut draws = world.query::<&bevy_voxel_anim::BillboardBuffers>();
    let poses = draws.iter(world).next().unwrap().poses.id();
    let mut ranges = draws
        .iter(world)
        .map(|draw| {
            assert_eq!(draw.poses.id(), poses);
            &draw.points
        })
        .collect::<Vec<_>>();
    ranges.sort_by_key(|range| range.point_offset());
    assert_eq!(ranges.len(), models);
    let id = ranges[0].id();
    let mut end = 0;
    for range in ranges {
        assert_eq!(range.id(), id);
        assert_eq!(range.point_offset() as usize, end);
        end += range.point_count();
    }
    assert_eq!(end, points);
    let page = world.resource::<Assets<ShaderBuffer>>().get(id).unwrap();
    assert!(page.buffer_size() >= (points as u64) * 8);
    println!(
        "One pose buffer, one point page, {models} ranges, {} bytes reserved",
        page.buffer_size()
    );
}

#[expect(
    clippy::print_stdout,
    reason = "Report installed catalogue checks and measurements under --nocapture"
)]
fn exercise_catalogue(app: App) {
    let mut app = external_viewer(app);
    let candidates = app
        .world()
        .resource::<rwr_catalog::integration::DiscoveredRwrFiles>()
        .models()
        .len();
    if let Some(pair) = app
        .world()
        .get_resource::<rwr_catalog::integration::ActivePackage>()
    {
        let key = pair.package.to_string();
        let library = pair.library.to_string();
        type_key(&mut app, KeyCode::KeyF, "f");
        type_key(&mut app, KeyCode::Tab, "");
        type_key(&mut app, KeyCode::KeyA, &key);
        let world = app.world_mut();
        assert_eq!(
            status_cells(world)[..5],
            ["Package:", &key, "Animations:", &library, "Model:"]
        );
        type_key(&mut app, KeyCode::Enter, "");
        assert!(app.world().resource::<super::ui::SearchState>().open);
        type_key(&mut app, KeyCode::Escape, "");
    }
    let world = app.world_mut();
    assert_eq!(count::<DemoCharacter>(world), 0);
    let catalog = world.resource::<LoadedCatalog>();
    let count_models = catalog.models.len();
    let index = world.resource::<ViewerSelection>().active;
    let animations = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .get(catalog.animations.as_ref().unwrap())
        .unwrap();
    println!(
        "Loaded {count_models}/{candidates} models and {} clips, selected {}",
        animations.clips.len(),
        catalog.models[index].0
    );
    assert!(!animations.clips.is_empty());
    assert!(count_models > 0);
    let models = world.resource::<Assets<VoxelModelAsset>>();
    let single_total = models.get(&catalog.models[index].1).unwrap().points.len();
    let grid_total: usize = catalog
        .models
        .iter()
        .map(|(_, handle)| models.get(handle).unwrap().points.len())
        .sum();
    let mut warmed = None;
    for (grid, partial) in [(true, false), (false, false), (true, true), (false, true)] {
        if partial {
            world.insert_resource(super::PartialGrid);
        }
        let expected = if grid { count_models } else { 1 };
        press_shortcut(world, KeyCode::KeyX);
        assert_viewer_camera(world, grid.then_some(count_models));
        assert_eq!(count::<SkeletonData>(world), expected);
        assert_eq!(count::<SkinnedBillboard>(world), expected);
        assert_hud_voxels(world, if grid { grid_total } else { single_total });
        if grid {
            assert_point_page(world, count_models, grid_total);
        }
        let cache = world.resource::<VoxelGeometryCache>();
        assert_eq!(
            cache.misses(),
            *warmed.get_or_insert_with(|| cache.misses())
        );
    }
    let cache = world.resource::<VoxelGeometryCache>();
    let payload = cache.payload_bytes();
    assert_eq!(cache.len(), count_models);
    assert_eq!(cache.point_count(), grid_total);
    println!("Grid and single-view cache: {grid_total} points, {payload} bytes");
    // Every catalogue model was prepared during the first grid visit.
    for key in [KeyCode::KeyM, KeyCode::KeyK, KeyCode::KeyM, KeyCode::KeyK] {
        press_shortcut(world, key);
        let cache = world.resource::<VoxelGeometryCache>();
        assert_eq!(Some(cache.misses()), warmed);
        assert_eq!(cache.payload_bytes(), payload);
    }
    assert_eq!(world.resource::<ViewerSelection>().active, index);
}

#[test]
fn f12_respects_viewer_state_and_cleans_up_after_timeout() {
    use super::{ViewerMode, benchmark::BenchmarkProgress, photo::Notice, ui::SearchState};
    use crate::plugins::photographrwr::{capture::PhotoDraws, shutdown::Preparation};
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    // The minimal app omits RenderPlugin and its required camera components.
    let camera = world
        .query_filtered::<Entity, With<Camera>>()
        .single(world)
        .unwrap();
    world.entity_mut(camera).insert(Msaa::Sample4);
    world
        .query::<&mut Camera>()
        .single_mut(world)
        .unwrap()
        .viewport = Some(bevy::camera::Viewport {
        physical_size: UVec2::new(640, 360),
        ..default()
    });
    let photograph = |world: &mut World| {
        world.write_message(super::input::Control::Photo);
        world.run_schedule(PreUpdate);
        world.run_schedule(Last);
    };
    world.resource_mut::<SearchState>().open = true;
    photograph(world);
    assert!(!world.contains_resource::<PhotoDraws>());
    world.resource_mut::<SearchState>().open = false;
    world
        .resource_mut::<rwr_catalog::integration::CatalogLoading>()
        .finished = false;
    photograph(world);
    assert!(!world.contains_resource::<PhotoDraws>());
    world
        .resource_mut::<rwr_catalog::integration::CatalogLoading>()
        .finished = true;
    *world.resource_mut::<ViewerMode>() = ViewerMode::StressTest;
    photograph(world);
    assert!(!world.contains_resource::<PhotoDraws>());
    *world.resource_mut::<ViewerMode>() = ViewerMode::SingleModel;
    world.init_resource::<BenchmarkProgress>();
    photograph(world);
    assert!(!world.contains_resource::<PhotoDraws>());
    world.remove_resource::<BenchmarkProgress>();
    photograph(world);
    let draws = world.resource::<PhotoDraws>();
    assert_eq!(draws.size, UVec2::new(640, 360));
    let billboard = draws.billboard;
    world.run_schedule(Last);
    assert_eq!(world.resource::<PhotoDraws>().billboard, billboard);
    assert_eq!(count::<bevy_voxel_anim::BillboardDraw>(world), 2);
    world.init_resource::<Assets<Image>>();
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    assert!(!world.resource::<SearchState>().open);
    world.resource_mut::<Preparation>().expire();
    world.run_schedule(Last);
    assert!(
        world
            .resource::<Notice>()
            .result
            .as_ref()
            .unwrap_err()
            .diagnostic()
            .contains("timed out")
    );
    assert_eq!(count::<bevy_voxel_anim::BillboardDraw>(world), 1);
    assert!(!world.contains_resource::<PhotoDraws>());
    assert!(!world.contains_resource::<Preparation>());
}

#[test]
fn viewer_shortcuts_share_actions_and_grid_capture_releases_on_search() {
    use super::input::{Control, Dialog};
    use bevy::input::ButtonState;
    use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
    let mut app = viewer_with_catalog();
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let lock = |app: &App| app.world().get::<CursorOptions>(window).unwrap().grab_mode;
    app.update();
    app.world_mut().write_message(Control::Search);
    app.update();
    assert!(app.world().resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::Escape, "");
    type_key(&mut app, KeyCode::F1, "");
    assert!(matches!(*app.world().resource::<Dialog>(), Dialog::Help));
    type_key(&mut app, KeyCode::KeyH, "h");
    assert!(app.world().resource::<AnimationViewer>().show_ui);
    type_key(&mut app, KeyCode::Escape, "");
    assert!(matches!(*app.world().resource::<Dialog>(), Dialog::Closed));
    type_key(&mut app, KeyCode::KeyX, "x");
    app.update();
    type_key(&mut app, KeyCode::KeyM, "m");
    assert_eq!(lock(&app), CursorGrabMode::Locked);
    type_key(&mut app, KeyCode::Escape, "");
    assert_eq!(lock(&app), CursorGrabMode::None);
    type_key(&mut app, KeyCode::Enter, "");
    type_key(&mut app, KeyCode::KeyM, "m");
    assert_eq!(lock(&app), CursorGrabMode::Locked);
    type_key(&mut app, KeyCode::KeyM, "m");
    assert_eq!(lock(&app), CursorGrabMode::None);
    let mouse = |app: &mut App, state| {
        app.world_mut()
            .write_message(bevy::input::mouse::MouseButtonInput {
                button: MouseButton::Right,
                state,
                window,
            });
        app.update();
    };
    mouse(&mut app, ButtonState::Pressed);
    assert_eq!(lock(&app), CursorGrabMode::Locked);
    mouse(&mut app, ButtonState::Released);
    assert_eq!(lock(&app), CursorGrabMode::None);
    type_key(&mut app, KeyCode::KeyM, "m");
    type_key(&mut app, KeyCode::KeyF, "f");
    assert_eq!(lock(&app), CursorGrabMode::None);
}

#[test]
fn movement_scales_with_time_and_opposite_inputs_cancel() {
    use super::input::Frame;
    use bevy::input::ButtonState::Pressed;
    for rate in [20., 120.] {
        let mut app = viewer_with_catalog();
        let dt = 1. / rate;
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f32(dt),
        ));
        for key in [KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyQ, KeyCode::KeyW] {
            send_world_key(app.world_mut(), key, "", Pressed, false);
        }
        app.update();
        let frame = app.world().resource::<Frame>();
        assert!(frame.horizontal.abs() < f32::EPSILON);
        assert!((frame.vertical - dt).abs() < 1e-6);
        assert!((frame.forward - dt).abs() < 1e-6);
    }
}

#[test]
fn held_help_key_never_dismisses_its_own_dialog_in_either_view() {
    use super::input::Dialog;
    use bevy::input::ButtonState::{Pressed, Released};
    let mut app = viewer_with_catalog();
    for _ in 0..2 {
        send_world_key(app.world_mut(), KeyCode::F1, "", Pressed, false);
        for _ in 0..4 {
            app.update();
            assert!(*app.world().resource::<Dialog>() == Dialog::Help);
        }
        send_world_key(app.world_mut(), KeyCode::F1, "", Released, false);
        app.update();
        type_key(&mut app, KeyCode::Escape, "");
        assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
        type_key(&mut app, KeyCode::KeyX, "x");
        app.update();
    }
}

#[test]
fn quit_requires_a_fresh_y_in_an_open_dialog_in_both_views() {
    use super::{
        ViewerMode,
        input::{Dialog, Frame},
    };
    use bevy::input::ButtonState::{Pressed, Released};

    for mode in [ViewerMode::SingleModel, ViewerMode::StressTest] {
        let mut app = viewer_with_catalog();
        if mode == ViewerMode::StressTest {
            type_key(&mut app, KeyCode::KeyX, "x");
            app.update();
        }
        type_key(&mut app, KeyCode::KeyH, "h");
        for code in [
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Space,
            KeyCode::Escape,
            KeyCode::KeyX,
            KeyCode::F12,
            KeyCode::KeyF,
            KeyCode::KeyH,
            KeyCode::Tab,
            KeyCode::KeyW,
        ] {
            type_key(&mut app, KeyCode::Escape, "");
            assert!(*app.world().resource::<Dialog>() == Dialog::ConfirmQuit);
            type_key(&mut app, code, "");
            assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
            assert!(!app.world().resource::<Frame>().interactive);
            app.update();
            assert!(app.world().resource::<Frame>().interactive);
            assert!(!app.world().resource::<AnimationViewer>().show_ui);
            assert!(!app.world().resource::<super::ui::SearchState>().open);
            assert!(*app.world().resource::<ViewerMode>() == mode);
            assert_eq!(app.should_exit(), None);
        }

        send_key(&mut app, KeyCode::KeyY, "y", Pressed, false);
        send_key(&mut app, KeyCode::Escape, "", Pressed, false);
        app.update();
        for code in [KeyCode::Escape, KeyCode::KeyY] {
            send_key(&mut app, code, "", Pressed, true);
            app.update();
            send_key(&mut app, code, "", Released, false);
            app.update();
            assert!(*app.world().resource::<Dialog>() == Dialog::ConfirmQuit);
            assert_eq!(app.should_exit(), None);
        }
        queue_key(&mut app, KeyCode::KeyY, "y", false);
        type_key(&mut app, KeyCode::Enter, "");
        assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
        assert_eq!(app.should_exit(), None);
        type_key(&mut app, KeyCode::Escape, "");
        type_key(&mut app, KeyCode::KeyY, "y");
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }
}

#[test]
fn quit_respects_existing_modal_ownership_and_timed_runs() {
    use super::input::Dialog;

    let mut app = viewer_with_catalog();
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Escape, "");
    assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
    for dialog in [Dialog::Help, Dialog::Languages] {
        app.insert_resource(dialog);
        type_key(&mut app, KeyCode::Escape, "");
        assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
    }
    app.init_resource::<super::benchmark::BenchmarkProgress>();
    type_key(&mut app, KeyCode::Escape, "");
    type_key(&mut app, KeyCode::KeyY, "y");
    assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
    assert_eq!(app.should_exit(), None);
}

#[test]
fn losing_focus_cancels_orbit_clicks_and_grid_capture_until_fresh_input() {
    use super::input::{Control, Frame};
    use bevy::input::{
        ButtonState::{Pressed, Released},
        mouse::MouseButtonInput,
    };
    use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
    let mut app = viewer_with_catalog();
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let focus = |app: &mut App, focused| {
        app.world_mut().get_mut::<Window>(window).unwrap().focused = focused;
        app.update();
    };
    let right = |app: &mut App, state| {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state,
            window,
        });
        app.update();
    };
    app.update();
    send_key(&mut app, KeyCode::KeyA, "a", Pressed, false);
    right(&mut app, Pressed);
    assert!(app.world().resource::<Frame>().horizontal < 0.);
    assert!(app.world().resource::<Frame>().drag);
    app.world_mut().write_message(Control::Colours);
    focus(&mut app, false);
    focus(&mut app, true);
    for _ in 0..3 {
        app.update();
        let frame = app.world().resource::<Frame>();
        assert!(frame.horizontal.abs() < f32::EPSILON);
        assert!(!frame.drag);
        assert!(
            !app.world()
                .resource::<bevy_voxel_anim::VoxelRenderSettings>()
                .bone_colors
        );
    }
    send_key(&mut app, KeyCode::KeyA, "a", Released, false);
    right(&mut app, Released);
    send_key(&mut app, KeyCode::KeyA, "a", Pressed, false);
    right(&mut app, Pressed);
    assert!(app.world().resource::<Frame>().horizontal < 0.);
    assert!(app.world().resource::<Frame>().drag);
    send_key(&mut app, KeyCode::KeyA, "a", Released, false);
    right(&mut app, Released);
    type_key(&mut app, KeyCode::KeyX, "x");
    app.update();
    let grab = |app: &App| app.world().get::<CursorOptions>(window).unwrap().grab_mode;
    send_key(&mut app, KeyCode::KeyM, "m", Pressed, false);
    app.update();
    assert_eq!(grab(&app), CursorGrabMode::Locked);
    focus(&mut app, false);
    assert_eq!(grab(&app), CursorGrabMode::None);
    focus(&mut app, true);
    assert_eq!(grab(&app), CursorGrabMode::None);
    send_key(&mut app, KeyCode::KeyM, "m", Released, false);
    app.update();
    type_key(&mut app, KeyCode::KeyM, "m");
    assert_eq!(grab(&app), CursorGrabMode::Locked);
}
