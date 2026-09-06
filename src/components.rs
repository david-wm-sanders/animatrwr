use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable, ShaderType)]
pub struct GpuPointVertex {
    pub position: [f32; 4],
    pub normal: [f32; 4],
    pub color: [f32; 4],
    pub bone_index: u32,
    pub _pad: u32,
}

#[derive(Component, Clone, Debug)]
pub struct SkeletonData {
    pub bone_matrices: [Mat4; 17],
}

impl Default for SkeletonData {
    fn default() -> Self {
        Self { bone_matrices: [Mat4::IDENTITY; 17] }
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

#[derive(Debug, Clone)]
pub struct Stick {
    pub a: u32,
    pub b: u32,
}