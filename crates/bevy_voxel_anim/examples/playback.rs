//! Run with `cargo run -p bevy_voxel_anim --example playback`.
//! To request workers, run
//! `cargo run -p bevy_voxel_anim --features parallel-playback --example playback -- --parallel`.
//! Advance a bundled arm in 100 ms steps and print its tip position for one loop.
use bevy::{prelude::*, time::TimeUpdateStrategy};
use bevy_voxel_anim::prelude::*;
use std::time::{Duration, Instant};

#[expect(clippy::print_stdout, reason = "The example prints the arm trajectory")]
fn main() -> Result<(), String> {
    let mut app = App::new();
    let parallel = std::env::args_os().skip(1).any(|arg| arg == "--parallel");
    if parallel {
        app.insert_resource(VoxelPlaybackExecution::Parallel);
    }
    // For rendering, use DefaultPlugins, VoxelAnimPlugin and a Camera3d.
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/examples/assets").into(),
            ..default()
        },
        VoxelPlaybackPlugin,
    ))
    // Asset loading may take several updates. Start every run at the same pose.
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));

    if parallel {
        eprintln!("{:?}", app.world().resource::<VoxelPlaybackStatus>());
    }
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
            return Err(failure.reason.to_string());
        }
        if let Some(pose) = world.get::<SkeletonData>(arm) {
            let player = world
                .get::<AnimationPlayer>(arm)
                .ok_or("Arm has no animation player")?;
            let tip = pose
                .particle_positions
                .get(2)
                .ok_or("Arm has no tip particle")?;
            println!("{:.1}s  tip {tip}", player.time);
            if frames == 0 {
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                    100,
                )));
            }
            frames += 1;
        } else {
            if start.elapsed() >= Duration::from_secs(10) {
                return Err("Loading timed out".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Ok(())
}
