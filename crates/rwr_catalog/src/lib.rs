//! Discover installed, Workshop and named package roots without loading a renderer.
//!
//! Use [`discovery::DiscoveryOptions`] to locate roots, then
//! [`discovery::DiscoveredRoots::packages`] for directory-only inventory.
//! [`PackageIndex::new`] indexes those directories. [`PackageIndex::resolve`]
//! scans only the selected roster and identifies its animation source.
//!
//! [`Catalog::discover`] returns the installation root and an index of relative
//! paths. Use [`Catalog::model_path`] to resolve a unique file stem. Discovery
//! identifies candidates. Loading checks the model against the animation frames.
//!
//! Enable the optional `bevy` feature to use `rwr_catalog::integration`.
//! Call `configure_rwr_source` for viewer fallback or `try_configure_rwr_source`
//! for strict discovery before Bevy creates its asset server. Use `CatalogAssets`
//! for selected requests or `CatalogLoading` for the whole catalogue.
pub mod discovery;
mod error;
pub use error::{CompatibilityError, DiscoveryError, PackageCandidate, SelectionError};
#[cfg(feature = "bevy")]
pub mod integration;
mod packages;
pub use packages::{
    AnimationOrigin, AssetLocation, DiscoveredPackage, PackageIndex, PackageKey, ResolvedPackage,
};

use discovery::{discover_vanilla_models, installation, try_find_soldier_animations};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Ordered paths relative to an installation or a custom asset source.
#[derive(Default, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy::prelude::Resource))]
pub struct Catalog {
    models: Vec<PathBuf>,
    animations: Option<PathBuf>,
    stems: HashMap<String, Vec<usize>>,
}

impl Catalog {
    /// Resolve an override or Steam installation, requiring both scans to succeed.
    /// Join the returned root to each relative path to read the files.
    pub fn discover(override_path: Option<&Path>) -> Result<(PathBuf, Self), DiscoveryError> {
        let root = installation(override_path)?;
        let models =
            discover_vanilla_models(&root).map_err(|source| DiscoveryError::ScanModels {
                root: root.clone(),
                source,
            })?;
        let animations = try_find_soldier_animations(&root)?
            .ok_or_else(|| DiscoveryError::MissingAnimations(root.clone()))?;

        let files = Self::relative_to(&root, models, Some(animations));
        Ok((root, files))
    }

    fn relative_to(root: &Path, models: Vec<PathBuf>, animations: Option<PathBuf>) -> Self {
        let relative = |file: PathBuf| file.strip_prefix(root).ok().map(PathBuf::from);
        Self::new(
            models.into_iter().filter_map(relative).collect(),
            animations.and_then(relative),
        )
    }

    /// Index source-relative paths in the supplied order, retaining ambiguous stems.
    pub fn new(models: Vec<PathBuf>, animations: Option<PathBuf>) -> Self {
        let mut stems = HashMap::<String, Vec<usize>>::new();
        for (index, path) in models.iter().enumerate() {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                stems
                    .entry(stem.to_ascii_lowercase())
                    .or_default()
                    .push(index);
            }
        }
        Self {
            models,
            animations,
            stems,
        }
    }

    /// All model candidates in discovery order.
    pub fn models(&self) -> &[PathBuf] {
        &self.models
    }

    /// Shared animation file, if present.
    pub fn animations(&self) -> Option<&Path> {
        self.animations.as_deref()
    }

    /// Match an exact indexed XML path or one complete stem, ignoring ASCII case for stems.
    pub fn model_path(&self, name: &str) -> Result<&Path, SelectionError> {
        if name.to_ascii_lowercase().ends_with(".xml") {
            let normalized = name.replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR);
            if let Some(path) = self
                .models
                .iter()
                .find(|p| p.as_os_str() == normalized.as_str())
            {
                return Ok(path);
            }
        }
        match self
            .stems
            .get(&name.to_ascii_lowercase())
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            [] => Err(SelectionError::ModelNotFound(name.into())),
            [index] => Ok(&self.models[*index]),
            matches => Err(SelectionError::AmbiguousModel {
                name: name.into(),
                candidates: matches.iter().map(|&i| self.models[i].clone()).collect(),
            }),
        }
    }
}

/// Resolve exact keys (including numeric aliases) before case-insensitive names.
pub fn clip_key(
    names: &HashMap<String, usize, impl std::hash::BuildHasher>,
    name: &str,
) -> Result<String, SelectionError> {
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
        return Err(SelectionError::ClipNotFound(name.into()));
    };
    if matches.iter().any(|&(_, other)| other != index) {
        return Err(SelectionError::AmbiguousClip {
            name: name.into(),
            candidates: matches.into_iter().map(|(key, _)| key.clone()).collect(),
        });
    }
    Ok(key.clone())
}
