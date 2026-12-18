use super::{
    CLIPS,
    fixtures::{MODEL, PackageTree},
};
use bevy::prelude::*;
use bevy_rwr_assets::{RwrAssetPlugin, RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use rwr_catalog::{AnimationOrigin, discovery::DiscoveryOptions, integration::*};
use std::{
    fs,
    time::{Duration, Instant},
};

fn options(tree: &PackageTree) -> DiscoveryOptions {
    DiscoveryOptions {
        rwr_dir: Some(tree.install.clone()),
        workshop_dirs: vec![tree.workshop.clone()],
        asset_roots: vec![("lab".into(), tree.manual.clone())],
    }
}

#[test]
fn default_is_always_game_vanilla_even_after_explicit_selection() {
    let tree = PackageTree::new();
    // A malformed package and a second vanilla must not interfere with either selection.
    let duplicate = tree.manual.join("vanilla/models");
    fs::create_dir_all(&duplicate).unwrap();
    fs::write(duplicate.join("soldier_animations.xml"), "<broken>").unwrap();
    for (key, expected, count) in [
        (Some("expedition"), "workshop/101/expedition", 1),
        (None, "game/vanilla", 2),
    ] {
        let mut app = App::new();
        let request = PackageRequest {
            discovery: options(&tree),
            package: key.map(String::from),
            ..default()
        };
        request.configure(&mut app).unwrap();
        let active = app.world().resource::<ActivePackage>();
        assert_eq!(active.package.as_str(), expected);
        assert_eq!(active.package, active.library);
        assert_eq!(active.origin, AnimationOrigin::Local);
        assert_eq!(
            app.world().resource::<DiscoveredRwrFiles>().models().len(),
            count
        );
    }
}

#[test]
fn explicit_cross_root_library_loads_once_for_the_whole_roster() {
    let tree = PackageTree::new();
    let mut app = App::new();
    PackageRequest {
        discovery: options(&tree),
        package: Some("game/vanilla".into()),
        animations_from: Some("expedition".into()),
    }
    .configure(&mut app)
    .unwrap();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin))
        .init_resource::<CatalogLoading>()
        .add_systems(Startup, load_external_catalog)
        .add_systems(
            Update,
            |mut commands: Commands,
             mut loading: ResMut<CatalogLoading>,
             mut assets: CatalogAssets| {
                if let Some(catalog) = loading.poll(&mut assets).unwrap() {
                    commands.insert_resource(catalog);
                }
            },
        );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !app.world().contains_resource::<LoadedCatalog>() {
        app.update();
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    app.update();
    let world = app.world();
    let selection = world.resource::<ActivePackage>();
    assert_eq!(selection.origin, AnimationOrigin::Explicit);
    assert_eq!(selection.library.as_str(), "workshop/101/expedition");
    let assets = world.resource::<Assets<VoxelAnimationAsset>>();
    let loaded = world.resource::<LoadedCatalog>();
    assert_eq!(assets.len(), 1);
    assert!(
        assets
            .get(loaded.animations.as_ref().unwrap())
            .unwrap()
            .name_to_index
            .contains_key("march")
    );
    assert_eq!(loaded.models.len(), 2);
    assert_eq!(world.resource::<Assets<VoxelModelAsset>>().len(), 2);
    assert!(world.resource::<Assets<RwrXmlAsset>>().is_empty());
}

#[test]
fn pending_selection_and_consumption_share_the_original_library_failure() {
    use bevy::{asset::AssetLoadError, ecs::system::SystemState};
    use bevy_rwr_assets::RwrAssetError;
    use std::sync::Arc;

    let tree = PackageTree::new();
    let mut app = App::new();
    try_configure_rwr_source(&mut app, Some(&tree.install)).unwrap();
    fs::write(
        tree.install
            .join("media/packages/vanilla/models/soldier_animations.xml"),
        "<animations>",
    )
    .unwrap();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin));
    let mut state = SystemState::<(CatalogAssets, Res<DiscoveredRwrFiles>)>::new(app.world_mut());
    let (assets, files) = state.get_mut(app.world_mut()).unwrap();
    let pending = assets.request(&files, None, "running").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.update();
        let (mut assets, _) = state.get_mut(app.world_mut()).unwrap();
        match assets.selection_ready(&pending) {
            Ok(false) => {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            Err(CatalogLoadError::LoadFailed(source)) => {
                let AssetLoadError::AssetLoaderError(loader) = source.as_ref() else {
                    panic!("unexpected library error: {source}");
                };
                assert_eq!(pending.animations.path(), Some(loader.path()));
                assert!(matches!(
                    loader.error().downcast_ref::<RwrAssetError>(),
                    Some(RwrAssetError::Animation(rwr_data::Error::Xml(_)))
                ));
                assert!(matches!(assets.take_animations(pending.animations),
                    Err(CatalogLoadError::LoadFailed(error)) if Arc::ptr_eq(&source, &error)));
                break;
            }
            other => panic!("unexpected selection state: {other:?}"),
        }
    }
}

#[test]
fn standalone_selection_queues_only_one_model_and_separates_identical_paths() {
    let tree = PackageTree::new();
    let other = tree.manual.parent().unwrap().join("second");
    let path = "scratch/models/a/agent.xml";
    fs::create_dir_all(other.join("scratch/models/a")).unwrap();
    fs::write(other.join(path), MODEL).unwrap();
    fs::write(
        other.join("scratch/models/soldier_animations.xml"),
        CLIPS.replace("running", "other"),
    )
    .unwrap();
    let request = PackageRequest {
        discovery: DiscoveryOptions {
            asset_roots: vec![("first".into(), tree.manual), ("second".into(), other)],
            ..default()
        },
        package: Some("first/scratch".into()),
        animations_from: Some("second/scratch".into()),
    };
    let roots = request.discovery.discover_from_steam(None).unwrap();
    assert!(roots.install.is_none());
    let mut app = App::new();
    request.configure_with_roots(&mut app, roots).unwrap();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin))
        .add_systems(
            Startup,
            |mut commands: Commands, assets: CatalogAssets, files: Res<DiscoveredRwrFiles>| {
                assert!(assets.request(&files, Some("agent"), "other").is_err());
                let pending = assets
                    .request(&files, Some("a/agent.xml"), "other")
                    .unwrap();
                commands.insert_resource(pending);
            },
        );
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.world().resource::<Assets<RwrXmlAsset>>().len() < 2 {
        app.update();
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let world = app.world();
    let xml = world.resource::<Assets<RwrXmlAsset>>();
    let pending = world.resource::<PendingSelection>();
    let model = pending.model.as_ref().unwrap();
    assert_eq!(xml.len(), 2);
    assert!(matches!(xml.get(model), Some(RwrXmlAsset::Model(_))));
    assert!(
        matches!(xml.get(&pending.animations),Some(RwrXmlAsset::Animations(a)) if a.name_to_index.contains_key("other"))
    );
    let other_path = model
        .path()
        .unwrap()
        .clone()
        .with_source(pending.animations.path().unwrap().source().clone());
    assert_eq!(model.path().unwrap().path(), other_path.path());
    let second: Handle<RwrXmlAsset> = world.resource::<AssetServer>().load(other_path);
    assert_ne!(model.id(), second.id());
}
