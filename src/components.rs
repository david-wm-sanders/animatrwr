use bevy::prelude::*;

pub const MAX_BONES: usize = 17;

#[derive(Copy, Clone, Debug)]
pub struct VoxelPoint {
    pub position: Vec3,
    pub color: LinearRgba,
    pub bone_index: u32,
}

#[derive(Component, Clone, Debug)]
pub struct SkeletonData {
    pub bone_matrices: [Mat4; MAX_BONES],
}

impl Default for SkeletonData {
    fn default() -> Self {
        Self {
            bone_matrices: [Mat4::IDENTITY; MAX_BONES],
        }
    }
}

#[derive(Component, Clone)]
pub struct SkeletonRef(pub Entity);

#[derive(Component)]
pub struct ModelInstance {
    pub model_name: String,
}

#[derive(Component)]
pub struct AnimationPlayer {
    pub clip_name: String,
    pub time: f32,
    pub playing: bool,
    pub speed: f32,
}
