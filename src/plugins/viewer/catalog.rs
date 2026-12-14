//! External XML requests resolve asynchronously while the embedded demo is visible.
//! Replace the demo only after the entire catalog has been checked for compatibility.
use super::{ViewerHollowing, stress_test::StressTestCharacter};
use crate::assets::{RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use crate::catalog::{CatalogAssets, DiscoveredRwrFiles, ModelError, request_xml};
use crate::components::PendingVoxelCharacter;
use crate::plugins::voxel_anim::{
    CharacterHollowing, VoxelAnimSet, spawn_voxel_character, switch_geometry,
};
use bevy::prelude::*;

/// Marks the embedded character that is replaced when external assets are ready.
#[derive(Component)]
pub struct DemoCharacter;

#[derive(Resource, Default)]
pub(super) struct CatalogLoading {
    pending_models: Vec<(String, Handle<RwrXmlAsset>)>,
    pending_animations: Option<Handle<RwrXmlAsset>>,
    pub(super) finished: bool,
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

pub(super) fn register(app: &mut App) {
    crate::register_viewer_assets(app);
    app.init_resource::<CatalogLoading>()
        .init_resource::<ModelCatalog>()
        .init_resource::<ViewerSelection>()
        .init_resource::<DiscoveredRwrFiles>()
        .add_systems(Startup, (load_external_catalog, setup_demo_character))
        .add_systems(
            Update,
            (finish_external_catalog, apply_hollowing)
                .chain()
                .in_set(VoxelAnimSet::Spawn)
                .before(switch_geometry),
        );
}

fn apply_hollowing(
    mut commands: Commands,
    filters: Res<ViewerHollowing>,
    selection: Res<ViewerSelection>,
    pending: Query<
        (Entity, Has<DemoCharacter>, Has<StressTestCharacter>),
        Added<PendingVoxelCharacter>,
    >,
    mut characters: Query<&mut CharacterHollowing>,
) {
    if filters.is_changed() {
        for mut filter in &mut characters {
            filter.set_if_neq(CharacterHollowing(filters.active));
        }
    }
    for (entity, demo, grid) in &pending {
        if demo || grid || selection.character == Some(entity) {
            commands
                .entity(entity)
                .insert(CharacterHollowing(filters.active));
        }
    }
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
    for path in &files.models {
        debug!("Requesting external RWR model XML: {}", path.display());
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        loading
            .pending_models
            .push((name, request_xml(&asset_server, path)));
    }
    loading.pending_animations = files.animations.as_ref().map(|path| {
        info!("Requesting external RWR animation XML: {}", path.display());
        request_xml(&asset_server, path)
    });
    info!(
        "Queued {} external model XML files",
        loading.pending_models.len()
    );
}

fn finish_external_catalog(
    mut commands: Commands,
    mut catalog: ResMut<ModelCatalog>,
    mut loading: ResMut<CatalogLoading>,
    mut selection: ResMut<ViewerSelection>,
    mut assets: CatalogAssets,
    fallback: Query<Entity, With<DemoCharacter>>,
) {
    if loading.finished {
        return;
    }
    // Publish the catalogue atomically in discovery order. Keep the handles
    // alive while the asset server finishes the remaining requests.
    if loading
        .pending_animations
        .as_ref()
        .is_some_and(|handle| !assets.ready(handle))
        || loading
            .pending_models
            .iter()
            .any(|(_, handle)| !assets.ready(handle))
    {
        return;
    }
    loading.finished = true;
    let pending = std::mem::take(&mut loading.pending_models);
    let Some(handle) = loading.pending_animations.take() else {
        warn!("No RWR soldier animation file found; using embedded fallback");
        return;
    };
    let (animation_data, particle_count) = match assets.take_animations(handle) {
        Ok(validated) => validated,
        Err(reason) => {
            warn!("{reason}; keeping embedded fallback");
            return;
        }
    };
    let frame_count: usize = animation_data.clips.iter().map(|c| c.keyframes.len()).sum();
    info!(
        "Parsed external soldier animations ({} clips, {frame_count} frames, {particle_count} particles per frame)",
        animation_data.clips.len()
    );

    let (mut incompatible, mut failed, mut wrong_type) = (0, 0, 0);
    for (name, handle) in pending {
        match assets.take_model(handle, particle_count) {
            Ok(model) => catalog.models.push((name, model)),
            Err(ModelError::Incompatible { actual }) => {
                incompatible += 1;
                warn!(
                    "Skipping {name}: model has {actual} particles, soldier animations require {particle_count}"
                );
            }
            Err(ModelError::WrongType) => wrong_type += 1,
            Err(ModelError::LoadFailed) => failed += 1,
        }
    }
    info!(
        "RWR asset summary: {} models loaded, {incompatible} incompatible, {failed} failed to parse/load, {wrong_type} contained non-model XML",
        catalog.models.len()
    );
    let active_model = preferred_model(&catalog.models);
    let Some((_, model)) = catalog.models.get(active_model) else {
        warn!("No RWR models are compatible with soldier_animations.xml; using embedded fallback");
        return;
    };
    let model = model.clone();
    let clip = preferred_clip(&animation_data);
    let animation = assets.animations.add(animation_data);
    catalog.animations = Some(animation.clone());
    for entity in &fallback {
        commands.entity(entity).despawn();
    }
    let entity = spawn_voxel_character(&mut commands, model, animation, clip, Transform::IDENTITY);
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

    fn animations() -> VoxelAnimationAsset {
        crate::parsing::parse_animation_asset(include_str!("../../assets/soldier.animations"))
            .unwrap()
    }

    fn load_in_order(animation: VoxelAnimationAsset, order: [usize; 3]) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<RwrXmlAsset>()
            .init_asset::<VoxelModelAsset>()
            .init_asset::<VoxelAnimationAsset>()
            .init_resource::<ModelCatalog>()
            .init_resource::<ViewerSelection>()
            .add_systems(Update, finish_external_catalog);
        let mut xml = app.world_mut().resource_mut::<Assets<RwrXmlAsset>>();
        let handles = ["zebra", "soldier_agent_female", "alpha"]
            .map(|name| (name.to_owned(), xml.reserve_handle()));
        let animations = xml.add(RwrXmlAsset::Animations(animation));
        app.insert_resource(CatalogLoading {
            pending_models: handles.to_vec(),
            pending_animations: Some(animations),
            ..default()
        });
        app.world_mut().spawn(DemoCharacter);
        let model = crate::parsing::parse_voxel_model(include_str!(
            "../../assets/soldier_agent_female_xmas.model"
        ))
        .unwrap();
        for index in order {
            assert!(app.world().resource::<ModelCatalog>().models.is_empty());
            app.world_mut()
                .resource_mut::<Assets<RwrXmlAsset>>()
                .insert(handles[index].1.id(), RwrXmlAsset::Model(model.clone()))
                .unwrap();
            app.update();
        }
        app
    }

    #[test]
    fn discovery_order_survives_out_of_order_loads() {
        for order in [[0, 1, 2], [2, 0, 1]] {
            let app = load_in_order(animations(), order);
            let catalog = app.world().resource::<ModelCatalog>();
            let names: Vec<_> = catalog.models.iter().map(|m| m.0.as_str()).collect();
            assert_eq!(names, ["zebra", "soldier_agent_female", "alpha"]);
            assert_eq!(app.world().resource::<ViewerSelection>().active, 1);
        }
    }

    #[test]
    fn incompatible_animations_leave_the_demo_and_no_partial_catalog() {
        let mut mixed = animations();
        let mut bad_clip = mixed.clips[0].clone();
        bad_clip.keyframes.last_mut().unwrap().positions.pop();
        mixed.clips.push(bad_clip);
        let mut empty = animations();
        empty.clips.clear();
        let mut no_frames = animations();
        no_frames.clips[0].keyframes.clear();
        let mut wrong_size = animations();
        for frame in &mut wrong_size.clips[0].keyframes {
            frame.positions.pop();
        }
        for asset in [mixed, empty, no_frames, wrong_size] {
            let mut app = load_in_order(asset, [0, 2, 1]);
            let world = app.world_mut();
            let catalog = world.resource::<ModelCatalog>();
            assert!(catalog.models.is_empty() && catalog.animations.is_none());
            assert!(
                world
                    .query_filtered::<Entity, With<DemoCharacter>>()
                    .single(world)
                    .is_ok()
            );
        }
    }

    #[test]
    fn selects_agent_when_available_and_otherwise_the_first_model() {
        let mut models = vec![("first".into(), Handle::default())];
        assert_eq!(preferred_model(&models), 0);
        models.push(("SOLDIER_AGENT_FEMALE".into(), Handle::default()));
        assert_eq!(preferred_model(&models), 1);
    }
}
