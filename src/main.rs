//! Standalone viewer entry point. Register external sources before the asset server.
use animatrwr::{ViewerPlugin, VoxelAnimPlugin, plugins::viewer::configure_rwr_source};
use bevy::prelude::*;
use bevy::window::WindowResolution;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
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
                ..default()
            }),
            ..default()
        }),
        VoxelAnimPlugin,
        ViewerPlugin,
    ));
    app.run();
}
