use bevy::prelude::*;

#[derive(Copy, Clone, Debug)]
pub struct VoxelPoint {
    pub position: Vec3,
    pub color: LinearRgba,
    pub bone_index: u32,
}

#[derive(Component, Clone, Debug)]
pub struct SkeletonData {
    pub bone_matrices: [Mat4; 17],
}

impl Default for SkeletonData {
    fn default() -> Self {
        Self {
            bone_matrices: [Mat4::IDENTITY; 17],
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
