use bevy::asset::{io::Reader, AssetLoader, LoadContext};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use std::collections::HashMap;
use std::io::Error;

use crate::components::*;
use crate::parsing::{parse_animation_asset, parse_voxel_model};

#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelModelAsset {
    pub points: Vec<VoxelPoint>,
    /// Midpoint of the combined voxel and skeleton rest-pose bounds.
    pub rest_pose_center: Vec3,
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

#[derive(Default, TypePath)]
pub struct VoxelModelLoader;

impl AssetLoader for VoxelModelLoader {
    type Asset = VoxelModelAsset;
    type Settings = ();
    type Error = Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let xml_str =
            String::from_utf8(bytes).map_err(|e| Error::new(std::io::ErrorKind::InvalidData, e))?;
        parse_voxel_model(&xml_str)
    }

    fn extensions(&self) -> &[&str] {
        &["model"]
    }
}

#[derive(Default, TypePath)]
pub struct VoxelAnimationLoader;

impl AssetLoader for VoxelAnimationLoader {
    type Asset = VoxelAnimationAsset;
    type Settings = ();
    type Error = Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let xml_str =
            String::from_utf8(bytes).map_err(|e| Error::new(std::io::ErrorKind::InvalidData, e))?;
        parse_animation_asset(&xml_str)
    }

    fn extensions(&self) -> &[&str] {
        &["animations"]
    }
}
