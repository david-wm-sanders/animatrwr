//! GPU startup shared by windowless hosts. Each host supplies its camera,
//! runner cadence and explicit `AppExit`, and registers asset sources first.
use bevy::{app::ScheduleRunnerPlugin, prelude::*, window::ExitCondition, winit::WinitPlugin};
use bevy_voxel_anim::VoxelAnimPlugin;

pub(super) fn install(app: &mut App, runner: ScheduleRunnerPlugin) {
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
        runner,
        VoxelAnimPlugin,
    ));
}
