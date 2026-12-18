//! Register physical roots once, then route a resolved model roster and library independently.
use super::{AssetSourceBuilder, FileAssetReader};
use crate::{
    AnimationOrigin, Catalog, DiscoveryError, PackageIndex, PackageKey, ResolvedPackage,
    SelectionError,
    discovery::{DiscoveredRoots, DiscoveryOptions},
};
use bevy::{asset::AssetPath, prelude::*};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Default, Debug)]
pub struct PackageRequest {
    pub discovery: DiscoveryOptions,
    pub package: Option<String>,
    pub animations_from: Option<String>,
}

/// All permitted sources, including those not used by the initial selection.
#[derive(Resource, Clone)]
pub struct RegisteredRoots {
    pub roots: DiscoveredRoots,
    sources: HashMap<PathBuf, String>,
}

/// The pairing behind the current catalogue. Model paths are relative to its models folder.
#[derive(Resource, Debug)]
pub struct ActivePackage {
    pub package: PackageKey,
    pub library: PackageKey,
    pub origin: AnimationOrigin,
    pub explicit: bool,
    model_source: String,
    models_dir: PathBuf,
    animation_source: String,
}

impl std::fmt::Display for ActivePackage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "package={} animations={} origin={:?}",
            self.package, self.library, self.origin
        )
    }
}

pub(super) fn register(app: &mut App, name: String, root: PathBuf) {
    app.register_asset_source(
        name,
        AssetSourceBuilder::new(move || Box::new(FileAssetReader::new(root.clone()))),
    );
}

impl RegisteredRoots {
    /// Resolve a viewer selection against already registered sources. This scans
    /// the selected package and can run on a worker without changing the live app.
    pub fn resolve(
        &self,
        package: &PackageKey,
        library: Option<&PackageKey>,
    ) -> Result<(ActivePackage, Catalog), SelectionError> {
        let index = PackageIndex::new(&self.roots)?;
        self.bind(
            index.resolve(package.as_str(), library.map(PackageKey::as_str))?,
            true,
        )
    }

    /// Call before installing `AssetPlugin`. Keep the historical `rwr://` source for the game.
    pub fn register(app: &mut App, roots: DiscoveredRoots) -> Self {
        let mut sources = HashMap::new();
        for root in roots
            .install
            .iter()
            .chain(&roots.workshop_dirs)
            .chain(roots.asset_roots.iter().map(|(_, path)| path))
        {
            if sources.contains_key(root) {
                continue;
            }
            let name = if roots.install.as_ref() == Some(root) {
                "rwr".to_owned()
            } else {
                format!("rwr-{}", sources.len())
            };
            register(app, name.clone(), root.clone());
            sources.insert(root.clone(), name);
        }
        Self { roots, sources }
    }

    fn source(&self, path: &Path) -> Result<String, SelectionError> {
        self.sources
            .get(path)
            .cloned()
            .ok_or_else(|| SelectionError::UnregisteredRoot(path.to_owned()))
    }

    fn bind(
        &self,
        resolved: ResolvedPackage<'_>,
        explicit: bool,
    ) -> Result<(ActivePackage, Catalog), SelectionError> {
        let dir = &resolved.package.directory;
        let package = ActivePackage {
            package: resolved.package.key.clone(),
            library: resolved.library.key.clone(),
            origin: resolved.origin,
            explicit,
            model_source: self.source(&dir.source_root)?,
            models_dir: dir
                .path
                .strip_prefix(&dir.source_root)
                .map_err(|source| DiscoveryError::OutsideRoot {
                    path: dir.path.clone(),
                    root: dir.source_root.clone(),
                    source,
                })?
                .join("models"),
            animation_source: self.source(resolved.animations.root())?,
        };
        let mut files = resolved.models;
        files.animations = Some(resolved.animations.relative().to_owned());
        Ok((package, files))
    }
}

impl PackageRequest {
    /// Resolve the initial selection before Bevy creates its asset server.
    /// Registered roots remain available if the default viewer needs the embedded demo.
    pub fn configure(&self, app: &mut App) -> Result<(), SelectionError> {
        self.configure_with_roots(app, self.discovery.discover()?)
    }

    /// Use previously discovered directories, including standalone roots without Steam.
    pub fn configure_with_roots(
        &self,
        app: &mut App,
        directories: DiscoveredRoots,
    ) -> Result<(), SelectionError> {
        let roots = RegisteredRoots::register(app, directories);
        app.insert_resource(roots);
        let registered = app.world().resource::<RegisteredRoots>();
        let explicit = self.package.is_some();
        let index = if explicit {
            PackageIndex::new(&registered.roots)
        } else {
            if self.animations_from.is_some() {
                return Err(SelectionError::PackageRequired);
            }
            let game = registered
                .roots
                .install
                .clone()
                .ok_or(DiscoveryError::InstallationNotFound)?;
            // Default startup must never enumerate Workshop items or named packages.
            PackageIndex::new(&DiscoveredRoots {
                install: Some(game),
                ..default()
            })
        }?;
        let key = self.package.as_deref().unwrap_or("game/vanilla");
        let resolved = index.resolve(key, self.animations_from.as_deref())?;
        let (package, files) = registered.bind(resolved, explicit)?;
        eprintln!(
            "[discovery] Package {} ({} candidates), animations {} ({:?})",
            package.package,
            files.models().len(),
            package.library,
            package.origin
        );
        app.insert_resource(package).insert_resource(files);
        Ok(())
    }
}

impl ActivePackage {
    pub(super) fn model_path(&self, path: &Path) -> AssetPath<'static> {
        AssetPath::from_path_buf(self.models_dir.join(path)).with_source(self.model_source.clone())
    }

    pub(super) fn library_path(&self, path: &Path) -> AssetPath<'static> {
        AssetPath::from_path_buf(path.to_owned()).with_source(self.animation_source.clone())
    }
}
