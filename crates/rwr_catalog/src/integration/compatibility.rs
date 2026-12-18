//! Synchronous catalogue checks using the same typed parsers as the asset server.
use super::ModelError;
use crate::{AssetLocation, CompatibilityError, DiscoveredPackage, PackageKey, SelectionError};
use bevy_rwr_assets::{
    VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use std::path::PathBuf;

pub(super) fn frame_size(asset: &VoxelAnimationAsset) -> Result<usize, rwr_data::Error> {
    rwr_data::required_particles(
        asset
            .clips
            .iter()
            .map(|clip| clip.keyframes.iter().map(|frame| frame.positions.len())),
    )
}

pub(super) fn validate_model(model: &VoxelModelAsset, required: usize) -> Result<(), ModelError> {
    if model.particle_count != required {
        return Err(ModelError::Incompatible {
            actual: model.particle_count,
            required,
        });
    }
    if model.points.is_empty() {
        return Err(ModelError::NoPoints);
    }
    Ok(())
}

/// Only counts and diagnostics survive a check, never voxel buffers or clips.
#[derive(Debug)]
pub struct CompatibilityReport {
    pub package: PackageKey,
    pub clips: usize,
    pub particles: usize,
    pub candidates: usize,
    /// Paths relative to this package's models directory, in discovery order.
    pub rejected: Vec<(PathBuf, ModelError)>,
}

#[derive(Debug)]
pub enum PackageCheck {
    NoCharacters,
    LibraryRequired,
    Checked(CompatibilityReport),
}

/// Check one package without creating an App. An explicit override must supply its own library.
pub fn check_package(
    package: &DiscoveredPackage,
    override_library: Option<&DiscoveredPackage>,
) -> Result<PackageCheck, CompatibilityError> {
    let (catalog, counts) = package.scan_models()?;
    if counts.unreadable > 0 {
        return Err(CompatibilityError::UnreadableModels {
            package: package.key.clone(),
            count: counts.unreadable,
        });
    }
    if catalog.models().is_empty() {
        return Ok(PackageCheck::NoCharacters);
    }
    let library = override_library.unwrap_or(package);
    let Some(location) = library.local_animations()? else {
        if override_library.is_some() {
            return Err(SelectionError::MissingLibrary(library.key.clone()).into());
        }
        return Ok(PackageCheck::LibraryRequired);
    };
    let xml = location.read_for(&library.key)?;
    let invalid = |source| location.animation_error(&library.key, source);
    let animations = parse_animation_asset(&xml).map_err(invalid)?;
    let particles = frame_size(&animations).map_err(invalid)?;
    let mut report = CompatibilityReport {
        package: package.key.clone(),
        clips: animations.clips.len(),
        particles,
        candidates: catalog.models().len(),
        rejected: Vec::new(),
    };
    let dir = &package.directory;
    let folder = dir.path.join("models");
    for path in catalog.models() {
        let result = AssetLocation::new(dir, &folder.join(path))
            .map_err(ModelError::from)
            .and_then(|location| check_model(&location, particles));
        if let Err(error) = result {
            report.rejected.push((path.clone(), error));
        }
    }
    Ok(PackageCheck::Checked(report))
}

fn check_model(location: &AssetLocation, required: usize) -> Result<(), ModelError> {
    let xml = location.read()?;
    let model = parse_voxel_model(&xml)?;
    validate_model(&model, required)
}
