//! Load and animate voxel characters in Bevy.
//!
//! [`VoxelAnimPlugin`] provides the asset loaders, playback and two-pass billboard
//! renderer. [`ViewerPlugin`] adds the interactive demo and its camera, controls,
//! search picker and stress test.
//!
//! # Interactive viewer
//!
//! Register the external game directory before Bevy creates the asset server.
//! The viewer falls back to its embedded character if discovery fails.
//!
//! ```no_run
//! use animatrwr::{ViewerPlugin, VoxelAnimPlugin, plugins::viewer::configure_rwr_source};
//! use bevy::prelude::*;
//!
//! let mut app = App::new();
//! configure_rwr_source(&mut app, None);
//! app.add_plugins((DefaultPlugins, VoxelAnimPlugin, ViewerPlugin::default())).run();
//! ```
//!
//! # Custom applications
//!
//! See [`spawn_voxel_character`] for independent playback without viewer input.
//! Schedule custom input in [`VoxelAnimSet::Controls`] and read [`AnimationFinished`]
//! after [`VoxelAnimSet::Animate`]. Use [`VoxelRenderSettings`] for bind-pose and
//! bone-color diagnostics. [`VoxelAnimPlugin`] embeds the billboard shader.
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

pub use bevy_rwr_assets as assets;
pub use rwr_catalog::integration as catalog;
pub mod components;
pub use rwr_catalog::discovery;
pub mod parsing;
pub mod plugins;
pub mod systems;

pub use components::{
    AnimationFinished, AnimationPlayer, AnimationSet, ClipTransition, VoxelSpawnFailed,
};
pub use plugins::viewer::{ViewerPlugin, VoxelHollowing};
pub use plugins::voxel_anim::{
    VoxelAnimPlugin, VoxelAnimSet, VoxelRenderSettings, VoxelSpawnSet, spawn_voxel_character,
    spawn_voxel_character_with_playback,
};

// Keep these macros at the source root so their embedded:// paths are stable.
fn register_viewer_assets(app: &mut bevy::prelude::App) {
    use bevy::asset::embedded_asset;
    embedded_asset!(app, "assets/soldier_agent_female_xmas.model");
    embedded_asset!(app, "assets/soldier.animations");
}
