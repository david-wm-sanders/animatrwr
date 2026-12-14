//! RWR discovery and XML asset handling shared by the viewer and Photographrwr.
use crate::assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use crate::discovery::{
    discover_vanilla_models, find_rwr_install_path, find_soldier_animations,
    try_find_soldier_animations,
};
use bevy::asset::io::{AssetSourceBuilder, file::FileAssetReader};
use bevy::prelude::*;
use std::path::{Path, PathBuf};

/// Paths relative to the registered `rwr` asset source.
#[derive(Resource, Default)]
pub struct DiscoveredRwrFiles {
    /// Candidate model XML paths.
    pub models: Vec<PathBuf>,
    /// Shared animation XML, when discovered.
    pub animations: Option<PathBuf>,
}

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
    register_source(app, root, models, animations);
}

/// Discover vanilla files and register the `rwr` source before `DefaultPlugins`.
///
/// Returns an error for an unresolved installation, failed directory scan or
/// missing shared animation file. Only registers the source on success.
pub fn try_configure_rwr_source(app: &mut App, override_path: Option<&Path>) -> Result<(), String> {
    let root = find_rwr_install_path(override_path).ok_or_else(|| match override_path {
        Some(path) => format!(
            "Invalid --rwr-dir '{}': expected an installation directory",
            path.display()
        ),
        None => "RWR installation not found. Pass --rwr-dir <path> to set it manually".to_owned(),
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
    register_source(app, root, models, Some(animations));
    Ok(())
}

fn register_source(
    app: &mut App,
    root: PathBuf,
    models: Vec<PathBuf>,
    animations: Option<PathBuf>,
) {
    let relative = |file: PathBuf| file.strip_prefix(&root).ok().map(PathBuf::from);
    let files = DiscoveredRwrFiles {
        models: models.into_iter().filter_map(relative).collect(),
        animations: animations.and_then(relative),
    };
    info!(
        "RWR discovery produced {} model candidates; soldier animations: {}",
        files.models.len(),
        files
            .animations
            .as_ref()
            .map_or("not found".to_owned(), |p| p.display().to_string())
    );
    app.register_asset_source(
        "rwr",
        AssetSourceBuilder::new(move || Box::new(FileAssetReader::new(root.clone()))),
    );
    app.insert_resource(files);
}

pub(crate) fn request_xml(server: &AssetServer, path: &Path) -> Handle<RwrXmlAsset> {
    server.load(bevy::asset::AssetPath::from_path_buf(path.to_owned()).with_source("rwr"))
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CatalogAssets<'w> {
    pub(crate) server: Res<'w, AssetServer>,
    xml: ResMut<'w, Assets<RwrXmlAsset>>,
    pub(crate) models: ResMut<'w, Assets<VoxelModelAsset>>,
    pub(crate) animations: ResMut<'w, Assets<VoxelAnimationAsset>>,
}

pub(crate) enum ModelError {
    LoadFailed,
    WrongType,
    Incompatible { actual: usize },
}

impl CatalogAssets<'_> {
    pub(crate) fn ready(&self, handle: &Handle<RwrXmlAsset>) -> bool {
        self.xml.contains(handle.id())
            || matches!(
                self.server.get_load_state(handle.id()),
                Some(bevy::asset::LoadState::Failed(_))
            )
    }

    pub(crate) fn take_animations(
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
        let count = required_particles(&asset)
            .map_err(|reason| format!("Invalid soldier_animations.xml: {reason}"))?;
        Ok((asset, count))
    }

    pub(crate) fn take_model(
        &mut self,
        handle: Handle<RwrXmlAsset>,
        particle_count: usize,
    ) -> Result<Handle<VoxelModelAsset>, ModelError> {
        match self.xml.remove(handle.id()) {
            Some(RwrXmlAsset::Model(model)) if model.particle_count == particle_count => {
                Ok(self.models.add(model))
            }
            Some(RwrXmlAsset::Model(model)) => Err(ModelError::Incompatible {
                actual: model.particle_count,
            }),
            Some(RwrXmlAsset::Animations(_)) => Err(ModelError::WrongType),
            None => Err(ModelError::LoadFailed),
        }
    }
}

/// A single shared animation asset must be playable on every catalogue model.
fn required_particles(animation: &VoxelAnimationAsset) -> Result<usize, String> {
    let mut expected = None;
    for (clip_index, clip) in animation.clips.iter().enumerate() {
        if clip.keyframes.is_empty() {
            return Err(format!("clip {clip_index} has no keyframes"));
        }
        for (frame_index, frame) in clip.keyframes.iter().enumerate() {
            let count = frame.positions.len();
            if count == 0 {
                return Err(format!(
                    "clip {clip_index}, frame {frame_index} has no particles"
                ));
            }
            let required = *expected.get_or_insert(count);
            if count != required {
                return Err(format!(
                    "clip {clip_index}, frame {frame_index} has {count} particles, expected {required}"
                ));
            }
        }
    }
    expected.ok_or_else(|| "no clips".to_owned())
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
