//! Interactive RWR viewer, LAB BENCH and [Photographrwr](plugins::photographrwr).
//!
//! [`bevy_voxel_anim::VoxelAnimPlugin`] provides the asset loaders, playback and two-pass billboard
//! renderer. [`ViewerPlugin`] adds the interactive demo and its camera, controls,
//! search picker and stress test.
//!
//! # Interactive viewer
//!
//! Register the external game directory before Bevy creates the asset server.
//! The viewer falls back to its embedded character if discovery fails.
//!
//! ```no_run
//! use animatrwr::ViewerPlugin;
//! use bevy::prelude::*;
//! use bevy_voxel_anim::VoxelAnimPlugin;
//! use rwr_catalog::integration::configure_rwr_source;
//!
//! let mut app = App::new();
//! configure_rwr_source(&mut app, None);
//! app.add_plugins((DefaultPlugins, VoxelAnimPlugin, ViewerPlugin::default())).run();
//! ```
//!
//! # Custom applications
//!
//! For independent playback see [`bevy_voxel_anim::spawn_voxel_character`].
//! For windowless capture use [`plugins::photographrwr::run_headless`], which
//! creates its own app and requires a compatible installation and GPU.
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

pub mod plugins;
pub use plugins::viewer::ViewerPlugin;

// Keep these macros at the source root so their embedded:// paths are stable.
fn register_viewer_assets(app: &mut bevy::prelude::App) {
    use bevy::asset::embedded_asset;
    embedded_asset!(app, "assets/soldier_agent_female_xmas.model");
    embedded_asset!(app, "assets/soldier.animations");
}
