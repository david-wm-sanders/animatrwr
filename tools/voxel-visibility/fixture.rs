//! Loaded assets in catalogue order. Only compare fingerprints from the same build.
use bevy::prelude::Assets;
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};
use rwr_catalog::integration::LoadedCatalog;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::Path,
};

pub fn record(
    path: &Path,
    catalog: &LoadedCatalog,
    models: &Assets<VoxelModelAsset>,
    clips: &Assets<VoxelAnimationAsset>,
) -> std::io::Result<usize> {
    let clip = catalog
        .animations
        .as_ref()
        .and_then(|handle| clips.get(handle))
        .and_then(|set| set.name_to_index.get("running").map(|&i| &set.clips[i]))
        .ok_or_else(|| std::io::Error::other("missing running clip"))?;
    let mut hash = DefaultHasher::new();
    clip.looped.hash(&mut hash);
    clip.end_time.to_bits().hash(&mut hash);
    clip.speed.to_bits().hash(&mut hash);
    for key in &clip.keyframes {
        key.time.to_bits().hash(&mut hash);
        for p in &key.positions {
            p.to_array().map(f32::to_bits).hash(&mut hash);
        }
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create_new(path)?);
    writeln!(
        out,
        "running\t{}\t{:016x}",
        clip.keyframes.len(),
        hash.finish()
    )?;
    let mut total = 0;
    for (name, handle) in &catalog.models {
        let model = models
            .get(handle)
            .ok_or_else(|| std::io::Error::other(format!("missing model {name}")))?;
        let mut hash = DefaultHasher::new();
        for p in &model.points {
            p.position.as_ivec3().to_array().hash(&mut hash);
            [p.color.red, p.color.green, p.color.blue, p.color.alpha]
                .map(f32::to_bits)
                .hash(&mut hash);
            p.bone_index.hash(&mut hash);
        }
        total += model.point_count;
        writeln!(out, "{name}\t{}\t{:016x}", model.point_count, hash.finish())?;
    }
    out.flush()?;
    Ok(total)
}
