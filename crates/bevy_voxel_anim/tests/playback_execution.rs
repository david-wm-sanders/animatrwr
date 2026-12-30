//! This process owns its Bevy pool so a small CI host also exercises two workers.
#![cfg(not(target_arch = "wasm32"))]

use bevy::{
    prelude::*,
    tasks::{ComputeTaskPool, TaskPoolBuilder},
    time::TimeUpdateStrategy,
};
use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
use bevy_voxel_anim::prelude::*;
use std::time::Duration;

#[test]
fn explicit_request_advances_once_and_publishes_in_query_order() {
    let pool = ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(2).build());
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            20,
        )))
        .insert_resource(VoxelPlaybackExecution::Parallel)
        .add_plugins(VoxelPlaybackPlugin);
    let status = app.world().resource::<VoxelPlaybackStatus>();
    assert_eq!(status.workers, Some(pool.thread_num()));
    if cfg!(feature = "parallel-playback") {
        assert_eq!(status.workers, Some(2));
        assert_eq!(status.effective, VoxelPlaybackExecution::Parallel);
        assert_eq!(status.fallback, None);
    } else {
        assert_eq!(status.effective, VoxelPlaybackExecution::Serial);
        assert_eq!(
            status.fallback,
            Some(VoxelPlaybackFallback::FeatureDisabled)
        );
    }
    app.update();
    let world = app.world_mut();
    let model = world
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap());
    let mut clips =
        parse_animation_asset(include_str!("../examples/assets/arm.animations")).unwrap();
    clips.clips[0].looped = false;
    let duration = clips.clips[0].end_time;
    let library = world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(clips);
    // Multiple batches and two tables. Query order differs from allocation order.
    for i in 0..129 {
        let mut actor = world.spawn((
            SkeletonData::default(),
            VoxelModelRef(model.clone()),
            AnimationSet(library.clone()),
            ClipTransition::default(),
            AnimationPlayer {
                clip_name: "swing".into(),
                time: if i % 3 == 0 { 0. } else { duration - 0.01 },
                speed: 1.,
                playing: true,
            },
        ));
        if i % 2 != 0 {
            actor.insert(Transform::IDENTITY);
        }
    }
    let mut players = world.query::<(Entity, &AnimationPlayer)>();
    let expected: Vec<_> = players
        .iter(world)
        .filter(|(_, player)| player.time > 0.)
        .map(|(entity, _)| entity)
        .collect();
    assert_eq!(expected.len(), 86);
    app.update();
    let world = app.world_mut();
    let mut messages = world.resource_mut::<Messages<AnimationFinished>>();
    assert!(messages.drain().map(|m| m.entity).eq(expected));
    for (_, player) in players.iter(world) {
        let time = if player.playing { 0.02 } else { duration };
        assert!((player.time - time).abs() < f32::EPSILON);
    }
    app.update();
    assert!(
        app.world()
            .resource::<Messages<AnimationFinished>>()
            .is_empty()
    );
}
