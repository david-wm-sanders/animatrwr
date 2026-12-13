//! Asset loaders share UTF-8 decoding and delegate validation to the parsers.
use bevy::asset::{io::Reader, AssetLoader, LoadContext};
use bevy::reflect::TypePath;
use std::io::Error;
use crate::parsing::{parse_animation_asset, parse_voxel_model_with_source};

use super::{VoxelModelAsset, VoxelAnimationAsset, RwrXmlAsset};

async fn read_xml(reader: &mut dyn Reader) -> Result<String, Error> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await?;
    String::from_utf8(bytes).map_err(|error| Error::new(std::io::ErrorKind::InvalidData, error))
}

/// Loads standalone `.model` files.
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
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let xml_str = read_xml(reader).await?;
        parse_voxel_model_with_source(&xml_str, &load_context.path().to_string())
    }

    fn extensions(&self) -> &[&str] {
        &["model"]
    }
}


/// Loads standalone `.animations` files.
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
        let xml_str = read_xml(reader).await?;
        parse_animation_asset(&xml_str)
    }

    fn extensions(&self) -> &[&str] {
        &["animations"]
    }
}


/// Dispatches `.xml` files by their root element.
#[derive(Default, TypePath)]
pub struct RwrXmlLoader;

impl AssetLoader for RwrXmlLoader {
    type Asset = RwrXmlAsset;
    type Settings = ();
    type Error = Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let xml = read_xml(reader).await?;
        match crate::parsing::xml_root_tag(&xml).as_deref() {
            Some("model") => parse_voxel_model_with_source(
                &xml,
                &load_context.path().to_string(),
            )
            .map(RwrXmlAsset::Model),
            Some("animations") => {
                parse_animation_asset(&xml).map(RwrXmlAsset::Animations)
            }
            _ => Err(Error::new(
                std::io::ErrorKind::InvalidData,
                "Unsupported RWR XML root; expected model or animations",
            )),
        }
    }

    fn extensions(&self) -> &[&str] {
        &["xml"]
    }
}
