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
#[cfg(feature = "bevy")]
pub mod integration;
mod packages;
pub use packages::{
    AnimationOrigin, AssetLocation, DiscoveredPackage, PackageIndex, PackageKey, ResolvedPackage,
};

use discovery::{discover_vanilla_models, find_rwr_install_path, try_find_soldier_animations};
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
    pub fn discover(override_path: Option<&Path>) -> Result<(PathBuf, Self), String> {
        let root = find_rwr_install_path(override_path).ok_or_else(|| match override_path {
            Some(path) => format!(
                "Invalid --rwr-dir '{}': expected an installation directory",
                path.display()
            ),
            None => {
                "RWR installation not found. Pass --rwr-dir <path> to set it manually".to_owned()
            }
        })?;
        let models = discover_vanilla_models(&root).map_err(|error| {
            format!(
                "Could not scan RWR models under '{}': {error}",
                root.display()
            )
        })?;
        let animations = try_find_soldier_animations(&root)
            .map_err(|error| {
                format!(
                    "Could not scan RWR animations under '{}': {error}",
                    root.display()
                )
            })?
            .ok_or_else(|| format!("Missing soldier_animations.xml under '{}'", root.display()))?;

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
    pub fn model_path(&self, name: &str) -> Result<&Path, String> {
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
            [] => Err(format!("No discovered model matches '{name}'")),
            [index] => Ok(&self.models[*index]),
            matches => {
                let paths = matches
                    .iter()
                    .map(|&i| self.models[i].display().to_string())
                    .collect::<Vec<_>>();
                Err(format!("Ambiguous model '{name}': {}", paths.join(", ")))
            }
        }
    }
}

/// Resolve exact keys (including numeric aliases) before case-insensitive names.
pub fn clip_key(
    names: &HashMap<String, usize, impl std::hash::BuildHasher>,
    name: &str,
) -> Result<String, String> {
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
