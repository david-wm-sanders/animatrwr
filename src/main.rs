//! Standalone viewer entry point. Register external sources before the asset server.
mod cli;

use animatrwr::{
    ViewerPlugin, VoxelAnimPlugin,
    plugins::viewer::{AnimationViewer, BenchmarkPreset, LabBenchPlugin, configure_rwr_source},
};
use bevy::prelude::*;
use bevy::window::WindowResolution;
use cli::Cli;

fn main() -> AppExit {
    let args = Cli::parse_validated();
    if args.render {
        eprintln!("Photographrwr arguments validated. Headless rendering is not yet available.");
        return AppExit::error();
    }
    let benchmark = args.benchmark;
    let mut app = App::new();
    configure_rwr_source(&mut app, args.rwr_dir.as_deref());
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
        ViewerPlugin::default(),
    ));
    if benchmark {
        if args.standard {
            app.insert_resource(BenchmarkPreset::Standard);
        }
        if args.partial_grid {
            app.insert_resource(animatrwr::plugins::viewer::PartialGrid);
        }
        app.world_mut()
            .resource_mut::<AnimationViewer>()
            .show_sticks = args.sticks;
        app.add_plugins(LabBenchPlugin);
    }
    app.run()
}
