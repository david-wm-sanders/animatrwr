//! Run with `cargo run -p bevy_voxel_anim --example playback`.
//! Advance a bundled arm in 100 ms steps and print its tip position for one loop.
use bevy::{prelude::*, render::storage::ShaderBuffer, time::TimeUpdateStrategy};
use bevy_voxel_anim::prelude::*;
use std::time::{Duration, Instant};

fn main() {
    let mut app = App::new();
    // A graphical host can use DefaultPlugins and a Camera3d instead.
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        AssetPlugin {
            file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/examples/assets").into(),
            ..default()
        },
        bevy::mesh::MeshPlugin,
    ))
    .init_asset::<ShaderBuffer>()
    .add_plugins(VoxelAnimPlugin)
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));

    let world = app.world_mut();
    let server = world.resource::<AssetServer>();
    let model = server.load("arm.model");
    let clips = server.load("arm.animations");
    let arm = spawn_voxel_character(
        &mut world.commands(),
        model,
        clips,
        "swing",
        Transform::IDENTITY,
    );
    world.flush();

    let start = Instant::now();
    let mut frames = 0;
    while frames < 20 {
        app.update();
        let world = app.world();
        if let Some(failure) = world.get::<VoxelSpawnFailed>(arm) {
            panic!("{}", failure.reason);
        }
        if let Some(pose) = world.get::<SkeletonData>(arm) {
            let player = world.get::<AnimationPlayer>(arm).unwrap();
            println!("{:.1}s  tip {}", player.time, pose.particle_positions[2]);
            frames += 1;
        } else {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "Loading timed out"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
