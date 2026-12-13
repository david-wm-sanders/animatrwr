//! External XML requests resolve asynchronously while the embedded demo is visible.
//! Replace the demo only after the entire catalog has been checked for compatibility.
use crate::assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use crate::discovery::{discover_vanilla_models, find_rwr_install_path, find_soldier_animations};
use crate::plugins::voxel_anim::{VoxelAnimSet, prepare_pending_characters, spawn_voxel_character};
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

/// Marks the embedded character that is replaced when external assets are ready.
#[derive(Component)]
pub struct DemoCharacter;

#[derive(Resource, Default)]
struct CatalogLoading {
    pending_models: Vec<(String, Handle<RwrXmlAsset>)>,
    pending_animations: Option<Handle<RwrXmlAsset>>,
    started: bool,
    candidate_count: usize,
    failed_model_count: usize,
    wrong_type_model_count: usize,
}

/// Typed handles retained for the lifetime of the viewer.
#[derive(Resource, Default)]
pub(super) struct ModelCatalog {
    pub models: Vec<(String, Handle<VoxelModelAsset>)>,
    pub animations: Option<Handle<VoxelAnimationAsset>>,
}

#[derive(Resource, Default)]
pub(super) struct ViewerSelection {
    pub active: usize,
    pub character: Option<Entity>,
}

/// Shared system parameters for actions that change the selected character.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct CatalogSelection<'w> {
    pub catalog: Res<'w, ModelCatalog>,
    pub selection: ResMut<'w, ViewerSelection>,
    pub animations: Res<'w, Assets<VoxelAnimationAsset>>,
}

/// Discovers vanilla data and registers its asset source before `DefaultPlugins`.
///
/// An explicit installation directory takes precedence over Steam discovery.
/// If discovery fails the viewer uses its embedded demo.
pub fn configure_rwr_source(app: &mut App, override_path: Option<&Path>) {
    let rwr_path = find_rwr_install_path(override_path);
    if let Some(path) = &rwr_path {
        info!(
            "Configuring external RWR asset source rooted at {}",
            path.display()
        );
        let root = path.clone();
        app.register_asset_source(
            "rwr",
            AssetSourceBuilder::new(move || Box::new(FileAssetReader::new(root.clone()))),
        );
        let models = discover_vanilla_models(path).unwrap_or_else(|error| {
            warn!("Could not scan RWR models: {error}");
            Vec::new()
        });
        let animations = find_soldier_animations(path);
        let relative_models: Vec<PathBuf> = models
            .into_iter()
            .filter_map(|file| file.strip_prefix(path).ok().map(PathBuf::from))
            .collect();
        let relative_animations =
            animations.and_then(|file| file.strip_prefix(path).ok().map(PathBuf::from));
        info!(
            "RWR discovery produced {} model candidates; soldier animations: {}",
            relative_models.len(),
            relative_animations
                .as_ref()
                .map_or("not found".to_owned(), |p| p.display().to_string())
        );
        app.insert_resource(DiscoveredRwrFiles {
            models: relative_models,
            animations: relative_animations,
        });
    } else {
        warn!(
            "RWR installation path could not be resolved; using bundled fallback assets (pass --rwr-dir <path> to set it manually)"
        );
    }
}

pub(super) fn register(app: &mut App) {
    crate::register_viewer_assets(app);
    app.init_resource::<CatalogLoading>()
        .init_resource::<ModelCatalog>()
        .init_resource::<ViewerSelection>()
        .init_resource::<DiscoveredRwrFiles>()
        .add_systems(Startup, (load_external_catalog, setup_demo_character))
        .add_systems(
            Update,
            finish_external_catalog
                .in_set(VoxelAnimSet::Spawn)
                .before(prepare_pending_characters),
        );
}

fn setup_demo_character(mut commands: Commands, asset_server: Res<AssetServer>) {
    let model: Handle<VoxelModelAsset> =
        asset_server.load("embedded://animatrwr/assets/soldier_agent_female_xmas.model");
    let animations: Handle<VoxelAnimationAsset> =
        asset_server.load("embedded://animatrwr/assets/soldier.animations");
    let entity = spawn_voxel_character(
        &mut commands,
        model,
        animations,
        "dancing, flossing",
        Transform::IDENTITY,
    );
    commands.entity(entity).insert(DemoCharacter);
}

fn load_external_catalog(
    files: Res<DiscoveredRwrFiles>,
    asset_server: Res<AssetServer>,
    mut loading: ResMut<CatalogLoading>,
) {
    loading.candidate_count = files.models.len();
    for path in &files.models {
        if let Some(path) = path.to_str() {
            debug!("Requesting external RWR model XML: {path}");
            loading.pending_models.push((
                PathBuf::from(path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                asset_server.load(format!("rwr://{path}")),
            ));
        }
    }
    loading.pending_animations = files.animations.as_ref().and_then(|path| {
        path.to_str().map(|path| {
            info!("Requesting external RWR animation XML: {path}");
            asset_server.load(format!("rwr://{path}"))
        })
    });
    info!(
        "Queued {} external model XML files",
        loading.pending_models.len()
    );
}

#[derive(bevy::ecs::system::SystemParam)]
struct CatalogAssets<'w> {
    external_assets: ResMut<'w, Assets<RwrXmlAsset>>,
    models: ResMut<'w, Assets<VoxelModelAsset>>,
    animations: ResMut<'w, Assets<VoxelAnimationAsset>>,
}

fn finish_external_catalog(
    mut commands: Commands,
    mut catalog: ResMut<ModelCatalog>,
    mut loading: ResMut<CatalogLoading>,
    mut selection: ResMut<ViewerSelection>,
    assets: CatalogAssets,
    fallback: Query<Entity, With<DemoCharacter>>,
    asset_server: Res<AssetServer>,
) {
    let CatalogAssets {
        mut external_assets,
        mut models,
        mut animations,
    } = assets;
    if loading.started {
        return;
    }
    let mut waiting = false;
    let mut remaining_models = Vec::new();
    let pending_models = std::mem::take(&mut loading.pending_models);
    for (name, handle) in pending_models {
        match external_assets.remove(handle.id()) {
            Some(RwrXmlAsset::Model(model)) => catalog.models.push((name, models.add(model))),
            Some(RwrXmlAsset::Animations(_)) => loading.wrong_type_model_count += 1,
            None => {
                if matches!(
                    asset_server.get_load_state(handle.id()),
                    Some(bevy::asset::LoadState::Failed(_))
                ) {
                    loading.failed_model_count += 1;
                } else {
                    waiting = true;
                    remaining_models.push((name, handle));
                }
            }
        }
    }
    loading.pending_models = remaining_models;
    if let Some(handle) = loading.pending_animations.take() {
        match external_assets.remove(handle.id()) {
            Some(RwrXmlAsset::Animations(animation)) => {
                let clip_count = animation.clips.len();
                let frame_count = animation
                    .clips
                    .iter()
                    .map(|clip| clip.keyframes.len())
                    .sum::<usize>();
                let particle_counts = animation
                    .clips
                    .iter()
                    .flat_map(|clip| clip.keyframes.iter().map(|frame| frame.positions.len()))
                    .collect::<std::collections::BTreeSet<_>>();
                info!(
                    "Parsed external soldier animations ({clip_count} clips, {frame_count} frames, per-frame particle counts {particle_counts:?})"
                );
                catalog.animations = Some(animations.add(animation))
            }
            Some(RwrXmlAsset::Model(_)) => {
                warn!("RWR soldier_animations.xml contains a model root")
            }
            None => {
                if matches!(
                    asset_server.get_load_state(handle.id()),
                    Some(bevy::asset::LoadState::Failed(_))
                ) {
                    warn!("RWR soldier animation asset failed to load; keeping embedded fallback");
                    loading.pending_animations = None;
                    loading.started = true;
                    return;
                }
                waiting = true;
                loading.pending_animations = Some(handle);
            }
        }
    } else if catalog.animations.is_none() {
        if loading.pending_models.is_empty() {
            loading.started = true;
            warn!("No RWR soldier animation file found; using embedded fallback");
            return;
        }
        waiting = true;
    }
    if waiting {
        return;
    }
    loading.started = true;
    let Some(animation) = catalog.animations.clone() else {
        warn!("No usable RWR character model and animation pair found; keeping embedded fallback");
        return;
    };
    if catalog.models.is_empty() {
        info!(
            "RWR asset load summary: 0 models loaded, {} failed to parse/load, {} contained non-model XML",
            loading.failed_model_count, loading.wrong_type_model_count
        );
        if loading.candidate_count == 0 {
            warn!(
                "RWR model scan returned no XML character models; see [discovery] scan output for paths and skip reasons"
            );
        } else {
            warn!(
                "All {} discovered RWR model candidates failed to load or parse; see preceding asset errors",
                loading.candidate_count
            );
        }
        return;
    }
    let Some(animation_data) = animations.get(&animation) else {
        return;
    };
    let animation_particle_counts = animation_data
        .clips
        .iter()
        .flat_map(|clip| clip.keyframes.iter().map(|frame| frame.positions.len()))
        .collect::<std::collections::BTreeSet<_>>();
    let loaded_model_count = catalog.models.len();
    catalog.models.retain(|(_, handle)| {
        let model_particle_count = models.get(handle).map(|model| model.particle_count);
        model_particle_count.is_some_and(|count| animation_particle_counts.contains(&count))
    });
    info!(
        "RWR asset summary: {} models loaded, {} incompatible with animation particle counts {animation_particle_counts:?}, {} failed to parse/load, {} contained non-model XML",
        catalog.models.len(),
        loaded_model_count - catalog.models.len(),
        loading.failed_model_count,
        loading.wrong_type_model_count
    );
    let active_model = preferred_model(&catalog.models);
    let Some((_, model)) = catalog.models.get(active_model) else {
        warn!("No RWR models are compatible with soldier_animations.xml; using embedded fallback");
        return;
    };
    for entity in &fallback {
        commands.entity(entity).despawn();
    }
    let entity = spawn_voxel_character(
        &mut commands,
        model.clone(),
        animation,
        preferred_clip(animation_data),
        Transform::IDENTITY,
    );
    selection.character = Some(entity);
    selection.active = active_model;
    info!(
        "Loaded {} usable RWR character models; selected {}",
        catalog.models.len(),
        catalog.models[active_model].0,
    );
}

fn preferred_model(models: &[(String, Handle<VoxelModelAsset>)]) -> usize {
    models
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case("soldier_agent_female"))
        .unwrap_or(0)
}

pub(super) fn preferred_clip(animation: &VoxelAnimationAsset) -> String {
    if animation.name_to_index.contains_key("still") {
        return "still".to_owned();
    }
    animation
        .name_to_index
        .iter()
        .find_map(|(name, index)| {
            (name.parse::<usize>().is_err() && *index < animation.clips.len()).then(|| name.clone())
        })
        .unwrap_or_else(|| "0".to_owned())
}

pub(super) fn activate_external_model(
    commands: &mut Commands,
    catalog: &ModelCatalog,
    selection: &mut ViewerSelection,
    animations: &Assets<VoxelAnimationAsset>,
    index: usize,
    selected_clip: Option<&str>,
) {
    if let Some(entity) = selection.character.take() {
        commands.entity(entity).despawn();
    }
    selection.active = index;
    let Some((_, model_handle)) = catalog.models.get(index) else {
        return;
    };
    let Some(animation_handle) = catalog.animations.clone() else {
        return;
    };
    let Some(animation) = animations.get(&animation_handle) else {
        return;
    };
    let clip_name = selected_clip
        .filter(|name| animation.name_to_index.contains_key(*name))
        .map(str::to_owned)
        .unwrap_or_else(|| preferred_clip(animation));
    selection.character = Some(spawn_voxel_character(
        commands,
        model_handle.clone(),
        animation_handle,
        clip_name,
        Transform::IDENTITY,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_agent_when_available_and_otherwise_the_first_model() {
        let mut models = vec![("first".into(), Handle::default())];
        assert_eq!(preferred_model(&models), 0);
        models.push(("SOLDIER_AGENT_FEMALE".into(), Handle::default()));
        assert_eq!(preferred_model(&models), 1);
    }
}
