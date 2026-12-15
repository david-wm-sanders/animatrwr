//! Run with `cargo run -p rwr_data --example inspect -- <model> <animations>`
use rwr_data::xml::{AnimationsXml, ModelXml};
use std::{env, fs, path::PathBuf, process::ExitCode};

#[expect(
    clippy::print_stdout,
    reason = "The inspection report is the example's output"
)]
fn inspect() -> Result<(), String> {
    let paths: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [model_path, animation_path] = paths.as_slice() else {
        return Err("Usage: inspect <model> <animations>".into());
    };

    let model =
        fs::read_to_string(model_path).map_err(|e| format!("{}: {e}", model_path.display()))?;
    let raw = ModelXml::from_xml(&model).map_err(|e| format!("{}: {e}", model_path.display()))?;
    println!(
        "Model source: {} voxels, {} binding groups, {} particles, {} sticks",
        raw.voxels.voxels.len(),
        raw.bindings.groups.len(),
        raw.skeleton.particles.len(),
        raw.skeleton.sticks.len()
    );
    let model = raw
        .validate()
        .map_err(|e| format!("{}: {e}", model_path.display()))?;
    println!(
        "Bindings: {} bound voxels, {} unbound, duplicate assignments: {}",
        model.voxels.len() - model.diagnostics.unbound_voxels,
        model.diagnostics.unbound_voxels,
        model.diagnostics.duplicate_bindings
    );
    if let Some(&(a, b)) = model.sticks.first() {
        println!(
            "Stick 0: particle IDs {} and {} resolve to frame indices {a} and {b}",
            model.particles[a].id, model.particles[b].id
        );
    }

    let animations = fs::read_to_string(animation_path)
        .map_err(|e| format!("{}: {e}", animation_path.display()))?;
    let raw = AnimationsXml::from_xml(&animations)
        .map_err(|e| format!("{}: {e}", animation_path.display()))?;
    let frames: usize = raw.animations.iter().map(|a| a.frames.len()).sum();
    println!(
        "Animation source: clips: {}, frames: {frames}",
        raw.animations.len()
    );
    let set = raw
        .validate()
        .map_err(|e| format!("{}: {e}", animation_path.display()))?;
    let count = model.particles.len();
    if !set.compatible_with(&model).map_err(|e| e.to_string())? {
        return Err(format!(
            "Incompatible files: model has {count} particles, animations require {}",
            set.required_particles().map_err(|e| e.to_string())?
        ));
    }
    println!(
        "Compatible: {count} particles per frame, {} clip aliases",
        set.name_to_index.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    match inspect() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
