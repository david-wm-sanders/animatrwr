//! Synchronous catalogue checks using the same typed parsers as the asset server.
use super::ModelError;
use crate::{AssetLocation, DiscoveredPackage};
use bevy_rwr_assets::{
    VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use std::path::PathBuf;

pub(super) fn frame_size(asset: &VoxelAnimationAsset) -> Result<usize, String> {
    rwr_data::required_particles(
        asset
            .clips
            .iter()
            .map(|clip| clip.keyframes.iter().map(|frame| frame.positions.len())),
    )
    .map_err(|reason| format!("Invalid soldier_animations.xml: {reason}"))
}

pub(super) fn validate_model(model: &VoxelModelAsset, required: usize) -> Result<(), ModelError> {
    if model.particle_count != required {
        return Err(ModelError::Incompatible {
            actual: model.particle_count,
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
    pub clips: usize,
    pub particles: usize,
    pub candidates: usize,
    pub rejected: Vec<(PathBuf, String)>,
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
) -> Result<PackageCheck, String> {
    let (catalog, counts) = package.scan_models()?;
    if counts.unreadable > 0 {
        return Err(format!(
            "{} unreadable XML files in models directory",
            counts.unreadable
        ));
    }
    if catalog.models().is_empty() {
        return Ok(PackageCheck::NoCharacters);
    }
    let library = override_library.unwrap_or(package);
    let Some(location) = library.local_animations()? else {
        if override_library.is_some() {
            return Err(format!(
                "Package '{}' has no local soldier_animations.xml",
                library.key
            ));
        }
        return Ok(PackageCheck::LibraryRequired);
    };
    let xml = location
        .read()
        .map_err(|e| format!("Cannot read {}: {e}", location.relative().display()))?;
    let animations = parse_animation_asset(&xml)
        .map_err(|e| format!("Invalid soldier_animations.xml in '{}': {e}", library.key))?;
    let particles = frame_size(&animations)?;
    let mut report = CompatibilityReport {
        clips: animations.clips.len(),
        particles,
        candidates: catalog.models().len(),
        rejected: Vec::new(),
    };
    let dir = &package.directory;
    let folder = dir.path.join("models");
    for path in catalog.models() {
        let result = AssetLocation::new(dir, &folder.join(path))
            .and_then(|location| check_model(&location, particles));
        if let Err(error) = result {
            report.rejected.push((path.clone(), error));
        }
    }
    Ok(PackageCheck::Checked(report))
}

fn check_model(location: &AssetLocation, required: usize) -> Result<(), String> {
    let xml = location.read().map_err(|e| e.to_string())?;
    let model = parse_voxel_model(&xml).map_err(|e| e.to_string())?;
    validate_model(&model, required).map_err(|e| match e {
        ModelError::Incompatible { actual } => {
            format!("{actual} particles, animations require {required}")
        }
        ModelError::NoPoints => "no renderable voxels".to_owned(),
        ModelError::LoadFailed | ModelError::WrongType => "expected model XML".to_owned(),
    })
}
