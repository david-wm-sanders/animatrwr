use bevy::prelude::*;
use std::collections::HashMap;
use crate::components::*;

#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelModelAsset {
    pub point_cloud: Vec<GpuPointVertex>,
    pub inverse_bind_poses: [Mat4; 17],
    pub bone_rest_positions: [Vec3; 17],
    pub sticks: Vec<Stick>,
    pub particle_rest_positions: HashMap<u32, Vec3>,
}

#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelAnimationAsset {
    pub clips: Vec<AnimationClip>,
    pub name_to_index: HashMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct AnimationClip {
    pub name: String,
    pub looped: bool,
    pub end_time: f32,
    pub speed: f32,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone)]
pub struct Keyframe {
    pub time: f32,
    pub positions: HashMap<u32, Vec3>,
}

// ----------------------------------------------
// Asset loaders
// ----------------------------------------------

use bevy::asset::{AssetLoader, LoadContext, io::Reader};
use bevy::utils::BoxedFuture;
use std::io::Error;

#[derive(Default)]
pub struct VoxelModelLoader;

impl AssetLoader for VoxelModelLoader {
    type Asset = VoxelModelAsset;
    type Settings = ();
    type Error = Error;

    fn load<'a>(
        &'a self,
        reader: &'a mut Reader,
        _settings: &'a (),
        _load_context: &'a mut LoadContext,
    ) -> BoxedFuture<'a, Result<Self::Asset, Self::Error>> {
        Box::pin(async move {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await?;
            let xml_str = String::from_utf8(bytes)
                .map_err(|e| Error::new(std::io::ErrorKind::InvalidData, e))?;
            let asset = parse_voxel_model(&xml_str);
            Ok(asset)
        })
    }

    fn extensions(&self) -> &[&str] {
        &["voxel"]
    }
}

#[derive(Default)]
pub struct VoxelAnimationLoader;

impl AssetLoader for VoxelAnimationLoader {
    type Asset = VoxelAnimationAsset;
    type Settings = ();
    type Error = Error;

    fn load<'a>(
        &'a self,
        reader: &'a mut Reader,
        _settings: &'a (),
        _load_context: &'a mut LoadContext,
    ) -> BoxedFuture<'a, Result<Self::Asset, Self::Error>> {
        Box::pin(async move {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await?;
            let xml_str = String::from_utf8(bytes)
                .map_err(|e| Error::new(std::io::ErrorKind::InvalidData, e))?;
            let asset = parse_animation_asset(&xml_str);
            Ok(asset)
        })
    }

    fn extensions(&self) -> &[&str] {
        &["anim"]
    }
}