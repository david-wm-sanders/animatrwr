use bevy::prelude::*;
use bevy::asset::{AssetLoader, LoadContext, io::Reader};
use bevy::reflect::TypePath;
use std::collections::HashMap;
use std::io::Error;
use crate::components::*;
use crate::parsing::{parse_voxel_model, parse_animation_asset};

#[derive(Asset, TypePath, Debug, Clone)]
pub struct VoxelModelAsset {
    pub point_cloud: Vec<GpuPointVertex>,
    pub inverse_bind_poses: [Mat4; 17],
    pub bone_rest_positions: [Vec3; 17],
    pub sticks: Vec<Stick>,
    pub particle_rest_positions: HashMap<u32, Vec3>,
    pub particle_ids_in_order: Vec<u32>,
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
    pub positions: Vec<Vec3>
}

// ----------------------------------------------
// Asset loaders
// ----------------------------------------------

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
        let xml_str = String::from_utf8(bytes)
            .map_err(|e| Error::new(std::io::ErrorKind::InvalidData, e))?;

        // println!("=== MODEL XML CONTENT (first 500 chars) ===");
        // println!("{}", &xml_str[..xml_str.len().min(500)]);
        // println!("=== END ===");
        Ok(parse_voxel_model(&xml_str))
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
        let xml_str = String::from_utf8(bytes)
            .map_err(|e| Error::new(std::io::ErrorKind::InvalidData, e))?;
        Ok(parse_animation_asset(&xml_str))
    }

    fn extensions(&self) -> &[&str] {
        &["animation"]
    }
}