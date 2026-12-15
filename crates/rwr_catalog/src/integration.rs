//! Optional Bevy asset source and typed catalogue loading.
mod compatibility;
mod sources;
pub use crate::Catalog as DiscoveredRwrFiles;
use crate::discovery::{discover_vanilla_models, find_rwr_install_path, find_soldier_animations};
use bevy::asset::{
    LoadState,
    io::{AssetSourceBuilder, file::FileAssetReader},
};
use bevy::prelude::*;
use bevy_rwr_assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
pub use compatibility::{CompatibilityReport, PackageCheck, check_package};
pub use sources::{ActivePackage, PackageRequest, RegisteredRoots};
use std::path::{Path, PathBuf};

/// Register the external catalogue before `DefaultPlugins`, allowing viewer fallback.
pub fn configure_rwr_source(app: &mut App, override_path: Option<&Path>) {
    let Some(root) = find_rwr_install_path(override_path) else {
        warn!(
            "RWR installation path could not be resolved; using bundled fallback assets (pass --rwr-dir <path> to set it manually)"
        );
        return;
    };
    // The viewer can still publish partial discovery results and show its demo.
    let models = discover_vanilla_models(&root).unwrap_or_else(|error| {
        warn!("Could not scan RWR models: {error}");
        Vec::new()
    });
    let animations = find_soldier_animations(&root);
    let files = DiscoveredRwrFiles::relative_to(&root, models, animations);
    register_source(app, root, files);
}

/// Discover vanilla files and register the `rwr` source before `DefaultPlugins`.
///
/// Returns an error for an unresolved installation, failed directory scan or
/// missing shared animation file. Only registers the source on success.
pub fn try_configure_rwr_source(app: &mut App, override_path: Option<&Path>) -> Result<(), String> {
    let (root, files) = DiscoveredRwrFiles::discover(override_path)?;
    register_source(app, root, files);
    Ok(())
}

fn register_source(app: &mut App, root: PathBuf, files: DiscoveredRwrFiles) {
    info!(
        "RWR discovery produced {} model candidates; soldier animations: {}",
        files.models.len(),
        files
            .animations
            .as_ref()
            .map_or("not found".to_owned(), |p| p.display().to_string())
    );
    sources::register(app, "rwr".into(), root);
    app.insert_resource(files);
}

/// Queue a path relative to the registered RWR source.
pub fn request_xml(server: &AssetServer, path: &Path) -> Handle<RwrXmlAsset> {
    server.load(bevy::asset::AssetPath::from_path_buf(path.to_owned()).with_source("rwr"))
}

/// Transfer loaded XML into typed storage exactly once.
#[derive(bevy::ecs::system::SystemParam)]
pub struct CatalogAssets<'w> {
    pub server: Res<'w, AssetServer>,
    pub package: Option<Res<'w, ActivePackage>>,
    xml: ResMut<'w, Assets<RwrXmlAsset>>,
    pub models: ResMut<'w, Assets<VoxelModelAsset>>,
    pub animations: ResMut<'w, Assets<VoxelAnimationAsset>>,
}

/// Reasons a completed request cannot supply a compatible model.
#[derive(Debug)]
pub enum ModelError {
    LoadFailed,
    WrongType,
    NoPoints,
    Incompatible { actual: usize },
}

impl CatalogAssets<'_> {
    /// Queue a model from the active catalogue, including deferred catalogue exports.
    pub fn request_model(&self, path: &Path) -> Handle<RwrXmlAsset> {
        match self.package.as_deref() {
            Some(package) => package.request_model(&self.server, path),
            None => request_xml(&self.server, path),
        }
    }

    fn request_library(&self, path: &Path) -> Handle<RwrXmlAsset> {
        match self.package.as_deref() {
            Some(package) => package.request_library(&self.server, path),
            None => request_xml(&self.server, path),
        }
    }

    /// True when a request has either loaded or failed.
    pub fn ready(&self, handle: &Handle<RwrXmlAsset>) -> bool {
        self.xml.contains(handle.id())
            || matches!(
                self.server.get_load_state(handle.id()),
                Some(bevy::asset::LoadState::Failed(_))
            )
    }

    /// Consume a completed request and check the shared frame size.
    pub fn take_animations(
        &mut self,
        handle: Handle<RwrXmlAsset>,
    ) -> Result<(VoxelAnimationAsset, usize), String> {
        let asset = match self.xml.remove(handle.id()) {
            Some(RwrXmlAsset::Animations(asset)) => asset,
            Some(RwrXmlAsset::Model(_)) => {
                return Err("RWR soldier_animations.xml contains a model root".into());
            }
            None => return Err("RWR soldier animation asset failed to load".into()),
        };
        let count = compatibility::frame_size(&asset)?;
        Ok((asset, count))
    }

    /// Consume a completed request, retaining only a compatible typed model.
    pub fn take_model(
        &mut self,
        handle: Handle<RwrXmlAsset>,
        particle_count: usize,
    ) -> Result<Handle<VoxelModelAsset>, ModelError> {
        match self.xml.remove(handle.id()) {
            Some(RwrXmlAsset::Model(model)) => {
                compatibility::validate_model(&model, particle_count)?;
                Ok(self.models.add(model))
            }
            Some(RwrXmlAsset::Animations(_)) => Err(ModelError::WrongType),
            None => Err(ModelError::LoadFailed),
        }
    }
}

/// Strong XML handles retained until the selected files have loaded.
#[derive(Resource, Clone)]
pub struct PendingSelection {
    pub model: Option<Handle<RwrXmlAsset>>,
    pub animations: Handle<RwrXmlAsset>,
    pub clip: String,
}

impl CatalogAssets<'_> {
    /// Resolve the stem before queuing XML. Pass `None` to load only animations.
    pub fn request(
        &self,
        files: &DiscoveredRwrFiles,
        model: Option<&str>,
        clip: &str,
    ) -> Result<PendingSelection, String> {
        let path = model.map(|name| files.model_path(name)).transpose()?;
        if files.models.is_empty() {
            return Err("No RWR model candidates were discovered".into());
        }
        let animations = files
            .animations
            .as_deref()
            .ok_or("Missing soldier_animations.xml")?;
        Ok(PendingSelection {
            model: path.map(|path| self.request_model(path)),
            animations: self.request_library(animations),
            clip: clip.to_owned(),
        })
    }

    /// Check both requests for failure even while another file is still loading.
    pub fn selection_ready(&self, pending: &PendingSelection) -> Result<bool, String> {
        let mut ready = true;
        for handle in pending.model.iter().chain([&pending.animations]) {
            if let Some(LoadState::Failed(error)) = self.server.get_load_state(handle.id()) {
                return Err(error.to_string());
            }
            ready &= self.ready(handle);
        }
        Ok(ready)
    }
}

/// Counts of rejected candidates after all model requests have settled.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rejections {
    pub incompatible: usize,
    pub failed: usize,
    pub wrong_type: usize,
}

/// Outstanding requests for a complete catalogue.
#[derive(Resource, Default)]
pub struct CatalogLoading {
    pub pending_models: Vec<(String, Handle<RwrXmlAsset>)>,
    pub pending_animations: Option<Handle<RwrXmlAsset>>,
    pub finished: bool,
    pub rejected: Rejections,
}

/// Typed handles retained in discovery order.
#[derive(Resource, Default)]
pub struct LoadedCatalog {
    pub models: Vec<(String, Handle<VoxelModelAsset>)>,
    pub animations: Option<Handle<VoxelAnimationAsset>>,
}

/// Queue every candidate and the shared animations.
pub fn load_external_catalog(
    files: Res<DiscoveredRwrFiles>,
    assets: CatalogAssets,
    mut loading: ResMut<CatalogLoading>,
) {
    *loading = CatalogLoading::default();
    for path in &files.models {
        debug!("Requesting external RWR model XML: {}", path.display());
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        loading
            .pending_models
            .push((name, assets.request_model(path)));
    }
    loading.pending_animations = files.animations.as_ref().map(|path| {
        info!("Requesting external RWR animation XML: {}", path.display());
        assets.request_library(path)
    });
    info!(
        "Queued {} external model XML files",
        loading.pending_models.len()
    );
}

impl CatalogLoading {
    /// Publish compatible models together, once all requests have settled.
    /// Returns None while waiting or after the result has been taken.
    pub fn poll(&mut self, assets: &mut CatalogAssets) -> Result<Option<LoadedCatalog>, String> {
        if self.finished {
            return Ok(None);
        }
        // Publish the catalogue atomically in discovery order. Keep the handles
        // alive while the asset server finishes the remaining requests.
        if self
            .pending_animations
            .as_ref()
            .is_some_and(|handle| !assets.ready(handle))
            || self
                .pending_models
                .iter()
                .any(|(_, handle)| !assets.ready(handle))
        {
            return Ok(None);
        }
        self.finished = true;
        let pending = std::mem::take(&mut self.pending_models);
        let handle = self
            .pending_animations
            .take()
            .ok_or("No RWR soldier animation file found")?;
        let (animation_data, particle_count) = assets.take_animations(handle)?;
        let mut catalog = LoadedCatalog::default();
        let frame_count: usize = animation_data.clips.iter().map(|c| c.keyframes.len()).sum();
        info!(
            "Parsed external soldier animations ({} clips, {frame_count} frames, {particle_count} particles per frame)",
            animation_data.clips.len()
        );

        let Rejections {
            incompatible,
            failed,
            wrong_type,
        } = &mut self.rejected;
        for (name, handle) in pending {
            match assets.take_model(handle, particle_count) {
                Ok(model) => catalog.models.push((name, model)),
                Err(ModelError::Incompatible { actual }) => {
                    *incompatible += 1;
                    warn!(
                        "Skipping {name}: model has {actual} particles, soldier animations require {particle_count}"
                    );
                }
                Err(ModelError::WrongType) => *wrong_type += 1,
                Err(ModelError::NoPoints) => {
                    *failed += 1;
                    warn!("Skipping {name}: no renderable voxels");
                }
                Err(ModelError::LoadFailed) => *failed += 1,
            }
        }
        info!(
            "RWR asset summary: {} models loaded, {incompatible} incompatible, {failed} failed to parse/load, {wrong_type} contained non-model XML",
            catalog.models.len()
        );

        if catalog.models.is_empty() {
            return Err("No RWR models are compatible with soldier_animations.xml".into());
        }
        catalog.animations = Some(assets.animations.add(animation_data));
        Ok(Some(catalog))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_override_and_failed_scan_are_distinct() {
        let mut app = App::new();
        let project = Path::new(env!("CARGO_MANIFEST_DIR"));
        let file = project.join("Cargo.toml");
        let invalid = try_configure_rwr_source(&mut app, Some(&file)).unwrap_err();
        assert!(invalid.contains("--rwr-dir") && invalid.contains("Cargo.toml"));

        let incomplete = project.join("src");
        let scan = try_configure_rwr_source(&mut app, Some(&incomplete)).unwrap_err();
        assert!(scan.contains("Could not scan RWR models"));
        assert!(!app.world().contains_resource::<DiscoveredRwrFiles>());

        configure_rwr_source(&mut app, Some(&incomplete));
        let files = app.world().resource::<DiscoveredRwrFiles>();
        assert!(files.models.is_empty() && files.animations.is_none());
    }
}
