//! Optional Bevy asset source and typed catalogue loading.
mod compatibility;
mod error;
mod sources;
pub use crate::Catalog as DiscoveredRwrFiles;
use crate::DiscoveryError;
use crate::discovery::{discover_vanilla_models, find_rwr_install_path, find_soldier_animations};
use bevy::asset::{
    AssetLoadError, AssetPath, LoadState,
    io::{AssetSourceBuilder, file::FileAssetReader},
};
use bevy::prelude::*;
use bevy_rwr_assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
pub use compatibility::{CompatibilityReport, PackageCheck, check_package};
pub use error::{CatalogLoadError, ModelError};
pub use sources::{ActivePackage, PackageRequest, RegisteredRoots};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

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
pub fn try_configure_rwr_source(
    app: &mut App,
    override_path: Option<&Path>,
) -> Result<(), DiscoveryError> {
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
            .map_or_else(|| "not found".to_owned(), |p| p.display().to_string())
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

impl CatalogAssets<'_> {
    fn failure(&self, handle: &Handle<RwrXmlAsset>) -> Option<Arc<AssetLoadError>> {
        match self.server.get_load_state(handle.id()) {
            Some(LoadState::Failed(error)) => Some(error),
            _ => None,
        }
    }

    /// Look up the source-qualified key used by `CatalogLoading::model_paths`
    /// without requesting the XML again.
    pub fn model_path(&self, path: &Path) -> AssetPath<'static> {
        match self.package.as_deref() {
            Some(package) => package.model_path(path),
            None => AssetPath::from_path_buf(path.to_owned()).with_source("rwr"),
        }
    }

    /// Queue a model from the active catalogue, including deferred catalogue exports.
    pub fn request_model(&self, path: &Path) -> Handle<RwrXmlAsset> {
        self.server.load(self.model_path(path))
    }

    fn request_library(&self, path: &Path) -> Handle<RwrXmlAsset> {
        match self.package.as_deref() {
            Some(package) => self.server.load(package.library_path(path)),
            None => request_xml(&self.server, path),
        }
    }

    /// True when a request has either loaded or failed.
    pub fn ready(&self, handle: &Handle<RwrXmlAsset>) -> bool {
        self.xml.contains(handle.id()) || self.failure(handle).is_some()
    }

    /// Consume a completed request and check the shared frame size.
    pub fn take_animations(
        &mut self,
        handle: Handle<RwrXmlAsset>,
    ) -> Result<(VoxelAnimationAsset, usize), CatalogLoadError> {
        let asset = match self.xml.remove(handle.id()) {
            Some(RwrXmlAsset::Animations(asset)) => asset,
            Some(RwrXmlAsset::Model(_)) => {
                return Err(CatalogLoadError::WrongAnimationType);
            }
            None => {
                return Err(self.failure(&handle).map_or(
                    CatalogLoadError::AnimationsUnavailable,
                    CatalogLoadError::LoadFailed,
                ));
            }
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
            None => Err(self
                .failure(&handle)
                .map_or(ModelError::Unavailable, ModelError::LoadFailed)),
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
    ) -> Result<PendingSelection, CatalogLoadError> {
        let path = model.map(|name| files.model_path(name)).transpose()?;
        if files.models.is_empty() {
            return Err(CatalogLoadError::NoCandidates);
        }
        let animations = files
            .animations
            .as_deref()
            .ok_or(CatalogLoadError::MissingAnimations)?;
        Ok(PendingSelection {
            model: path.map(|path| self.request_model(path)),
            animations: self.request_library(animations),
            clip: clip.to_owned(),
        })
    }

    /// Check both requests for failure even while another file is still loading.
    pub fn selection_ready(&self, pending: &PendingSelection) -> Result<bool, CatalogLoadError> {
        let mut ready = true;
        for handle in pending.model.iter().chain([&pending.animations]) {
            if let Some(error) = self.failure(handle) {
                return Err(error.into());
            }
            ready &= self.xml.contains(handle.id());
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

impl Rejections {
    pub fn total(&self) -> usize {
        self.incompatible + self.failed + self.wrong_type
    }
}

impl std::fmt::Display for Rejections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Skipped {} model{} ({} incompatible, {} invalid or empty, {} wrong type)",
            self.total(),
            if self.total() == 1 { "" } else { "s" },
            self.incompatible,
            self.failed,
            self.wrong_type
        )
    }
}

/// Reuse a typed asset only for the same registered source and relative path.
pub enum CatalogInput<T: Asset> {
    Xml(Handle<RwrXmlAsset>),
    Shared(AssetPath<'static>, Handle<T>),
}

impl<T: Asset> CatalogInput<T> {
    fn ready(&self, assets: &CatalogAssets) -> bool {
        match self {
            Self::Xml(handle) => assets.ready(handle),
            Self::Shared(..) => true,
        }
    }

    fn path(&self) -> Option<AssetPath<'static>> {
        match self {
            Self::Xml(handle) => handle.path().cloned(),
            Self::Shared(path, _) => Some(path.clone()),
        }
    }
}

/// A rejected candidate, including its source when the handle has a path.
#[derive(Debug)]
pub struct RejectedModel {
    pub name: String,
    pub path: Option<AssetPath<'static>>,
    pub error: ModelError,
}

/// Outstanding requests for a complete catalogue.
#[derive(Resource, Default)]
pub struct CatalogLoading {
    pub pending_models: Vec<(String, CatalogInput<VoxelModelAsset>)>,
    pub pending_animations: Option<CatalogInput<VoxelAnimationAsset>>,
    /// Only accepted paths are indexed. Indices refer to the published catalogue.
    pub model_paths: std::collections::HashMap<AssetPath<'static>, usize>,
    pub library_path: Option<AssetPath<'static>>,
    pub finished: bool,
    pub rejected: Rejections,
    /// One entry per rejected model in discovery order, including partial success.
    pub rejection_details: Vec<RejectedModel>,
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
            .push((name, CatalogInput::Xml(assets.request_model(path))));
    }
    loading.pending_animations = files.animations.as_ref().map(|path| {
        info!("Requesting external RWR animation XML: {}", path.display());
        CatalogInput::Xml(assets.request_library(path))
    });
    info!(
        "Queued {} external model XML files",
        loading.pending_models.len()
    );
}

impl CatalogLoading {
    /// Queue a separate candidate without touching the active catalogue or its handles.
    #[must_use]
    pub fn replacement(
        &self,
        current: &LoadedCatalog,
        package: &ActivePackage,
        files: &DiscoveredRwrFiles,
        server: &AssetServer,
    ) -> Self {
        let pending_models = files
            .models()
            .iter()
            .map(|file| {
                let path = package.model_path(file);
                let input = match self
                    .model_paths
                    .get(&path)
                    .and_then(|&i| current.models.get(i))
                {
                    Some((_, model)) => CatalogInput::Shared(path, model.clone()),
                    None => CatalogInput::Xml(server.load(path)),
                };
                (
                    file.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    input,
                )
            })
            .collect();
        let pending_animations = files.animations().map(|file| {
            let path = package.library_path(file);
            match &current.animations {
                Some(handle) if self.library_path.as_ref() == Some(&path) => {
                    CatalogInput::Shared(path, handle.clone())
                }
                _ => CatalogInput::Xml(server.load(path)),
            }
        });
        Self {
            pending_models,
            pending_animations,
            ..default()
        }
    }

    /// Completed inputs (including reused or failed files) and total inputs.
    pub fn progress(&self, assets: &CatalogAssets) -> (usize, usize) {
        let ready = self
            .pending_models
            .iter()
            .filter(|(_, input)| input.ready(assets))
            .count()
            + usize::from(
                self.pending_animations
                    .as_ref()
                    .is_some_and(|input| input.ready(assets)),
            );
        (
            ready,
            self.pending_models.len() + usize::from(self.pending_animations.is_some()),
        )
    }

    /// Publish compatible models together, once all requests have settled.
    /// Returns None while waiting or after the result has been taken.
    pub fn poll(
        &mut self,
        assets: &mut CatalogAssets,
    ) -> Result<Option<LoadedCatalog>, CatalogLoadError> {
        if self.finished {
            return Ok(None);
        }
        // Publish the catalogue atomically in discovery order. Keep the handles
        // alive while the asset server finishes the remaining requests.
        if self
            .pending_animations
            .as_ref()
            .is_some_and(|handle| !handle.ready(assets))
            || self
                .pending_models
                .iter()
                .any(|(_, handle)| !handle.ready(assets))
        {
            return Ok(None);
        }
        self.finished = true;
        let pending = std::mem::take(&mut self.pending_models);
        let handle = self
            .pending_animations
            .take()
            .ok_or(CatalogLoadError::MissingAnimations)?;
        self.library_path = handle.path();
        let (animations, particle_count) = match handle {
            CatalogInput::Xml(xml) => {
                let (data, count) = assets.take_animations(xml)?;
                let frames: usize = data.clips.iter().map(|clip| clip.keyframes.len()).sum();
                info!(
                    "Parsed external soldier animations ({} clips, {frames} frames, {count} particles per frame)",
                    data.clips.len()
                );
                (assets.animations.add(data), count)
            }
            CatalogInput::Shared(_, handle) => {
                let animation = assets
                    .animations
                    .get(&handle)
                    .ok_or(CatalogLoadError::SharedAnimationsUnavailable)?;
                (handle, compatibility::frame_size(animation)?)
            }
        };
        let mut catalog = LoadedCatalog::default();
        let Rejections {
            incompatible,
            failed,
            wrong_type,
        } = &mut self.rejected;
        for (name, handle) in pending {
            let path = handle.path();
            let result = match handle {
                CatalogInput::Xml(xml) => assets.take_model(xml, particle_count),
                CatalogInput::Shared(_, model) => assets
                    .models
                    .get(&model)
                    .ok_or(ModelError::Unavailable)
                    .and_then(|asset| compatibility::validate_model(asset, particle_count))
                    .map(|()| model),
            };
            match result {
                Ok(model) => {
                    if let Some(path) = path {
                        self.model_paths.insert(path, catalog.models.len());
                    }
                    catalog.models.push((name, model));
                }
                Err(error) => {
                    match &error {
                        ModelError::Incompatible { .. } => {
                            *incompatible += 1;
                            warn!("Skipping {name}: model has {error}");
                        }
                        ModelError::WrongType => *wrong_type += 1,
                        ModelError::NoPoints => {
                            *failed += 1;
                            warn!("Skipping {name}: {error}");
                        }
                        _ => *failed += 1,
                    }
                    self.rejection_details
                        .push(RejectedModel { name, path, error });
                }
            }
        }
        info!(
            "RWR asset summary: {} models loaded, {incompatible} incompatible, {failed} failed to parse/load, {wrong_type} contained non-model XML",
            catalog.models.len()
        );

        if catalog.models.is_empty() {
            return Err(CatalogLoadError::NoCompatibleModels);
        }
        catalog.animations = Some(animations);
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
        assert!(
            matches!(invalid, DiscoveryError::InvalidRoot { option: "--rwr-dir", path, .. } if path == file)
        );

        let incomplete = project.join("src");
        let scan = try_configure_rwr_source(&mut app, Some(&incomplete)).unwrap_err();
        assert!(matches!(scan, DiscoveryError::ScanModels { .. }));
        assert!(!app.world().contains_resource::<DiscoveredRwrFiles>());

        configure_rwr_source(&mut app, Some(&incomplete));
        let files = app.world().resource::<DiscoveredRwrFiles>();
        assert!(files.models.is_empty() && files.animations.is_none());
    }
}
