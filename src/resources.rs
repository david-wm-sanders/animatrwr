use bevy::prelude::*;
use std::collections::HashMap;
use crate::assets::*;

#[derive(Resource, Default)]
pub struct ModelLibrary {
    pub models: HashMap<String, Handle<VoxelModelAsset>>,
}

#[derive(Resource)]
pub struct GlobalAnimationAsset(pub Handle<VoxelAnimationAsset>);