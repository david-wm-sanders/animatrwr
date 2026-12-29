//! Windowless Photographrwr runtime and asset selection.
mod camera;
pub(super) mod capture;
mod catalogue;
pub(super) mod output;
mod runtime;
mod sampling;
pub(super) mod shutdown;
mod sticks;
pub use capture::CapturedPhoto;
pub use runtime::{PhotoRequest, PhotographrwrPlugin, PreparedPhoto, Sampling, SkeletonMode};
pub use shutdown::{
    run_headless, run_headless_package, run_headless_package_with_raster,
    run_headless_package_with_renderer, run_headless_package_with_rotation,
};

use bevy::prelude::*;
use bevy_rwr_assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use rwr_catalog::clip_key;
use rwr_catalog::integration::{
    CatalogAssets, CatalogLoadError, DiscoveredRwrFiles, ModelError, PendingSelection,
};
use std::path::PathBuf;

/// The individual model or ordered candidates for a catalogue export.
#[derive(Debug)]
pub enum Subject {
    /// Validated full-detail source model.
    Model(Handle<VoxelModelAsset>),
    /// Paths relative to the RWR source, deferred until catalogue export.
    Catalogue(Vec<PathBuf>),
}

/// Typed assets and a playback key ready for character preparation.
#[derive(Resource, Debug)]
pub struct Selection {
    /// Requested subject.
    pub subject: Subject,
    /// Shared soldier animations.
    pub animations: Handle<VoxelAnimationAsset>,
    /// Exact name or numeric alias accepted by the animation player.
    pub clip: String,
}

/// Bevy system parameter for loading a single Photographrwr request.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SelectionLoader<'w> {
    files: Res<'w, DiscoveredRwrFiles>,
    assets: CatalogAssets<'w>,
}

impl SelectionLoader<'_> {
    /// Resolve the stem before queuing XML. Pass `None` for `render catalogue`.
    pub fn request(&self, model: Option<&str>, clip: &str) -> Result<PendingSelection, String> {
        self.assets
            .request(&self.files, model, clip)
            .map_err(|error| error.to_string())
    }

    /// Report failures even while other requests are outstanding.
    pub fn ready(&self, pending: &PendingSelection) -> Result<bool, String> {
        self.assets
            .selection_ready(pending)
            .map_err(|error| error.to_string())
    }

    fn load_model(
        &mut self,
        handle: Handle<RwrXmlAsset>,
        count: usize,
    ) -> Result<Handle<VoxelModelAsset>, String> {
        let path = handle
            .path()
            .ok_or("Missing source path for requested model")?
            .to_string();
        let model = self
            .assets
            .take_model(handle, count)
            .map_err(|error| match error {
                ModelError::LoadFailed(source) => source.to_string(),
                ModelError::Unavailable => format!("Failed to load model '{path}'"),
                ModelError::NoPoints => format!("Model '{path}' contains no renderable voxels"),
                ModelError::WrongType => {
                    format!("Expected model XML at '{path}', found animations")
                }
                ModelError::Incompatible { actual, required } => {
                    format!("Model '{path}' has {actual} particles, animations require {required}")
                }
                other => format!("Model '{path}': {other}"),
            })?;
        if !self.assets.models.contains(&model) {
            return Err(format!("Model '{path}' is no longer available"));
        }
        Ok(model)
    }

    /// Consume ready XML assets once, validating the clip before publishing handles.
    pub fn resolve(&mut self, pending: PendingSelection) -> Result<Selection, String> {
        let path = pending
            .animations
            .path()
            .map(ToString::to_string)
            .unwrap_or_default();
        let (animations, count) =
            self.assets
                .take_animations(pending.animations)
                .map_err(|error| match error {
                    CatalogLoadError::LoadFailed(source) => source.to_string(),
                    other => format!("{path}: {other}"),
                })?;
        let clip = clip_key(&animations.name_to_index, &pending.clip)
            .map_err(|error| error.to_string())?;
        let subject = if let Some(handle) = pending.model {
            Subject::Model(self.load_model(handle, count)?)
        } else {
            info!(
                "Photographrwr: {} catalogue candidates, clip '{clip}'",
                self.files.models().len()
            );
            Subject::Catalogue(self.files.models().to_vec())
        };
        Ok(Selection {
            subject,
            animations: self.assets.animations.add(animations),
            clip,
        })
    }
}

#[cfg(test)]
mod tests;
