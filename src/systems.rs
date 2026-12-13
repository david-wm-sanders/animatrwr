//! Compatibility imports for code written before the plugin split.
pub use crate::plugins::viewer::{DemoCharacter, DiscoveredRwrFiles, setup_scene};
pub use crate::plugins::voxel_anim::{
    SkinnedBillboardMaterial, SkinnedUniforms, VoxelAnimPlugin, VoxelAnimSet,
    build_voxel_billboard_mesh, spawn_voxel_character,
};
