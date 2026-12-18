//! Asset loaders share UTF-8 decoding and delegate validation to the parsers.
use crate::{
    RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset, VoxelModelError,
    model::parse_voxel_model_with_source, parse_animation_asset,
};
use bevy::asset::{AssetLoader, LoadContext, io::Reader};
use bevy::reflect::TypePath;

/// Errors reported by the RWR loaders. Bevy supplies the asset path separately.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RwrAssetError {
    /// An open asset stream failed during reading.
    #[error("Cannot read RWR asset: {0}")]
    Io(#[from] std::io::Error),
    /// The asset bytes could not be decoded as UTF-8.
    #[error("Invalid RWR asset encoding: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    /// The generic XML loader could not choose a parser.
    #[error("Expected <model> or <animations> root, found {}", .0.as_deref().unwrap_or("no readable root"))]
    UnsupportedRoot(Option<String>),
    /// The model failed validation or conversion.
    #[error("{0}")]
    Model(#[from] VoxelModelError),
    /// The animation document or clip timing is invalid.
    #[error("{0}")]
    Animation(#[from] rwr_data::Error),
}

async fn read_xml(reader: &mut dyn Reader) -> Result<String, RwrAssetError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await?;
    // Keep the decoding offset without retaining the whole file on failure.
    String::from_utf8(bytes).map_err(|error| error.utf8_error().into())
}

/// Loads standalone `.model` files.
#[derive(Default, TypePath)]
pub struct VoxelModelLoader;

impl AssetLoader for VoxelModelLoader {
    type Asset = VoxelModelAsset;
    type Settings = ();
    type Error = RwrAssetError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let xml_str = read_xml(reader).await?;
        Ok(parse_voxel_model_with_source(
            &xml_str,
            &load_context.path().to_string(),
        )?)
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
    type Error = RwrAssetError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let xml_str = read_xml(reader).await?;
        Ok(parse_animation_asset(&xml_str)?)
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
    type Error = RwrAssetError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let xml = read_xml(reader).await?;
        let root = rwr_data::xml_root_tag(&xml);
        match root.as_deref() {
            Some("model") => Ok(RwrXmlAsset::Model(parse_voxel_model_with_source(
                &xml,
                &load_context.path().to_string(),
            )?)),
            Some("animations") => Ok(RwrXmlAsset::Animations(parse_animation_asset(&xml)?)),
            _ => Err(RwrAssetError::UnsupportedRoot(root)),
        }
    }

    fn extensions(&self) -> &[&str] {
        &["xml"]
    }
}

#[cfg(test)]
mod tests {
    use super::{Reader, RwrAssetError, read_xml};
    use bevy::{
        asset::io::{ReaderNotSeekableError, SeekableReader},
        tasks::{block_on, futures_lite::AsyncRead},
    };
    use std::{
        io,
        pin::Pin,
        task::{Context, Poll},
    };

    struct FailedStream;

    impl AsyncRead for FailedStream {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut [u8],
        ) -> Poll<io::Result<usize>> {
            Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()))
        }
    }

    impl Reader for FailedStream {
        fn seekable(&mut self) -> Result<&mut dyn SeekableReader, ReaderNotSeekableError> {
            Err(ReaderNotSeekableError)
        }
    }

    #[test]
    fn stream_failure_preserves_the_io_error_kind() {
        assert!(matches!(
            block_on(read_xml(&mut FailedStream)),
            Err(RwrAssetError::Io(error)) if error.kind() == io::ErrorKind::ConnectionReset
        ));
    }
}
