//! Typed game assets shared by embedded files and the external XML loader.
mod loaders;
pub use loaders::{RwrXmlLoader, VoxelAnimationLoader, VoxelModelLoader};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use std::collections::HashMap;
use crate::components::*;

#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelModelAsset {
    pub points: Vec<VoxelPoint>,
    /// Midpoint of the combined voxel and skeleton rest-pose bounds.
    pub rest_pose_center: Vec3,
    pub rest_particle_positions: Vec<Vec3>,
    pub inverse_bind_poses: [Mat4; MAX_BONES],
    pub bone_rest_dirs: [Vec3; MAX_BONES],
    /// Rest-space secondary axes and neighboring bones used to stabilize twist.
    pub bone_rest_axes: [Vec3; MAX_BONES],
    pub bone_reference_indices: [Option<usize>; MAX_BONES],
    pub stick_particle_indices: Vec<(usize, usize)>,
    pub particle_count: usize,
}

#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelAnimationAsset {
    pub clips: Vec<AnimationClip>,
    pub name_to_index: HashMap<String, usize>,
}

/// Parsed RWR XML. The root tag determines which runtime asset it contains.
#[expect(clippy::large_enum_variant, reason = "Preserve the public variant types of this temporary loading asset")]
#[derive(Asset, TypePath, Debug, Clone)]
pub enum RwrXmlAsset {
    Model(VoxelModelAsset),
    Animations(VoxelAnimationAsset),
}

#[derive(Debug, Clone)]
pub struct AnimationClip {
    pub looped: bool,
    pub end_time: f32,
    pub speed: f32,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone)]
pub struct Keyframe {
    pub time: f32,
    pub positions: Vec<Vec3>,
}
