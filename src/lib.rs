pub mod assets;
pub mod components;
pub mod discovery;
pub mod parsing;
pub mod plugins;
pub mod systems;
mod skeleton;

pub use components::{AnimationFinished, AnimationPlayer, AnimationSet, ClipTransition};
pub use plugins::voxel_anim::{spawn_voxel_character, VoxelAnimPlugin, VoxelAnimSet, VoxelRenderSettings};
pub use plugins::viewer::ViewerPlugin;

// Keep these macros at the source root so their embedded:// paths are stable.
fn register_viewer_assets(app: &mut bevy::prelude::App) {
    use bevy::asset::embedded_asset;
    embedded_asset!(app, "assets/soldier_agent_female_xmas.model");
    embedded_asset!(app, "assets/soldier.animations");
}
