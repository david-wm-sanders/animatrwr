//! External XML requests resolve asynchronously while the embedded demo is visible.
//! Replace the demo only after the entire catalog has been checked for compatibility.
mod startup;
use bevy::prelude::*;
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};
use bevy_voxel_anim::{VoxelSpawnSet, spawn_voxel_character, spawn_voxel_character_with_playback};
use rwr_catalog::integration::{CatalogAssets, DiscoveredRwrFiles, load_external_catalog};
use rwr_catalog::integration::{CatalogLoading, LoadedCatalog};
pub use startup::ViewerStartup;

/// Marks the embedded character that is replaced when external assets are ready.
#[derive(Component)]
pub struct DemoCharacter;

#[derive(Resource, Default)]
pub(super) struct ViewerSelection {
    pub active: usize,
    pub character: Option<Entity>,
}

/// Shared system parameters for actions that change the selected character.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct CatalogSelection<'w> {
    pub catalog: Res<'w, LoadedCatalog>,
    pub selection: ResMut<'w, ViewerSelection>,
    pub animations: Res<'w, Assets<VoxelAnimationAsset>>,
}

pub(super) fn register(app: &mut App) {
    crate::register_viewer_assets(app);
    startup::register(app);
    #[cfg(feature = "ultra-fade-trace-cpu")]
    app.init_resource::<bevy_voxel_anim::diagnostics::UltraFadeTraceLabels>()
        .add_systems(PostUpdate, trace_model_labels);
    app.init_resource::<CatalogLoading>()
        .init_resource::<LoadedCatalog>()
        .init_resource::<ViewerSelection>()
        .init_resource::<DiscoveredRwrFiles>()
        .add_systems(Startup, super::switch::setup)
        .add_systems(Startup, (load_external_catalog, setup_demo_character))
        .add_systems(
            Update,
            (finish_external_catalog, super::switch::poll)
                .chain()
                .in_set(VoxelSpawnSet::Configure),
        );
}

#[cfg(feature = "ultra-fade-trace-cpu")]
fn trace_model_labels(
    catalog: Res<LoadedCatalog>,
    grid: Res<super::stress_test::StressTestState>,
    selection: Res<ViewerSelection>,
    mut labels: ResMut<bevy_voxel_anim::diagnostics::UltraFadeTraceLabels>,
) {
    if !(catalog.is_changed() || grid.is_changed() || selection.is_changed()) {
        return;
    }
    labels.0.clear();
    if let Some(root) = selection.character {
        if let Some((name, _)) = catalog.models.get(selection.active) {
            labels.0.insert(root, name.clone());
        }
    } else {
        for (index, (name, _)) in catalog.models.iter().enumerate() {
            if let Some(root) = grid.character(index) {
                labels.0.insert(root, name.clone());
            }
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

#[expect(
    clippy::expect_used,
    reason = "CatalogLoading::poll publishes only after inserting or validating the animation handle in these assets"
)]
fn finish_external_catalog(
    mut commands: Commands,
    mut catalog: ResMut<LoadedCatalog>,
    mut loading: ResMut<CatalogLoading>,
    mut selection: ResMut<ViewerSelection>,
    mut assets: CatalogAssets,
    fallback: Query<Entity, With<DemoCharacter>>,
    (files, startup, benchmark): (
        Res<DiscoveredRwrFiles>,
        Option<Res<ViewerStartup>>,
        Option<Res<super::benchmark::BenchmarkProgress>>,
    ),
) {
    if loading.finished {
        return;
    }
    let Some(result) = loading.poll(&mut assets).transpose() else {
        return;
    };
    // Resolve against all candidates, including rejected siblings with the
    // same stem. The accepted roster alone cannot disambiguate a path.
    let requested_index = if let Some(name) = startup.as_ref().and_then(|s| s.model.as_deref())
        && (result.is_ok() || !loading.rejection_details.is_empty())
    {
        match startup::model_index(name, &files, &assets, &loading) {
            Ok(index) => Some(index),
            Err(error) => return startup::fail(&mut commands, error),
        }
    } else {
        None
    };
    let loaded = match result {
        Ok(loaded) => loaded,
        Err(reason) => {
            if let Some(package) = assets
                .package
                .as_deref()
                .filter(|p| p.explicit || benchmark.is_some())
            {
                error!(
                    "Cannot load package '{}' with animations '{}': {reason}",
                    package.package, package.library
                );
                commands.remove_resource::<ViewerStartup>();
                commands.write_message(AppExit::error());
                return;
            }
            if !files.models().is_empty()
                && startup
                    .as_ref()
                    .is_some_and(|s| s.model.is_some() || s.animation.is_some())
            {
                return startup::fail(&mut commands, reason);
            }
            warn!("{reason}; keeping embedded fallback");
            return;
        }
    };
    let active_model = requested_index.unwrap_or_else(|| preferred_model(&loaded.models));
    let model = loaded.models[active_model].1.clone();
    let animation = loaded
        .animations
        .clone()
        .expect("a published catalogue has animations");
    let library = assets
        .animations
        .get(&animation)
        .expect("animations were just inserted");
    let entity = if let Some(startup) = startup {
        let playback = match startup.playback(library, || preferred_clip(library)) {
            Ok(player) => player,
            Err(error) => return startup::fail(&mut commands, error),
        };
        let entity = spawn_voxel_character_with_playback(
            &mut commands,
            model,
            animation,
            Transform::IDENTITY,
            playback,
        );
        startup.finish(&mut commands, entity);
        entity
    } else {
        spawn_voxel_character(
            &mut commands,
            model,
            animation,
            preferred_clip(library),
            Transform::IDENTITY,
        )
    };
    *catalog = loaded;
    for entity in &fallback {
        commands.entity(entity).despawn();
    }
    selection.character = Some(entity);
    selection.active = active_model;
    info!(
        "Loaded {} usable RWR character models; selected {}",
        catalog.models.len(),
        catalog.models[active_model].0,
    );
}

pub(super) fn preferred_model(models: &[(String, Handle<VoxelModelAsset>)]) -> usize {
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
        .filter(|(name, index)| !name.is_empty() && **index < animation.clips.len())
        .min_by_key(|(name, index)| (*index, name.parse::<usize>().is_ok(), *name))
        .map_or_else(|| "0".to_owned(), |(name, _)| name.clone())
}

pub(super) fn activate_external_model(
    commands: &mut Commands,
    catalog: &LoadedCatalog,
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
        .map_or_else(|| preferred_clip(animation), str::to_owned);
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
    use bevy_rwr_assets::RwrXmlAsset;
    use rwr_catalog::integration::CatalogInput;

    fn animations() -> VoxelAnimationAsset {
        bevy_rwr_assets::parse_animation_asset(include_str!("../../assets/soldier.animations"))
            .unwrap()
    }

    fn load_in_order(animation: VoxelAnimationAsset, order: [usize; 3]) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<RwrXmlAsset>()
            .init_asset::<VoxelModelAsset>()
            .init_asset::<VoxelAnimationAsset>()
            .init_resource::<DiscoveredRwrFiles>()
            .init_resource::<LoadedCatalog>()
            .init_resource::<ViewerSelection>()
            .add_systems(Update, finish_external_catalog);
        let mut xml = app.world_mut().resource_mut::<Assets<RwrXmlAsset>>();
        let handles = ["zebra", "soldier_agent_female", "alpha"]
            .map(|name| (name.to_owned(), xml.reserve_handle()));
        let animations = xml.add(RwrXmlAsset::Animations(animation));
        app.insert_resource(CatalogLoading {
            pending_models: handles
                .iter()
                .map(|(name, xml): &(String, _)| (name.clone(), CatalogInput::Xml(xml.clone())))
                .collect(),
            pending_animations: Some(CatalogInput::Xml(animations)),
            ..default()
        });
        app.world_mut().spawn(DemoCharacter);
        let model = bevy_rwr_assets::parse_voxel_model(include_str!(
            "../../assets/soldier_agent_female_xmas.model"
        ))
        .unwrap();
        for index in order {
            assert!(app.world().resource::<LoadedCatalog>().models.is_empty());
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
            let catalog = app.world().resource::<LoadedCatalog>();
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
            let catalog = world.resource::<LoadedCatalog>();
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
    fn only_implicit_interactive_selection_can_keep_the_demo_on_failure() {
        use bevy_rwr_assets::RwrAssetPlugin;
        use rwr_catalog::discovery::DiscoveryOptions;
        use rwr_catalog::integration::PackageRequest;
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("media/packages/vanilla/models");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("candidate.xml"), "<model><skeleton><stick>").unwrap();
        std::fs::write(folder.join("soldier_animations.xml"), "<broken/>").unwrap();
        for (explicit, timed) in [(false, false), (true, false), (false, true)] {
            let mut app = App::new();
            if timed {
                app.init_resource::<super::super::benchmark::BenchmarkProgress>();
            }
            PackageRequest {
                discovery: DiscoveryOptions {
                    rwr_dir: Some(temp.path().into()),
                    ..default()
                },
                package: explicit.then(|| "game/vanilla".to_owned()),
                ..default()
            }
            .configure(&mut app)
            .unwrap();
            app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin))
                .init_resource::<LoadedCatalog>()
                .init_resource::<CatalogLoading>()
                .init_resource::<ViewerSelection>()
                .add_systems(Startup, load_external_catalog)
                .add_systems(Update, finish_external_catalog);
            let demo = app.world_mut().spawn(DemoCharacter).id();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !app.world().resource::<CatalogLoading>().finished {
                app.update();
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert_eq!(app.should_exit(), (explicit || timed).then(AppExit::error));
            assert!(app.world().get::<DemoCharacter>(demo).is_some());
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
