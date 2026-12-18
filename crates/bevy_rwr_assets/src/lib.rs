//! Typed game assets shared by embedded files and the external XML loader.
//!
//! Install [`RwrAssetPlugin`] after Bevy's asset plugin for loading without a
//! renderer. The animation plugin installs it automatically when absent.
//! Load `.model` as [`VoxelModelAsset`], `.animations` as [`VoxelAnimationAsset`]
//! and `.xml` as [`RwrXmlAsset`] for dispatch by document root.
//!
//! [`parse_voxel_model`] keeps the first binding and renders only points assigned
//! to the first [`MAX_BONES`] sticks. [`parse_animation_asset`] validates timing.
//! Check frame sizes and model compatibility before playback. For complete source
//! records and strict validation, use [`rwr_data`] directly.
#![warn(missing_docs)]
use bevy::prelude::*;
use bevy::reflect::TypePath;
use std::collections::HashMap;

mod animation;
mod loaders;
mod model;
mod position;
mod skeleton;

pub use animation::parse_animation_asset;
pub use loaders::{RwrAssetError, RwrXmlLoader, VoxelAnimationLoader, VoxelModelLoader};
pub use model::{VoxelModelError, parse_voxel_model};
pub use position::{VoxelPosition, VoxelPositionError};
pub use skeleton::bone_rotation;

/// Registers RWR assets and their standalone and root-dispatched XML loaders.
/// Install after Bevy's `AssetPlugin`.
pub struct RwrAssetPlugin;

impl Plugin for RwrAssetPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<VoxelModelAsset>()
            .init_asset::<VoxelAnimationAsset>()
            .init_asset::<RwrXmlAsset>()
            .init_asset_loader::<VoxelModelLoader>()
            .init_asset_loader::<VoxelAnimationLoader>()
            .init_asset_loader::<RwrXmlLoader>();
    }
}

/// Maximum supported sticks per character, mirrored in `skinned_billboard.wesl`.
pub const MAX_BONES: usize = 17;

/// A voxel in model rest space, rigidly attached to one stick.
#[derive(Copy, Clone, Debug)]
pub struct VoxelPoint {
    /// Checked billboard centre in model rest coordinates.
    pub position: VoxelPosition,
    /// Linear RGBA before packing for the GPU.
    pub color: LinearRgba,
    /// Zero-based index into the supported sticks.
    pub bone_index: u32,
}

/// Rest geometry and precomputed binding data shared by instances of one model.
#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelModelAsset {
    /// Bound voxels in their original file order.
    pub points: Vec<VoxelPoint>,
    /// Number of bound voxels. Keep this equal to `points.len()` when constructing
    /// a model directly or changing the length of its points.
    pub point_count: usize,
    /// Midpoint of the combined voxel and skeleton rest-pose bounds.
    pub rest_pose_center: Vec3,
    /// Joint positions in model space, ordered as in the source skeleton.
    pub rest_particle_positions: Vec<Vec3>,
    /// Translations from rest space to each stick’s origin.
    pub inverse_bind_poses: [Mat4; MAX_BONES],
    /// Unit directions from the first particle of each stick to the second.
    pub bone_rest_dirs: [Vec3; MAX_BONES],
    /// Rest-space secondary axes for callers of [`bone_rotation`].
    /// Shortest-arc playback in `bevy_voxel_anim` uses only [`Self::bone_rest_dirs`].
    pub bone_rest_axes: [Vec3; MAX_BONES],
    /// Optional neighboring sticks for callers of [`bone_rotation`].
    pub bone_reference_indices: [Option<usize>; MAX_BONES],
    /// Pairs of dense particle indices in constraint order.
    pub stick_particle_indices: Vec<(usize, usize)>,
    /// Number of positions required in each compatible animation frame.
    pub particle_count: usize,
}

/// Clips loaded from one animation file.
#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelAnimationAsset {
    /// Clips in XML order.
    pub clips: Vec<AnimationClip>,
    /// Clip comment and zero-based decimal aliases mapped to clip indices.
    pub name_to_index: HashMap<String, usize>,
}

/// Parsed RWR XML. The root tag determines which runtime asset it contains.
#[expect(
    clippy::large_enum_variant,
    reason = "Preserve the public variant types of this temporary loading asset"
)]
#[derive(Asset, TypePath, Debug, Clone)]
pub enum RwrXmlAsset {
    /// Geometry and skeleton from a `<model>` document.
    Model(VoxelModelAsset),
    /// Clip collection from an `<animations>` document.
    Animations(VoxelAnimationAsset),
}

/// A timed sequence of poses for a single action.
#[derive(Debug, Clone)]
pub struct AnimationClip {
    /// Whether the clock wraps at the end of the clip.
    pub looped: bool,
    /// Clip duration in seconds, including any gap after the last frame.
    pub end_time: f32,
    /// Source playback multiplier. Defaults to one when omitted.
    pub speed: f32,
    /// Poses sorted by ascending timestamp.
    pub keyframes: Vec<Keyframe>,
}

/// Particle positions at a single point in clip time.
#[derive(Debug, Clone)]
pub struct Keyframe {
    /// Time from the start of the clip in seconds.
    pub time: f32,
    /// Model-space positions in skeleton particle order.
    pub positions: Vec<Vec3>,
}
