//! Headless plugin checks exercise the real schedules without a window or GPU.
use super::{
    AnimationViewer, DemoCharacter,
    catalog::{ModelCatalog, ViewerSelection},
};
use crate::{
    AnimationFinished, AnimationPlayer, ViewerPlugin, VoxelAnimPlugin, VoxelSpawnFailed,
    assets::{VoxelAnimationAsset, VoxelModelAsset},
    components::{PendingVoxelCharacter, SkeletonData, SkinnedMeshInstance},
    parsing::{parse_animation_asset, parse_voxel_model},
    plugins::voxel_anim::{SkinnedBillboardMaterial, VoxelGeometryCache},
    spawn_voxel_character,
};
use bevy::{prelude::*, render::storage::ShaderBuffer};

fn core_app(mut app: App) -> App {
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>()
        .add_plugins(VoxelAnimPlugin);
    app
}

#[test]
fn animation_plugin_reuses_explicit_asset_registration() {
    use bevy_rwr_assets::RwrAssetPlugin;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin))
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>();
    let handle = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(demo_model());
    app.add_plugins(VoxelAnimPlugin);
    assert!(
        app.world()
            .resource::<Assets<VoxelModelAsset>>()
            .contains(handle.id())
    );
    assert!(core_app(App::new()).is_plugin_added::<RwrAssetPlugin>());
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

fn assert_hud_voxels(world: &mut World, expected: usize) {
    // Count actual quads from both passes in the headless app.
    let mut passes = world.query_filtered::<&Mesh3d, With<SkinnedMeshInstance>>();
    let meshes = world.resource::<Assets<Mesh>>();
    let vertices: usize = passes
        .iter(world)
        .map(|handle| meshes.get(&handle.0).unwrap().count_vertices())
        .sum();
    let gpu = vertices / 8;
    let expected_line = match world.resource::<super::ViewerHollowing>().active {
        super::VoxelHollowing::Disabled => {
            assert_eq!(gpu, expected);
            format!("Voxels: {gpu} gpu")
        }
        super::VoxelHollowing::Faces | super::VoxelHollowing::Neighbours => {
            let reduction = 100.0 * (expected - gpu) as f64 / expected.max(1) as f64;
            format!("Voxels: {gpu} gpu / {expected} src ({reduction:.2}%)")
        }
    };
    let text = world
        .query::<&Text>()
        .iter(world)
        .find(|text| text.starts_with("FPS:"))
        .expect("HUD with FPS");
    assert_eq!(text.lines().nth(1).unwrap().replace(',', ""), expected_line);
}

#[test]
fn material_updates_follow_pose_and_debug_changes_on_both_passes() {
    use crate::{ClipTransition, VoxelRenderSettings};
    type Event = AssetEvent<SkinnedBillboardMaterial>;
    let mut app = core_app(App::new());
    app.add_plugins(TransformPlugin);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(50),
    ));
    let world = app.world_mut();
    let (model, animation) = assets(world);
    world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .get_mut(&animation)
        .unwrap()
        .name_to_index
        .insert("restart".into(), 0);
    let id = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "dancing, flossing",
        Transform::from_xyz(65., 0., -65.)
            .with_rotation(Quat::from_rotation_y(0.75))
            .with_scale(Vec3::new(0.25, 1.5, -0.5)),
    );
    world.flush();
    world.get_mut::<PendingVoxelCharacter>(id).unwrap().playing = false;
    app.update();
    let mut reader = app
        .world()
        .resource::<Messages<Event>>()
        .get_cursor_current();
    let mut check = |app: &mut App, changed: bool| {
        app.update();
        assert_billboards_in_bounds(app.world_mut());
        let world = app.world();
        let writes = reader
            .read(world.resource::<Messages<Event>>())
            .filter(|event| matches!(event, Event::Modified { .. }))
            .count();
        assert_eq!(writes, if changed { 2 } else { 0 });
        let settings = world.resource::<VoxelRenderSettings>();
        let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
        assert_eq!(materials.len(), 2);
        for (_, material) in materials.iter() {
            let expected = if settings.bypass_skinning {
                [Mat4::IDENTITY; crate::components::MAX_BONES]
            } else {
                world.get::<SkeletonData>(id).unwrap().skin_matrices
            };
            assert_eq!(material.uniforms.bones, expected);
            assert_eq!(
                material.uniforms.bone_color_mode,
                u32::from(settings.bone_colors)
            );
        }
    };
    check(&mut app, false);
    app.world_mut().get_mut::<AnimationPlayer>(id).unwrap().time += 1. / 30.;
    check(&mut app, true);
    check(&mut app, false);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = true;
    check(&mut app, true);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bypass_skinning = true;
    check(&mut app, true);
    app.world_mut().get_mut::<AnimationPlayer>(id).unwrap().time = 0.7;
    check(&mut app, false);
    *app.world_mut().resource_mut::<VoxelRenderSettings>() = default();
    check(&mut app, true);
    let world = app.world_mut();
    let (mut player, mut transition) = world
        .query::<(&mut AnimationPlayer, &mut ClipTransition)>()
        .get_mut(world, id)
        .unwrap();
    player.play_clip(&mut transition, "restart", 0.2);
    player.playing = false;
    for _ in 0..4 {
        check(&mut app, true);
    }
    check(&mut app, false);
}

// Check actual shader inputs, including the half-diagonal of each world-space
// square, on the initial pose, frame steps, bind pose and each cross-fade frame.
fn assert_billboards_in_bounds(world: &mut World) {
    use bevy::camera::{primitives::Aabb, visibility::NoFrustumCulling};
    let mut passes = world.query::<(
        &SkinnedMeshInstance,
        &MeshMaterial3d<SkinnedBillboardMaterial>,
        &GlobalTransform,
        &Aabb,
        Has<NoFrustumCulling>,
    )>();
    let models = world.resource::<Assets<VoxelModelAsset>>();
    let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
    assert_eq!(passes.iter(world).count(), 2);
    for (instance, handle, transform, bounds, disabled) in passes.iter(world) {
        assert!(!disabled);
        let u = &materials.get(&handle.0).unwrap().uniforms;
        let size = u.point_size + 2. * u.outline_offset * u.outline_mode as f32;
        let scale = transform.compute_transform().scale.abs();
        let margin = Vec3::splat(size * std::f32::consts::FRAC_1_SQRT_2) / scale;
        for point in &models.get(&instance.model).unwrap().points {
            let p = u.bones[point.bone_index as usize].transform_point3(point.position);
            let offset = (p - Vec3::from(bounds.center)).abs();
            assert!((offset + margin).cmple(bounds.half_extents.into()).all());
        }
    }
}

#[test]
fn geometry_is_shared_across_characters_and_respawns_but_materials_are_independent() {
    let mut app = core_app(App::new());
    let (model, animation) = assets(app.world_mut());
    let spawn = |world: &mut World| {
        spawn_voxel_character(
            &mut world.commands(),
            model.clone(),
            animation.clone(),
            "dancing, flossing",
            Transform::IDENTITY,
        )
    };
    let first = spawn(app.world_mut());
    let second = spawn(app.world_mut());
    app.world_mut().flush();
    app.update();
    let world = app.world_mut();
    world.get_mut::<AnimationPlayer>(first).unwrap().playing = false;
    assert!(world.get::<AnimationPlayer>(second).unwrap().playing);
    let handles = |world: &mut World| {
        let mut query = world.query::<(&Mesh3d, &MeshMaterial3d<SkinnedBillboardMaterial>)>();
        let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
        query
            .iter(world)
            .map(|(mesh, material)| {
                (
                    mesh.0.id(),
                    materials.get(&material.0).unwrap().points.id(),
                    material.0.id(),
                )
            })
            .collect::<Vec<_>>()
    };
    let passes = handles(world);
    assert_eq!(passes.len(), 4);
    let (mesh, buffer, _) = passes[0];
    assert!(passes.iter().all(|&(m, b, _)| (m, b) == (mesh, buffer)));
    assert_eq!(
        passes
            .iter()
            .map(|p| p.2)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        4
    );
    world.despawn(first);
    world.despawn(second);
    app.update();
    app.update();
    spawn(app.world_mut());
    app.world_mut().flush();
    app.update();
    let passes = handles(app.world_mut());
    assert_eq!(passes.len(), 2);
    assert!(passes.iter().all(|&(m, b, _)| (m, b) == (mesh, buffer)));
    let cache = app.world().resource::<VoxelGeometryCache>();
    assert_eq!((cache.misses(), cache.hits()), (1, 2));
    assert_eq!(cache.counts().source, demo_model().point_count);
    assert_eq!(cache.counts().gpu, cache.counts().source);
}

#[test]
fn model_events_evict_only_the_affected_geometry() {
    let mut app = core_app(App::new());
    let (model, animation) = assets(app.world_mut());
    let other = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(demo_model());
    let spawn = |app: &mut App, handle: &Handle<VoxelModelAsset>| {
        let id = spawn_voxel_character(
            &mut app.world_mut().commands(),
            handle.clone(),
            animation.clone(),
            "dancing, flossing",
            Transform::IDENTITY,
        );
        app.world_mut().flush();
        app.update();
        id
    };
    let first = spawn(&mut app, &model);
    let second = spawn(&mut app, &other);
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 2);
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 2);
    assert_eq!(app.world().resource::<Assets<ShaderBuffer>>().len(), 2);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .get_mut(&model)
        .unwrap()
        .points
        .pop();
    // Bevy publishes asset events in PostUpdate.
    app.update();
    app.update();
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 1);
    let replacement = spawn(&mut app, &model);
    let cache = app.world().resource::<VoxelGeometryCache>();
    assert_eq!((cache.len(), cache.misses()), (2, 3));
    // The original character's mesh and buffer are still in use.
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 3);
    assert_eq!(app.world().resource::<Assets<ShaderBuffer>>().len(), 3);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .remove(model.id());
    app.update();
    app.update();
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 1);
    for id in [first, replacement, second] {
        app.world_mut().despawn(id);
    }
    drop(other);
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 0);
    assert!(app.world().resource::<Assets<Mesh>>().is_empty());
    assert!(app.world().resource::<Assets<ShaderBuffer>>().is_empty());
}

#[test]
fn core_spawns_two_passes_and_reports_completion_once_without_viewer() {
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
    assert_eq!(count::<SkinnedMeshInstance>(world), 2);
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

#[test]
fn reserved_assets_can_arrive_in_different_frames() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let animation = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let id = spawn_voxel_character(
        &mut world.commands(),
        model.clone(),
        animation.clone(),
        "dancing, flossing",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    assert!(app.world().get::<PendingVoxelCharacter>(id).is_some());
    app.world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .insert(animation.id(), demo_animations())
        .unwrap();
    app.update();
    assert!(app.world().get::<PendingVoxelCharacter>(id).is_some());
    assert_eq!(count::<SkinnedMeshInstance>(app.world_mut()), 0);
    assert_eq!(app.world().resource::<VoxelGeometryCache>().misses(), 0);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .insert(model.id(), demo_model())
        .unwrap();
    app.update();
    let world = app.world_mut();
    assert!(world.get::<PendingVoxelCharacter>(id).is_none());
    assert!(world.get::<VoxelSpawnFailed>(id).is_none());
    assert!(world.get::<SkeletonData>(id).is_some());
    assert_eq!(count::<SkinnedMeshInstance>(world), 2);
}

#[test]
fn invalid_character_data_fails_once_per_entity() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let (model, animation) = assets(world);
    let mut empty = demo_model();
    empty.points.clear();
    empty.point_count = 0;
    let empty = world.resource_mut::<Assets<VoxelModelAsset>>().add(empty);
    let invalid = spawn_voxel_character(
        &mut world.commands(),
        empty,
        animation.clone(),
        "dancing, flossing",
        Transform::IDENTITY,
    );
    let missing = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "missing clip",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    let world = app.world_mut();
    assert!(
        world
            .get::<VoxelSpawnFailed>(invalid)
            .unwrap()
            .reason
            .contains("no renderable voxels")
    );
    assert!(
        world
            .get::<VoxelSpawnFailed>(missing)
            .unwrap()
            .reason
            .contains("missing clip")
    );
    assert_eq!(count::<PendingVoxelCharacter>(world), 0);
    assert_eq!(world.resource::<VoxelGeometryCache>().misses(), 0);
    assert_eq!(count::<SkinnedMeshInstance>(world), 0);
    world.entity_mut(invalid).remove::<VoxelSpawnFailed>();
    app.update();
    assert!(app.world().get::<VoxelSpawnFailed>(invalid).is_none());
}

#[test]
fn failed_load_stops_polling_even_when_the_other_asset_is_pending() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let animation = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let server = world.resource::<AssetServer>();
    let bad_model = server.load("missing/test.model");
    let bad_animation = server.load("missing/test.animations");
    let first = spawn_voxel_character(
        &mut world.commands(),
        bad_model,
        animation,
        "walking",
        Transform::IDENTITY,
    );
    let second = spawn_voxel_character(
        &mut world.commands(),
        model,
        bad_animation,
        "walking",
        Transform::IDENTITY,
    );
    world.flush();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while count::<PendingVoxelCharacter>(app.world_mut()) > 0 {
        app.update();
        assert!(
            std::time::Instant::now() < deadline,
            "failed loads still pending"
        );
        std::thread::yield_now();
    }
    let world = app.world_mut();
    assert!(
        world
            .get::<VoxelSpawnFailed>(first)
            .unwrap()
            .reason
            .contains("Model load failed")
    );
    assert!(
        world
            .get::<VoxelSpawnFailed>(second)
            .unwrap()
            .reason
            .contains("Animation load failed")
    );
    assert_eq!(count::<SkinnedMeshInstance>(world), 0);
}

fn viewer_with_catalog() -> App {
    let mut app = core_app(App::new());
    app.add_message::<bevy::window::RequestRedraw>()
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::gizmos::GizmoPlugin,
            ViewerPlugin::default(),
        ));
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
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<DemoCharacter>>()
        .single(world)
        .unwrap();
    let (model, animations) = assets(world);
    *world.resource_mut::<ModelCatalog>() = ModelCatalog {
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
fn configure_set_spawns_a_filtered_paused_pose_in_one_update() {
    use crate::plugins::voxel_anim::{BoneBounds, VoxelCounts, sample_paused_pose};
    use crate::{VoxelHollowing, VoxelSpawnSet, spawn_voxel_character_with_playback};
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
                VoxelHollowing::Faces,
            );
        })
        .in_set(VoxelSpawnSet::Configure),
    );
    app.update();
    let world = app.world_mut();
    assert_eq!(count::<PendingVoxelCharacter>(world), 0);
    assert_eq!(count::<SkinnedMeshInstance>(world), 2);
    let (pose, counts, bounds, world_transform) = world
        .query::<(&SkeletonData, &VoxelCounts, &BoneBounds, &GlobalTransform)>()
        .single(world)
        .unwrap();
    assert!(counts.gpu < counts.source);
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
fn f5_preserves_a_paused_blend_and_switches_the_entire_grid() {
    use crate::plugins::voxel_anim::{CharacterHollowing, VoxelCounts};
    use crate::{ClipTransition, VoxelHollowing::*};
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let (mut player, mut transition) = world
        .query::<(&mut AnimationPlayer, &mut ClipTransition)>()
        .get_mut(world, id)
        .unwrap();
    player.playing = false;
    player.time = 0.3;
    player.play_clip(&mut transition, "0", 1.);
    player.playing = false;
    transition.outgoing.as_mut().unwrap().elapsed = 0.5;
    // Hold the simulation clock fixed to isolate geometry changes.
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::ZERO);
    world.run_schedule(Update);
    let pose = world.get::<SkeletonData>(id).unwrap().skin_matrices;
    let children = world
        .get::<Children>(id)
        .unwrap()
        .iter()
        .collect::<Vec<_>>();
    for (key, variant, n) in [
        (KeyCode::F5, Faces, 1),
        (KeyCode::F5, Neighbours, 1),
        (KeyCode::F5, Disabled, 1),
        (KeyCode::KeyX, Faces, 2),
        (KeyCode::F5, Neighbours, 2),
        (KeyCode::F5, Disabled, 2),
    ] {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
        world.run_schedule(Update);
        world.resource_mut::<ButtonInput<KeyCode>>().reset(key);
        let mut query = world.query::<(&CharacterHollowing, &VoxelCounts)>();
        assert_eq!(query.iter(world).count(), n);
        for (filter, counts) in query.iter(world) {
            assert_eq!(filter.0, variant);
            assert_eq!(counts.gpu == counts.source, variant == Disabled);
        }
        if n == 1 {
            assert_eq!(world.get::<SkeletonData>(id).unwrap().skin_matrices, pose);
            assert_eq!(
                world
                    .get::<Children>(id)
                    .unwrap()
                    .iter()
                    .collect::<Vec<_>>(),
                children
            );
            assert!(!world.get::<AnimationPlayer>(id).unwrap().playing);
            assert_eq!(
                world
                    .get::<ClipTransition>(id)
                    .unwrap()
                    .outgoing
                    .as_ref()
                    .unwrap()
                    .elapsed,
                0.5
            );
        }
    }
}

#[test]
fn space_replays_finished_clips_and_resumes_mid_clip() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let handle = world.get::<crate::AnimationSet>(id).unwrap().0.clone();
    let end = {
        let mut animations = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let clip = &mut animations.get_mut(&handle).unwrap().clips[0];
        clip.looped = false;
        clip.end_time
    };
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_millis(100));
    let space = |world: &mut World| {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        world.run_schedule(Update);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::Space);
    };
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
fn loop_mode_wraps_without_completion_and_carries_through_the_grid() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let single = world.get::<crate::AnimationSet>(id).unwrap().0.clone();
    let grid = world.resource::<ModelCatalog>().animations.clone().unwrap();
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
    let press = |world: &mut World, key| {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
        world.run_schedule(Update);
        world.resource_mut::<ButtonInput<KeyCode>>().reset(key);
    };
    let assert_hud = |world: &mut World, label| {
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|text| text.contains(label))
        );
    };
    let mut finished = world
        .resource::<Messages<AnimationFinished>>()
        .get_cursor_current();
    let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
    player.time = end - 0.05;
    player.playing = true;
    world.run_schedule(Update);
    assert_hud(world, "L: Loop mode (OFF)");
    assert_eq!(
        finished
            .read(world.resource::<Messages<AnimationFinished>>())
            .count(),
        1
    );

    press(world, KeyCode::KeyL);
    assert_hud(world, "L: Loop mode (ON)");
    let player = world.get::<AnimationPlayer>(id).unwrap();
    assert!(player.playing);
    assert!((player.time - 0.1).abs() < 1e-5);
    world.get_mut::<AnimationPlayer>(id).unwrap().time = end - 0.05;
    press(world, KeyCode::KeyX);
    assert_hud(world, "L: Loop mode (ON)");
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

    press(world, KeyCode::KeyL);
    assert_hud(world, "L: Loop mode (OFF)");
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
    press(world, KeyCode::KeyL);
    assert!(
        players
            .iter(world)
            .all(|player| player.playing && (player.time - 0.1).abs() < 1e-5)
    );
    press(world, KeyCode::KeyX);
    assert_hud(world, "L: Loop mode (ON)");
    assert!(players.single(world).unwrap().playing);

    press(world, KeyCode::KeyL);
    let mut player = players.single_mut(world).unwrap();
    player.speed = -1.0;
    player.time = 0.05;
    world.run_schedule(Update);
    let player = players.single(world).unwrap();
    assert_eq!((player.time, player.playing), (0.0, false));
    press(world, KeyCode::KeyL);
    let player = players.single(world).unwrap();
    assert!(player.playing);
    assert!((player.time - (end - 0.1)).abs() < 1e-5);

    press(world, KeyCode::Space);
    let paused_time = players.single(world).unwrap().time;
    press(world, KeyCode::KeyL);
    press(world, KeyCode::KeyL);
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
    world.resource_mut::<ModelCatalog>().models[0].1 = empty;
    let next = |world: &mut World| {
        let mut input = world.resource_mut::<ButtonInput<KeyCode>>();
        input.reset(KeyCode::KeyM);
        input.press(KeyCode::KeyM);
        world.run_schedule(Update);
    };
    next(world);
    assert_eq!(count::<VoxelSpawnFailed>(world), 1);
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.contains("no renderable voxels"))
    );
    world.init_resource::<super::benchmark::BenchmarkProgress>();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.run_schedule(Update);
    assert_hud_voxels(world, 0);
    next(world);
    assert_eq!(count::<VoxelSpawnFailed>(world), 0);
    assert_eq!(count::<SkinnedMeshInstance>(world), 2);
}

#[test]
fn broad_search_selects_late_rows_and_updates_the_orbit_after_model_changes() {
    use bevy::picking::hover::PickingInteraction;
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let mut small = demo_model();
    small.rest_pose_center = Vec3::new(0., 8., 0.);
    let small = world.resource_mut::<Assets<VoxelModelAsset>>().add(small);
    let catalog = world.resource::<ModelCatalog>();
    let animation = catalog.animations.clone().unwrap();
    let original = world.resource::<ViewerSelection>().character.unwrap();
    world.get_mut::<crate::AnimationSet>(original).unwrap().0 = animation.clone();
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
        .resource_mut::<ModelCatalog>()
        .models
        .push(("tiny".into(), small));
    let select = |world: &mut World, label: &str| {
        world.resource_mut::<super::ui::SearchState>().open = true;
        world.run_schedule(Update);
        let row = world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .find(|(text, _)| text.as_str() == label)
            .unwrap()
            .1
            .parent();
        world.entity_mut(row).insert(PickingInteraction::Pressed);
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
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
        world.run_schedule(Update);
        world.resource_mut::<ButtonInput<KeyCode>>().reset(key);
        check_center(world, center);
    }
    for _ in 0..2 {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyX);
        world.run_schedule(Update);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyX);
    }
    check_center(world, tiny_center);
    app.update();
    check_center(app.world_mut(), tiny_center);
}

fn type_key(app: &mut App, code: KeyCode, text: &str) {
    queue_key(app, code, text, false);
    app.update();
}

fn queue_key(app: &mut App, code: KeyCode, text: &str, repeat: bool) {
    use bevy::input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: match code {
                KeyCode::Escape => Key::Escape,
                KeyCode::Backspace => Key::Backspace,
                _ => Key::Character(text.into()),
            },
            text: (!text.is_empty()).then(|| text.into()),
            state,
            repeat: repeat && state == ButtonState::Pressed,
            window: Entity::PLACEHOLDER,
        });
    }
}

#[test]
fn picker_keyboard_focus_tracks_filtered_rows_until_confirmed() {
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let mut catalog = world.resource_mut::<ModelCatalog>();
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
    use bevy::picking::hover::PickingInteraction;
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
    world.entity_mut(second).insert(PickingInteraction::Pressed);
    world.run_schedule(Update);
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
fn benchmark_progress_appears_below_voxel_count_without_replacing_the_model() {
    let mut app = viewer_with_catalog();
    app.update();
    let mut progress = super::benchmark::BenchmarkProgress::default();
    for stage in [
        "Playing warmup [1/30]",
        "Playing [83/250]",
        "Paused [1/250]",
        "Grid transitions [2/3]",
    ] {
        progress.text = format!("Benchmark: Quick\n{stage}\n");
        app.insert_resource(progress);
        app.update();
        let world = app.world_mut();
        let text = world
            .query::<&Text>()
            .iter(world)
            .find(|t| t.starts_with("FPS:"))
            .unwrap();
        assert!(text.contains(&format!(
            "\nVoxels: 2,009 gpu\nBenchmark: Quick\n{stage}\nModel: [2/2] second"
        )));
        progress = world.remove_resource().unwrap();
    }
}

#[test]
fn hud_refreshes_stats_and_restores_changed_labels_after_hiding() {
    let mut app = viewer_with_catalog();
    let hud = |world: &mut World| {
        world
            .query::<(&Text, &Visibility)>()
            .iter(world)
            .find(|(text, _)| text.starts_with("FPS:"))
            .map(|(text, v)| (text.to_string(), *v))
            .unwrap()
    };
    app.update();
    let (before, _) = hud(app.world_mut());
    let mut smaller = demo_model();
    let smaller_count = smaller.points.len() / 2;
    smaller.points.truncate(smaller_count);
    smaller.point_count = smaller.points.len();
    let world = app.world_mut();
    let smaller = world.resource_mut::<Assets<VoxelModelAsset>>().add(smaller);
    world.resource_mut::<ModelCatalog>().models[0].1 = smaller;
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(100),
    ));
    app.update();
    let (after, _) = hud(app.world_mut());
    assert_ne!(before.lines().next(), after.lines().next());
    assert!(after.contains("Model: [2/2] second"));
    type_key(&mut app, KeyCode::KeyH, "h");
    assert_eq!(hud(app.world_mut()).1, Visibility::Hidden);
    type_key(&mut app, KeyCode::KeyM, "m");
    type_key(&mut app, KeyCode::KeyC, "c");
    type_key(&mut app, KeyCode::Space, " ");
    type_key(&mut app, KeyCode::KeyH, "h");
    let (restored, visibility) = hud(app.world_mut());
    assert_eq!(visibility, Visibility::Visible);
    assert!(restored.contains("Model: [1/2] first"));
    assert_hud_voxels(app.world_mut(), smaller_count);
    assert!(restored.contains("(paused)"));
    assert!(restored.contains("colors (bone)"));
}

#[test]
fn grid_search_switches_every_player_and_keeps_the_clip_on_exit() {
    use bevy::camera_controller::free_camera::FreeCameraState;
    let mut app = viewer_with_catalog();
    let world = app.world_mut();
    let handle = world.resource::<ModelCatalog>().animations.clone().unwrap();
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
            .query::<&Text>()
            .iter(world)
            .any(|text| **text == "> xmas")
    );
    assert!(*world.resource::<super::ViewerMode>() == super::ViewerMode::SingleModel);
    assert_eq!(world.resource::<ViewerSelection>().active, 1);
    type_key(&mut app, KeyCode::Escape, "");
    assert!(!app.world().resource::<super::ui::SearchState>().open);
    type_key(&mut app, KeyCode::KeyX, "x");
    assert!(*app.world().resource::<super::ViewerMode>() == super::ViewerMode::StressTest);
}

fn assert_viewer_camera(world: &mut World, grid_size: Option<usize>) {
    assert_eq!(
        world.resource::<ClearColor>().0,
        Color::srgb(0.1, 0.1, 0.12)
    );
    let far = grid_size.map_or(1000.0, |n| {
        super::stress_test::Grid::new(n).camera_distance() * 4.0
    });
    use bevy::camera::visibility::RenderLayers;
    let (camera, projection, layers) = world
        .query_filtered::<(&Camera, &Projection, Option<&RenderLayers>), With<Camera3d>>()
        .single(world)
        .expect("one scene camera for both voxel draws");
    assert!(matches!(camera.clear_color, ClearColorConfig::Default));
    assert!(layers.is_none());
    let Projection::Perspective(p) = projection else {
        panic!("expected perspective")
    };
    assert_eq!(p.far, far);
    let mut passes = world.query_filtered::<Option<&RenderLayers>, With<SkinnedMeshInstance>>();
    assert_eq!(passes.iter(world).count(), 2 * grid_size.unwrap_or(1));
    assert!(passes.iter(world).all(|layers| layers.is_none()));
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
        // Inject the shortcut after Bevy's input clearing in PreUpdate.
        let world = app.world_mut();
        let mut input = world.resource_mut::<ButtonInput<KeyCode>>();
        input.reset(KeyCode::KeyX);
        input.press(KeyCode::KeyX);
        world.run_schedule(Update);
        assert_viewer_camera(world, (expected == 2).then_some(expected));
        assert_eq!(count::<SkeletonData>(world), expected);
        assert_eq!(count::<SkinnedMeshInstance>(world), expected * 2);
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
    super::configure_rwr_source(&mut app, path.as_deref());
    let mut app = core_app(app);
    app.add_message::<bevy::window::RequestRedraw>()
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::gizmos::GizmoPlugin,
            ViewerPlugin::default(),
        ));
    let candidates = app
        .world()
        .resource::<super::DiscoveredRwrFiles>()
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
    let world = app.world_mut();
    assert_eq!(count::<DemoCharacter>(world), 0);
    let catalog = world.resource::<ModelCatalog>();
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
        let mut input = world.resource_mut::<ButtonInput<KeyCode>>();
        input.reset(KeyCode::KeyX);
        input.press(KeyCode::KeyX);
        world.run_schedule(Update);
        assert_viewer_camera(world, grid.then_some(count_models));
        assert_eq!(count::<SkeletonData>(world), expected);
        assert_eq!(count::<SkinnedMeshInstance>(world), expected * 2);
        assert_hud_voxels(world, if grid { grid_total } else { single_total });
        let cache = world.resource::<VoxelGeometryCache>();
        assert_eq!(cache.misses(), *warmed.get_or_insert(cache.misses()));
    }
    let payload = world.resource::<VoxelGeometryCache>().payload_bytes();
    let counts = world.resource::<VoxelGeometryCache>().counts();
    // The Faces grid and the Disabled single-view model have separate cache entries.
    assert_eq!(counts.source, grid_total + single_total);
    assert!(counts.gpu <= counts.source);
    println!(
        "Grid and single-view cache: {} GPU / {} source",
        counts.gpu, counts.source
    );
    println!("Grid and single-view geometry payload: {payload} bytes");
    // First visit to the adjacent model builds its full-detail variant.
    let mut adjacent_payload = None;
    for key in [KeyCode::KeyM, KeyCode::KeyK, KeyCode::KeyM, KeyCode::KeyK] {
        let mut input = world.resource_mut::<ButtonInput<KeyCode>>();
        input.reset_all();
        input.press(key);
        world.run_schedule(Update);
        let cache = world.resource::<VoxelGeometryCache>();
        assert_eq!(
            cache.misses(),
            warmed.unwrap() + usize::from(count_models > 1)
        );
        assert_eq!(
            cache.payload_bytes(),
            *adjacent_payload.get_or_insert(cache.payload_bytes())
        );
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
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F12);
    world.resource_mut::<SearchState>().open = true;
    world.run_schedule(Last);
    assert!(!world.contains_resource::<PhotoDraws>());
    world.resource_mut::<SearchState>().open = false;
    *world.resource_mut::<ViewerMode>() = ViewerMode::StressTest;
    world.run_schedule(Last);
    assert!(!world.contains_resource::<PhotoDraws>());
    *world.resource_mut::<ViewerMode>() = ViewerMode::SingleModel;
    world.init_resource::<BenchmarkProgress>();
    world.run_schedule(Last);
    assert!(!world.contains_resource::<PhotoDraws>());
    world.remove_resource::<BenchmarkProgress>();
    world.run_schedule(Last);
    let draws = world.resource::<PhotoDraws>();
    assert_eq!(draws.size, UVec2::new(640, 360));
    let entities = draws.entities;
    world.run_schedule(Last);
    assert_eq!(world.resource::<PhotoDraws>().entities, entities);
    assert_eq!(count::<Mesh3d>(world), 4);
    world.resource_mut::<Preparation>().expire();
    world.run_schedule(Last);
    assert!(world.resource::<Notice>().text.contains("timed out"));
    assert_eq!(count::<Mesh3d>(world), 2);
    assert!(!world.contains_resource::<PhotoDraws>());
    assert!(!world.contains_resource::<Preparation>());
}
