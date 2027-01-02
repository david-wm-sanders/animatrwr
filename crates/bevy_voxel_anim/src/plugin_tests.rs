use crate::{VoxelGeometryCache, VoxelRenderPlugin, poses::PoseTable, prelude::*};
use bevy::{
    prelude::*,
    render::{RenderApp, renderer::RenderDevice, storage::ShaderBuffer},
    time::TimeUpdateStrategy,
};
use bevy_rwr_assets::{RwrAssetPlugin, parse_animation_asset, parse_voxel_model};
use std::time::Duration;

pub(crate) fn arm() -> VoxelModelAsset {
    parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap()
}

pub(crate) fn clips() -> VoxelAnimationAsset {
    parse_animation_asset(include_str!("../examples/assets/arm.animations")).unwrap()
}

#[test]
fn standalone_reuses_assets_and_requires_no_render_state() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin));
    let mut skeleton = arm();
    skeleton.points.clear();
    skeleton.point_count = 0;
    let model = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(skeleton);
    let rotation = RotationSettings {
        method: RotationMethod::ShortestArc,
        ..default()
    };
    app.insert_resource(rotation)
        .add_plugins(VoxelPlaybackPlugin);
    assert_eq!(app.get_added_plugins::<RwrAssetPlugin>().len(), 1);
    assert!(!app.is_plugin_added::<VoxelRenderPlugin>());
    assert!(!app.is_plugin_added::<bevy::mesh::MeshPlugin>());
    assert!(app.get_sub_app(RenderApp).is_none());

    let world = app.world_mut();
    let animation = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let root = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation.clone(),
        "swing",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    assert!(app.world().get::<PendingVoxelCharacter>(root).is_some());
    app.world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .insert(animation.id(), clips())
        .unwrap();
    app.update();

    let world = app.world();
    assert_eq!(*world.resource::<RotationSettings>(), rotation);
    assert_eq!(
        world
            .get::<SkeletonData>(root)
            .unwrap()
            .particle_positions
            .len(),
        3
    );
    assert!(world.get::<Children>(root).is_none());
    assert!(!world.contains_resource::<LoopMode>());
    assert!(!world.contains_resource::<Assets<ShaderBuffer>>());
    assert!(!world.contains_resource::<VoxelGeometryCache>());
    assert!(!world.contains_resource::<PoseTable>());
    assert!(!world.contains_resource::<VoxelRenderSettings>());
    assert!(!world.contains_resource::<RenderDevice>());
}

#[test]
fn standalone_rejects_missing_clip_without_publishing_a_player() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
    let world = app.world_mut();
    let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let animation = world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(clips());
    let root = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "missing",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    let world = app.world();
    assert!(
        matches!(&world.get::<VoxelSpawnFailed>(root).unwrap().reason,
        VoxelSpawnError::ClipNotFound(name) if name == "missing")
    );
    assert!(world.get::<PendingVoxelCharacter>(root).is_none());
    assert!(world.get::<AnimationPlayer>(root).is_none());
}

pub(crate) fn spawn_paused_arm(world: &mut World) -> Entity {
    let mut animations = clips();
    let mut once = animations.clips[0].clone();
    once.looped = false;
    once.end_time = 1.0;
    animations.clips.push(once);
    animations.name_to_index.insert("once".into(), 1);
    let animation = world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(animations);
    let model = world.resource_mut::<Assets<VoxelModelAsset>>().add(arm());
    let root = spawn_voxel_character_with_playback(
        &mut world.commands(),
        model,
        animation,
        Transform::IDENTITY,
        AnimationPlayer {
            clip_name: "swing".into(),
            time: 0.125,
            playing: false,
            speed: -1.0,
        },
    );
    world.flush();
    root
}

fn trace(app: &mut App, force_evaluation: bool) -> Vec<SkeletonData> {
    assert_eq!(app.get_added_plugins::<VoxelPlaybackPlugin>().len(), 1);
    assert_eq!(app.get_added_plugins::<RwrAssetPlugin>().len(), 1);
    let interval = Duration::from_millis(250);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(interval));
    let root = spawn_paused_arm(app.world_mut());
    let mut poses = Vec::new();
    let mut step = |app: &mut App, time: f32, finished: bool| {
        // The reference host always follows the original serial path, even
        // during a hold. Spawn publishes the first player inside Update.
        if force_evaluation
            && let Some(mut player) = app.world_mut().get_mut::<AnimationPlayer>(root)
        {
            player.set_changed();
        }
        app.update();
        let world = app.world();
        let player = world.get::<AnimationPlayer>(root).unwrap();
        assert!((player.time - time).abs() < f32::EPSILON);
        let mut events = world
            .resource::<Messages<AnimationFinished>>()
            .iter_current_update_messages();
        if finished {
            let event = events.next().unwrap();
            assert_eq!(event.entity, root);
            assert_eq!(event.clip_name, "once");
            assert!(!player.playing);
        }
        assert!(events.next().is_none());
        let pose = world.get::<SkeletonData>(root).unwrap().clone();
        let tip = pose.particle_positions[2];
        poses.push(pose);
        tip
    };

    step(app, 0.125, false);
    step(app, 0.125, false);
    app.world_mut()
        .get_mut::<AnimationPlayer>(root)
        .unwrap()
        .playing = true;
    step(app, 1.875, false); // Reverse across the seam.
    app.world_mut()
        .get_mut::<AnimationPlayer>(root)
        .unwrap()
        .speed = 1.0;
    step(app, 0.125, false);

    {
        let world = app.world_mut();
        let mut query = world.query::<(&mut AnimationPlayer, &mut ClipTransition)>();
        let (mut player, mut transition) = query.get_mut(world, root).unwrap();
        player.time = 0.5;
        player.play_clip(&mut transition, "once", 0.5);
    }
    // Halfway between the outgoing pose at 0.75 s and incoming pose at 0.25 s.
    assert_eq!(step(app, 0.25, false), Vec3::new(1., 3., 0.));
    step(app, 0.5, false);
    assert!(
        app.world()
            .get::<ClipTransition>(root)
            .unwrap()
            .outgoing
            .is_none()
    );
    step(app, 0.75, false);
    step(app, 1.0, true);
    step(app, 1.0, false);

    {
        let mut player = app.world_mut().get_mut::<AnimationPlayer>(root).unwrap();
        player.time = 0.25;
        player.speed = -1.;
        player.playing = true;
    }
    step(app, 0.0, true);
    step(app, 0.0, false);
    app.insert_resource(LoopMode(true));
    step(app, 0.75, false);
    app.world_mut().despawn(root);
    app.update();
    let world = app.world_mut();
    assert_eq!(world.query::<&AnimationPlayer>().iter(world).count(), 0);
    assert_eq!(
        world.query::<&crate::BillboardDraw>().iter(world).count(),
        0
    );
    poses
}

pub(crate) fn full_host() -> App {
    full_host_with(App::new())
}

pub(crate) fn full_host_with(mut full: App) -> App {
    full.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
    ))
    .init_asset::<ShaderBuffer>()
    .add_plugins(VoxelAnimPlugin);
    assert!(full.get_sub_app(RenderApp).is_none());
    assert!(full.is_plugin_added::<VoxelRenderPlugin>());
    full
}

#[test]
fn standalone_matches_rendered_poses_and_completion_in_both_directions() {
    let mut standalone = App::new();
    standalone.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
    let expected = trace(&mut full_host(), true);
    assert_eq!(
        standalone
            .world()
            .resource::<VoxelPlaybackStatus>()
            .effective,
        VoxelPlaybackExecution::Serial
    );
    check_trace(&mut standalone, &expected);
}

#[test]
fn playback_choice_is_shared_by_both_plugins_and_frozen_at_registration() {
    let expected = trace(&mut full_host(), true);
    let mut standalone = App::new();
    standalone
        .insert_resource(VoxelPlaybackExecution::Parallel)
        .add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
    let mut rendered = App::new();
    rendered.insert_resource(VoxelPlaybackExecution::Parallel);
    let mut rendered = full_host_with(rendered);
    let status = *standalone.world().resource::<VoxelPlaybackStatus>();
    assert_eq!(status.requested, VoxelPlaybackExecution::Parallel);
    for app in [&mut standalone, &mut rendered] {
        app.insert_resource(VoxelPlaybackExecution::Serial);
        check_trace(app, &expected);
        assert_eq!(*app.world().resource::<VoxelPlaybackStatus>(), status);
    }
    assert!(!standalone.world().contains_resource::<PoseTable>());
    assert!(
        !standalone
            .world()
            .contains_resource::<Assets<ShaderBuffer>>()
    );
}

fn check_trace(app: &mut App, expected: &[SkeletonData]) {
    let actual = trace(app, false);
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert_eq!(a.particle_positions, b.particle_positions);
        assert_eq!(a.bone_matrices, b.bone_matrices);
        assert_eq!(a.skin_matrices, b.skin_matrices);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn device_arrival_and_replacement_configure_both_allocators_before_spawn() {
    use crate::{AllocationError, point_pool::tests::new_device, poses::PoseSlot};

    let mut app = full_host();
    let first = spawn_paused_arm(app.world_mut());
    app.update();
    let first_slot = app.world().get::<PoseSlot>(first).unwrap().tag().value;

    // Make stale limits observable even when the replacement has identical hardware.
    for expected_slot in 1..=2 {
        app.world_mut()
            .resource_mut::<bevy_animated_pointclouds::CloudPages<crate::RwrLayout>>()
            .pool
            .configure_renderer(0, 0);
        app.world_mut()
            .resource_mut::<PoseTable>()
            .configure_renderer(0, 0);
        let rejected = spawn_paused_arm(app.world_mut());
        app.update();
        assert!(matches!(
            app.world()
                .get::<VoxelSpawnFailed>(rejected)
                .unwrap()
                .reason,
            VoxelSpawnError::Allocation(AllocationError::PointPageLimit { limit: 0, .. })
        ));

        let gpu = new_device();
        app.insert_resource(gpu.0);
        let root = spawn_paused_arm(app.world_mut());
        app.update();
        let world = app.world();
        assert_eq!(
            world.get::<PoseSlot>(root).unwrap().tag().value,
            expected_slot
        );
        assert_eq!(world.get::<Children>(root).unwrap().len(), 1);
        assert_eq!(
            world.get::<PoseSlot>(first).unwrap().tag().value,
            first_slot
        );
    }
}

#[test]
fn renderer_is_shared_and_playback_only_stays_independent() {
    use bevy_animated_pointclouds::{AnimatedPointCloudPlugin, Registry};
    for first in [false, true] {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        if first {
            app.add_plugins(AnimatedPointCloudPlugin);
        }
        app.add_plugins(VoxelAnimPlugin);
        assert!(app.world().contains_resource::<Registry>());
        assert_eq!(app.get_added_plugins::<AnimatedPointCloudPlugin>().len(), 1);
    }
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
    assert!(!app.world().contains_resource::<Registry>());
}
