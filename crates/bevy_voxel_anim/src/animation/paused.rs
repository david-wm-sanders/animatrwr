//! Regression checks for the serial playback fast path.
use super::*;
use crate::{RotationMethod, VoxelPlaybackPlugin, plugin_tests};
use bevy::{ecs::change_detection::Tick, time::TimeUpdateStrategy};
use std::time::Duration;

pub(super) fn paused_arm() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            125,
        )));
    let root = plugin_tests::spawn_paused_arm(app.world_mut());
    app.update();
    assert_eq!(tip(&app, root), Vec3::new(0.25, 3.75, 0.));
    // Bevy drains the initial asset events in PostUpdate, which is itself
    // a tracked write to Assets. Begin idle checks after that invalidation.
    app.update();
    (app, root)
}

pub(super) fn tip(app: &App, root: Entity) -> Vec3 {
    app.world()
        .get::<SkeletonData>(root)
        .unwrap()
        .particle_positions[2]
}

pub(super) fn tick(app: &App, root: Entity) -> Tick {
    app.world()
        .entity(root)
        .get_ref::<SkeletonData>()
        .unwrap()
        .last_changed()
}

#[test]
fn idle_pause_leaves_pose_untouched_until_a_seek() {
    let (mut app, root) = paused_arm();
    let initial = tick(&app, root);
    app.update();
    assert_eq!(tick(&app, root), initial);
    for time in [0.25, 0.125, 0.5] {
        let previous = tick(&app, root);
        app.world_mut()
            .get_mut::<AnimationPlayer>(root)
            .unwrap()
            .time = time;
        app.update();
        let sampled = tick(&app, root);
        assert_ne!(sampled, previous);
        assert_eq!(tip(&app, root), Vec3::new(2. * time, 4. - 2. * time, 0.));
        app.update();
        assert_eq!(tick(&app, root), sampled);
    }
}

#[test]
fn same_handle_edits_and_missing_assets_refresh_paused_poses() {
    let (mut app, root) = paused_arm();
    let animation = app.world().get::<AnimationSet>(root).unwrap().0.id();
    let model = app.world().get::<VoxelModelRef>(root).unwrap().0.id();
    app.world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .get_mut(animation)
        .unwrap()
        .clips[0]
        .keyframes[1]
        .positions[2]
        .x = 4.;
    app.update();
    assert_eq!(tip(&app, root).x, 0.5);

    let mut rig = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .remove(model)
        .unwrap();
    app.world_mut()
        .get_mut::<AnimationPlayer>(root)
        .unwrap()
        .time = 0.5;
    app.update();
    assert_eq!(tip(&app, root).x, 0.5);
    rig.inverse_bind_poses[0] = Mat4::from_translation(Vec3::X);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .insert(model, rig)
        .unwrap();
    app.update();
    assert_eq!(tip(&app, root).x, 2.);
    assert_eq!(
        app.world().get::<SkeletonData>(root).unwrap().skin_matrices[0]
            .w_axis
            .x,
        1.
    );
}

#[test]
fn swapping_loaded_handles_refreshes_only_the_target() {
    let (mut app, root) = paused_arm();
    // Keep the originals resident so only the components change.
    let _clips = app.world().get::<AnimationSet>(root).unwrap().clone();
    let _model = app.world().get::<VoxelModelRef>(root).unwrap().clone();
    let other = plugin_tests::spawn_paused_arm(app.world_mut());
    let mut library = plugin_tests::clips();
    library.clips[0].keyframes[1].positions[2].x = 8.;
    let mut rig = plugin_tests::arm();
    rig.inverse_bind_poses[0] = Mat4::from_translation(Vec3::Z);
    let clips = app.world_mut().resource_mut::<Assets<_>>().add(library);
    let model = app.world_mut().resource_mut::<Assets<_>>().add(rig);
    app.update();
    app.update();
    let untouched = tick(&app, other);
    app.world_mut().get_mut::<AnimationSet>(root).unwrap().0 = clips;
    app.update();
    assert_eq!(tip(&app, root).x, 1.);
    app.world_mut().get_mut::<VoxelModelRef>(root).unwrap().0 = model;
    app.update();
    let pose = app.world().get::<SkeletonData>(root).unwrap();
    assert_eq!(pose.skin_matrices[0].w_axis.z, 1.);
    assert_eq!(tick(&app, other), untouched);
}

#[test]
fn paused_incoming_clip_finishes_its_blend() {
    let (mut app, root) = paused_arm();
    let world = app.world_mut();
    let mut actors = world.query::<(&mut AnimationPlayer, &mut ClipTransition)>();
    let (mut player, mut transition) = actors.get_mut(world, root).unwrap();
    player.play_clip(&mut transition, "once", 0.5);
    player.playing = false;
    for x in [0.1875, 0.125, 0.0625, 0.] {
        app.update();
        assert_eq!(tip(&app, root).x, x);
    }
    assert!(
        app.world()
            .get::<ClipTransition>(root)
            .unwrap()
            .outgoing
            .is_none()
    );
    let last = tick(&app, root);
    app.update();
    assert_eq!(tick(&app, root), last);
}

#[test]
fn rotation_changes_and_loop_restart_reach_idle_players() {
    let (mut app, root) = paused_arm();
    app.update();
    let mut player = app.world_mut().get_mut::<AnimationPlayer>(root).unwrap();
    player.clip_name = "once".into();
    player.time = 0.;
    app.update();
    assert_eq!(tip(&app, root).x, 0.);
    let first = tick(&app, root);
    app.world_mut().resource_mut::<RotationSettings>().method = RotationMethod::ShortestArc;
    app.update();
    assert_ne!(tick(&app, root), first);
    app.insert_resource(LoopMode(true));
    app.update();
    let player = app.world().get::<AnimationPlayer>(root).unwrap();
    assert!(player.playing);
    assert_eq!(player.time, 0.875);
}
