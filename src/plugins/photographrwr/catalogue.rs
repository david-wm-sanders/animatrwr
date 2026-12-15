use super::{
    CapturedPhoto, PhotoRequest, PreparedPhoto, Selection, SelectionLoader, Subject,
    capture::{CaptureStage, PhotoDraws},
    runtime::{CaptureCompletion, PreparingCharacter, prepare_subject, save_capture},
    sampling::Frames,
    shutdown::Preparation,
};
use bevy::{asset::LoadState, prelude::*};
use bevy_rwr_assets::RwrXmlAsset;
use bevy_voxel_anim::VoxelGeometryCache;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

fn destinations(
    paths: &[PathBuf],
    directory: &Path,
    overwrite: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut seen = HashMap::new();
    paths
        .iter()
        .map(|source| {
            let stem = source
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| format!("Invalid model filename '{}'", source.display()))?;
            let path = directory.join(format!("{stem}.png"));
            if let Some(other) = seen.insert(stem.to_lowercase(), source) {
                return Err(format!(
                    "Models '{}' and '{}' share output '{}'",
                    other.display(),
                    source.display(),
                    path.display()
                ));
            }
            if path
                .try_exists()
                .map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?
            {
                if !path.is_file() {
                    return Err(format!("Expected a file at '{}'", path.display()));
                }
                if !overwrite {
                    return Err(format!(
                        "'{}' already exists. Choose another directory or use --overwrite",
                        path.display()
                    ));
                }
            }
            Ok(path)
        })
        .collect()
}

#[derive(Resource)]
pub(super) struct Catalogue {
    outputs: Vec<PathBuf>,
    particles: usize,
    index: usize,
    pending: Option<Handle<RwrXmlAsset>>,
    failures: Vec<String>,
    peak_geometry: usize,
}

impl Catalogue {
    pub fn new(
        paths: &[PathBuf],
        request: &PhotoRequest,
        particles: usize,
    ) -> Result<Self, String> {
        if !matches!(request.sampling, super::Sampling::Pose(_)) {
            return Err("Catalogue export requires a single pose".into());
        }
        Ok(Self {
            outputs: destinations(paths, &request.output, request.overwrite)?,
            particles,
            index: 0,
            pending: None,
            failures: Vec::new(),
            peak_geometry: 0,
        })
    }
}

#[expect(
    clippy::print_stdout,
    reason = "The CLI reports catalogue progress and output paths"
)]
pub(super) fn load_next(
    mut batch: ResMut<Catalogue>,
    selection: Res<Selection>,
    frames: Res<Frames>,
    mut loader: SelectionLoader,
    mut commands: Commands,
    mut preparation: ResMut<Preparation>,
) {
    if preparation.stopped() {
        return;
    }
    let Subject::Catalogue(paths) = &selection.subject else {
        unreachable!()
    };
    let index = batch.index;
    let handle = batch.pending.take().unwrap_or_else(|| {
        preparation.renew("loading the next catalogue model");
        println!(
            "Model {}/{}: {}",
            index + 1,
            paths.len(),
            paths[index].display()
        );
        loader.assets.request_model(&paths[index])
    });
    if !loader.assets.ready(&handle) {
        batch.pending = Some(handle);
        return;
    }
    if let Some(LoadState::Failed(error)) = loader.assets.server.get_load_state(handle.id()) {
        return preparation.fail(error.to_string());
    }
    match loader.load_model(handle, batch.particles) {
        Ok(model) => {
            preparation.advance("preparing catalogue character");
            let current = Selection {
                subject: Subject::Model(model),
                animations: selection.animations.clone(),
                clip: selection.clip.clone(),
            };
            prepare_subject(&mut commands, &current, frames.times[0]);
        }
        Err(error) => preparation.fail(error),
    }
}

#[expect(
    clippy::print_stdout,
    reason = "The CLI reports catalogue progress and output paths"
)]
pub(super) fn finish_model(
    mut batch: ResMut<Catalogue>,
    cache: Res<VoxelGeometryCache>,
    preparing: Option<Res<PreparingCharacter>>,
    completion: CaptureCompletion,
) {
    let CaptureCompletion {
        package,
        mut preparation,
        mut commands,
        request,
        prepared,
        captured,
        mut exit,
    } = completion;
    batch.peak_geometry = batch.peak_geometry.max(cache.len());
    if !preparation.stopped() && captured.is_none() {
        return;
    }
    let path = &batch.outputs[batch.index];
    let result = if let Some(error) = preparation.take_failure() {
        Err(error)
    } else if preparation.stopped() {
        // A deadline failure is terminal. Do not reuse a pending readback.
        preparation.finish()
    } else {
        save_capture(&request, path, captured)
    };
    if let Err(error) = result {
        let message = match package.as_deref() {
            Some(package) => format!("{package} {}: {error}", path.display()),
            None => format!("{}: {error}", path.display()),
        };
        eprintln!("Failed {message}");
        batch.failures.push(message);
    } else {
        println!("Saved {}", path.display());
    }
    // Drop the character and its children, releasing the last source handle.
    // The animation plugin evicts derived geometry on the unused asset event.
    if let Some(PreparedPhoto::Character(entity)) = prepared.as_deref() {
        commands.entity(*entity).despawn();
    } else if let Some(active) = preparing {
        commands.entity(active.0).try_despawn();
    }
    commands.remove_resource::<PreparingCharacter>();
    commands.remove_resource::<PreparedPhoto>();
    commands.remove_resource::<CapturedPhoto>();
    commands.remove_resource::<PhotoDraws>();
    commands.remove_resource::<super::sticks::SkeletonDraw>();
    commands.remove_resource::<CaptureStage>();
    batch.index += 1;
    if batch.index < batch.outputs.len() && !preparation.stopped() {
        return;
    }

    commands.remove_resource::<Preparation>();
    println!(
        "Catalogue: {} saved, {} failed, {} unprocessed. Peak cached geometries: {}",
        batch.index - batch.failures.len(),
        batch.failures.len(),
        batch.outputs.len() - batch.index,
        batch.peak_geometry
    );
    for message in &batch.failures {
        eprintln!("  {message}");
    }
    exit.write(
        if batch.failures.is_empty() && preparation.finish().is_ok() {
            AppExit::Success
        } else {
            AppExit::error()
        },
    );
}

#[test]
fn preflight_preserves_order_and_checks_all_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let paths = ["a/z.one.xml".into(), "b/agent.xml".into()];
    let outputs = destinations(&paths, root, false).unwrap();
    assert_eq!(outputs, [root.join("z.one.png"), root.join("agent.png")]);
    assert!(destinations(&["a/Agent.xml".into(), paths[1].clone()], root, true).is_err());
    std::fs::write(&outputs[1], b"old").unwrap();
    assert!(destinations(&paths, root, false).is_err());
    assert!(!outputs[0].exists());
    assert!(destinations(&paths, root, true).is_ok());
    std::fs::create_dir(&outputs[0]).unwrap();
    assert!(destinations(&paths, root, true).is_err());
}
