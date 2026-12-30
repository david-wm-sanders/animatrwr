//! A separate test binary owns the process-global Bevy pool.
#![cfg(all(feature = "parallel-playback", not(target_arch = "wasm32")))]

use bevy::{
    prelude::*,
    tasks::{ComputeTaskPool, TaskPoolBuilder},
};
use bevy_voxel_anim::prelude::*;

#[test]
fn one_worker_falls_back_to_serial_at_registration() {
    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(VoxelPlaybackExecution::Parallel)
        .add_plugins(VoxelPlaybackPlugin);
    assert_eq!(
        *app.world().resource::<VoxelPlaybackStatus>(),
        VoxelPlaybackStatus {
            requested: VoxelPlaybackExecution::Parallel,
            effective: VoxelPlaybackExecution::Serial,
            workers: Some(1),
            fallback: Some(VoxelPlaybackFallback::SingleWorker),
        }
    );
    app.update();
}
