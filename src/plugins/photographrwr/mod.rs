//! Windowless Photographrwr runtime and asset selection.
mod camera;
pub(super) mod capture;
mod catalogue;
pub(super) mod output;
mod runtime;
mod sampling;
pub(super) mod shutdown;
pub use capture::CapturedPhoto;
pub use runtime::{PhotoRequest, PhotographrwrPlugin, PreparedPhoto, Sampling};
pub use shutdown::run_headless;

use crate::assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use crate::catalog::{CatalogAssets, DiscoveredRwrFiles, ModelError, request_xml};
use bevy::asset::LoadState;
use bevy::prelude::*;
use std::path::{Path, PathBuf};

fn model_path<'a>(paths: &'a [PathBuf], name: &str) -> Result<&'a Path, String> {
    let matches: Vec<_> = paths
        .iter()
        .filter(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.eq_ignore_ascii_case(name))
        })
        .collect();
    match matches.as_slice() {
        [] => Err(format!("No discovered model matches '{name}'")),
        [path] => Ok(path.as_path()),
        _ => {
            let paths = matches
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>();
            Err(format!("Ambiguous model '{name}': {}", paths.join(", ")))
        }
    }
}

fn clip_key(animation: &VoxelAnimationAsset, name: &str) -> Result<String, String> {
    let names = &animation.name_to_index;
    if names.contains_key(name) {
        return Ok(name.to_owned());
    }
    let mut matches: Vec<_> = names
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .collect();
    // Several aliases may point at one clip. Choose a stable playback key.
    matches.sort_unstable();
    let Some(&(key, index)) = matches.first() else {
        return Err(format!("Animation '{name}' was not found"));
    };
    if matches.iter().any(|&(_, other)| other != index) {
        let keys = matches
            .iter()
            .map(|(key, _)| key.as_str())
            .collect::<Vec<_>>();
        return Err(format!("Ambiguous animation '{name}': {}", keys.join(", ")));
    }
    Ok(key.clone())
}

/// Strong XML handles retained until the selected files have loaded.
#[derive(Resource, Clone)]
pub struct PendingSelection {
    model: Option<Handle<RwrXmlAsset>>,
    animations: Handle<RwrXmlAsset>,
    clip: String,
}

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
    /// Resolve the stem before queuing XML. Pass `None` for `--all-models`.
    pub fn request(&self, model: Option<&str>, clip: &str) -> Result<PendingSelection, String> {
        let path = model
            .map(|name| model_path(&self.files.models, name))
            .transpose()?;
        if self.files.models.is_empty() {
            return Err("No RWR model candidates were discovered".into());
        }
        let animations = self
            .files
            .animations
            .as_deref()
            .ok_or("Missing soldier_animations.xml")?;
        Ok(PendingSelection {
            model: path.map(|path| request_xml(&self.assets.server, path)),
            animations: request_xml(&self.assets.server, animations),
            clip: clip.to_owned(),
        })
    }

    /// Check both requests for failure even while another file is still loading.
    pub fn ready(&self, pending: &PendingSelection) -> Result<bool, String> {
        let mut ready = true;
        for handle in pending.model.iter().chain([&pending.animations]) {
            if let Some(LoadState::Failed(error)) = self.assets.server.get_load_state(handle.id()) {
                return Err(error.to_string());
            }
            ready &= self.assets.ready(handle);
        }
        Ok(ready)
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
                ModelError::LoadFailed => format!("Failed to load model '{path}'"),
                ModelError::WrongType => {
                    format!("Expected model XML at '{path}', found animations")
                }
                ModelError::Incompatible { actual } => {
                    format!("Model '{path}' has {actual} particles, animations require {count}")
                }
            })?;
        let Some(asset) = self
            .assets
            .models
            .get(&model)
            .filter(|asset| !asset.points.is_empty())
        else {
            return Err(format!("Model '{path}' contains no renderable voxels"));
        };
        if asset.points.iter().any(|point| !point.position.is_finite()) {
            return Err(format!(
                "Model '{path}' contains non-finite voxel positions"
            ));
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
        let (animations, count) = self
            .assets
            .take_animations(pending.animations)
            .map_err(|error| format!("{path}: {error}"))?;
        let clip = clip_key(&animations, &pending.clip)?;
        let subject = if let Some(handle) = pending.model {
            Subject::Model(self.load_model(handle, count)?)
        } else {
            info!(
                "Photographrwr: {} catalogue candidates, clip '{clip}'",
                self.files.models.len()
            );
            Subject::Catalogue(self.files.models.clone())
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
