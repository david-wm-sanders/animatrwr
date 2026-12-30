//! GPU startup shared by windowless hosts. Each host supplies its camera,
//! runner cadence and explicit `AppExit`, and registers asset sources first.
use bevy::{app::ScheduleRunnerPlugin, prelude::*, window::ExitCondition, winit::WinitPlugin};
use bevy_voxel_anim::VoxelAnimPlugin;

pub(super) fn install(app: &mut App, runner: ScheduleRunnerPlugin) {
    app.add_plugins((
        super::synchronous_render_plugins()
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

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn captures_and_benchmarks_keep_the_render_app_on_the_host() {
    use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;

    #[cfg(feature = "multi_threaded")]
    assert!(DefaultPlugins.build().enabled::<PipelinedRenderingPlugin>());
    assert!(!super::synchronous_render_plugins().enabled::<PipelinedRenderingPlugin>());
}
