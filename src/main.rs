//! Standalone viewer entry point. Register external sources before the asset server.
use animatrwr::{
    ViewerPlugin, VoxelAnimPlugin, VoxelHollowing,
    plugins::viewer::{AnimationViewer, BenchmarkPreset, LabBenchPlugin, configure_rwr_source},
};
use bevy::prelude::*;
use bevy::window::WindowResolution;
use std::path::PathBuf;

fn main() -> AppExit {
    let args: Vec<String> = std::env::args().collect();
    let benchmark = args.iter().any(|arg| arg == "--benchmark");
    let override_path = args
        .windows(2)
        .find(|pair| pair[0] == "--rwr-dir")
        .map(|pair| PathBuf::from(&pair[1]));
    let mut app = App::new();
    configure_rwr_source(&mut app, override_path.as_deref());
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: if cfg!(debug_assertions) {
                    "animatrwr (debug)"
                } else {
                    "animatrwr"
                }
                .into(),
                resolution: WindowResolution::new(800, 600),
                present_mode: if benchmark {
                    bevy::window::PresentMode::AutoNoVsync
                } else {
                    bevy::window::PresentMode::Fifo
                },
                resizable: !benchmark,
                ..default()
            }),
            ..default()
        }),
        VoxelAnimPlugin,
        ViewerPlugin {
            hollowing: VoxelHollowing::Faces,
        },
    ));
    if benchmark {
        if args.iter().any(|arg| arg == "--standard") {
            app.insert_resource(BenchmarkPreset::Standard);
        }
        if args.iter().any(|arg| arg == "--partial-grid") {
            app.insert_resource(animatrwr::plugins::viewer::PartialGrid);
        }
        app.world_mut()
            .resource_mut::<AnimationViewer>()
            .show_sticks = args.iter().any(|arg| arg == "--sticks");
        app.add_plugins(LabBenchPlugin);
    }
    app.run()
}
