use super::*;
use crate::plugins::viewer::tests::{embedded_viewer, type_key};
use rwr_catalog::{
    discovery::DiscoveredRoots,
    integration::{ActivePackage, PackageRequest},
};
use std::fs;

use crate::plugins::viewer::{ViewerHollowing, catalog::ViewerSelection};
use bevy_voxel_anim::{VoxelGeometryCache, VoxelRenderSettings};

fn picker() -> (App, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let model = include_str!("../../../../assets/soldier_agent_female_xmas.model");
    let clips = include_str!("../../../../assets/soldier.animations");
    for dir in ["winter", "local"] {
        fs::create_dir_all(root.join(dir).join("models")).unwrap();
        fs::write(root.join(dir).join("models/test.xml"), model).unwrap();
    }
    fs::write(
        root.join("winter/models/broken.xml"),
        "<model><skeleton><stick>",
    )
    .unwrap();
    fs::create_dir(root.join("shared")).unwrap();
    fs::create_dir(root.join("bad")).unwrap();
    fs::write(root.join("bad/soldier_animations.xml"),r#"<animations><animation comment="tiny" loop="1" end="1"><frame time="0"><position x="0" y="0" z="0"/></frame></animation></animations>"#).unwrap();
    for dir in ["local", "shared"] {
        fs::write(root.join(dir).join("soldier_animations.xml"), clips).unwrap();
    }
    let mut app = App::new();
    let registered = RegisteredRoots::register(
        &mut app,
        DiscoveredRoots {
            asset_roots: vec![("mods".into(), root.canonicalize().unwrap())],
            ..default()
        },
    );
    app.insert_resource(registered);
    (embedded_viewer(app), temp)
}

fn settle(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.world().resource::<SearchState>().request.is_some() {
        app.update();
        assert!(std::time::Instant::now() < deadline, "switch timed out");
        std::thread::yield_now();
    }
    for _ in 0..5 {
        app.update();
    }
}

fn confirm(app: &mut App) {
    type_key(app, KeyCode::Enter, "");
    assert!(app.world().resource::<SearchState>().request.is_some());
    settle(app);
    let search = app.world().resource::<SearchState>();
    assert!(!search.open, "{:?}", search.error);
}

fn choose_winter(app: &mut App) {
    type_key(app, KeyCode::KeyF, "f");
    type_key(app, KeyCode::Tab, "");
    type_key(app, KeyCode::KeyW, "WiNtEr");
    type_key(app, KeyCode::Enter, "");
    app.update();
    let search = app.world().resource::<SearchState>();
    assert_eq!(search.tab, SearchTab::Libraries);
    assert_eq!(search.pending.as_ref().unwrap().as_str(), "mods/winter");
    assert!(search.request.is_none());
}

#[test]
#[ignore = "requires installed vanilla, vanilla.winter and ww2_base packages"]
#[expect(
    clippy::print_stdout,
    reason = "Expose settled process checkpoints for manual memory sampling"
)]
fn installed_switch_cycles() {
    use crate::plugins::viewer::tests::external_viewer;
    use bevy_rwr_assets::{RwrXmlAsset, VoxelModelAsset};
    let launch = || {
        let mut app = App::new();
        let mut request = PackageRequest::default();
        request.discovery.rwr_dir = std::env::var_os("RWR_DIR").map(Into::into);
        request.configure(&mut app).unwrap();
        let mut app = external_viewer(app);
        settle(&mut app);
        assert_eq!(
            app.world().resource::<ActivePackage>().package.as_str(),
            "game/vanilla"
        );
        assert_eq!(app.world().resource::<Pairings>().history.len(), 1);
        app
    };
    let mut app = launch();
    // Give the external working-set sampler a stable window before the
    // next request (or before dropping the app at the final checkpoint).
    let checkpoint = |cycle| {
        println!("settled {} {cycle}", std::process::id());
        std::thread::sleep(std::time::Duration::from_millis(150));
    };
    checkpoint(0);
    for cycle in 1..=10 {
        let library = app
            .world()
            .resource::<LoadedCatalog>()
            .animations
            .as_ref()
            .unwrap()
            .id();
        for key in ["game/vanilla.winter", "game/ww2_base", "game/vanilla"] {
            type_key(&mut app, KeyCode::KeyF, "f");
            type_key(&mut app, KeyCode::Tab, "");
            type_key(&mut app, KeyCode::KeyA, key);
            if key.ends_with(".winter") {
                type_key(&mut app, KeyCode::Enter, "");
                if cycle == 1 {
                    type_key(&mut app, KeyCode::KeyV, "game/vanilla");
                }
            }
            confirm(&mut app);
            let world = app.world();
            assert_eq!(world.resource::<ActivePackage>().package.as_str(), key);
            let catalog = world.resource::<LoadedCatalog>();
            if key.ends_with(".winter") {
                assert_eq!(catalog.animations.as_ref().unwrap().id(), library);
            }
            assert_eq!(
                world.resource::<Assets<VoxelModelAsset>>().len(),
                catalog.models.len()
            );
            assert_eq!(world.resource::<Assets<VoxelAnimationAsset>>().len(), 1);
            assert!(world.resource::<Assets<RwrXmlAsset>>().is_empty());
            assert_eq!(world.resource::<VoxelGeometryCache>().len(), 1);
        }
        checkpoint(cycle);
    }
    drop(app);
    drop(launch());
}

#[test]
fn embedded_picker_requires_confirmation_and_escape_discards_the_scan() {
    let (mut app, _temp) = picker();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::Enter, "");
    assert!(app.world().resource::<SearchState>().request.is_none());
    type_key(&mut app, KeyCode::KeyS, "shared");
    type_key(&mut app, KeyCode::Enter, "");
    let world = app.world_mut();
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F12);
    world.run_schedule(Last);
    assert!(!world.contains_resource::<crate::plugins::viewer::photo::Snapshot>());
    assert!(!world.contains_resource::<crate::plugins::viewer::photo::Notice>());
    let search = app.world().resource::<SearchState>();
    assert_eq!(
        search
            .request
            .as_ref()
            .unwrap()
            .library
            .as_ref()
            .unwrap()
            .as_str(),
        "mods/shared"
    );
    type_key(&mut app, KeyCode::Escape, "");
    let search = app.world().resource::<SearchState>();
    assert!(!search.open && search.pending.is_none() && search.request.is_none());
    assert!(app.world().resource::<Pairings>().history.is_empty());
    assert!(app.world().resource::<LoadedCatalog>().models.is_empty());

    // Cancel again, this time once the scan has queued the XML requests.
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    type_key(&mut app, KeyCode::Enter, "");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        app.update();
        let world = app.world_mut();
        if world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.starts_with("Loading mods/winter"))
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
    }
    type_key(&mut app, KeyCode::Escape, "");
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyL, "local");
    confirm(&mut app);
    assert_eq!(
        app.world().resource::<ActivePackage>().package.as_str(),
        "mods/local"
    );
    assert_eq!(app.world().resource::<Pairings>().history.len(), 1);
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "Changing the library must preserve the stored playback speed exactly"
)]
fn only_successfully_published_libraries_are_suggested_on_return() {
    let (mut app, _temp) = picker();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    confirm(&mut app);
    let pair = app.world().resource::<Pairings>().active.clone().unwrap();
    let model = app.world().resource::<LoadedCatalog>().models[0].1.id();
    let character = app.world().resource::<ViewerSelection>().character;
    let world = app.world_mut();
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|t| t.contains("Skipped 1 model"))
    );
    type_key(&mut app, KeyCode::KeyF, "f");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    type_key(&mut app, KeyCode::Tab, "");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset(KeyCode::ShiftLeft);
    assert_eq!(
        app.world().resource::<SearchState>().tab,
        SearchTab::Libraries
    );
    type_key(&mut app, KeyCode::KeyB, "bad");
    type_key(&mut app, KeyCode::Enter, "");
    settle(&mut app);
    let error = app
        .world()
        .resource::<SearchState>()
        .error
        .as_ref()
        .unwrap();
    assert!(error.contains("1 incompatible"), "{error}");
    assert_eq!(
        app.world().resource::<ViewerSelection>().character,
        character
    );
    type_key(&mut app, KeyCode::Escape, "");
    choose_winter(&mut app);
    confirm(&mut app);
    assert_eq!(
        app.world().resource::<Pairings>().active.as_ref(),
        Some(&pair)
    );
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyL, "local");
    confirm(&mut app);
    assert_eq!(
        app.world().resource::<LoadedCatalog>().models[0].1.id(),
        model
    );
    assert_eq!(
        app.world().resource::<ActivePackage>().library.as_str(),
        "mods/local"
    );
    let library = app
        .world()
        .resource::<LoadedCatalog>()
        .animations
        .as_ref()
        .unwrap()
        .id();
    let entity = app.world().resource::<ViewerSelection>().character.unwrap();
    let mut player = app.world_mut().get_mut::<AnimationPlayer>(entity).unwrap();
    player.playing = false;
    player.speed = 0.5;
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = true;
    type_key(&mut app, KeyCode::F5, "");
    let hollowing = app.world().resource::<ViewerHollowing>().active;
    assert_ne!(hollowing, bevy_voxel_anim::VoxelHollowing::Disabled);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyL, "local");
    confirm(&mut app);
    let catalog = app.world().resource::<LoadedCatalog>();
    assert_eq!(catalog.animations.as_ref().unwrap().id(), library);
    assert_ne!(catalog.models[0].1.id(), model);
    let entity = app.world().resource::<ViewerSelection>().character.unwrap();
    let player = app.world().get::<AnimationPlayer>(entity).unwrap();
    assert!(!player.playing);
    assert_eq!(player.speed, 0.5);
    assert!(app.world().resource::<VoxelRenderSettings>().bone_colors);
    assert_eq!(app.world().resource::<ViewerHollowing>().active, hollowing);
    assert_eq!(
        app.world()
            .get::<bevy_voxel_anim::CharacterHollowing>(entity)
            .unwrap()
            .0,
        hollowing
    );
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 1);
}

#[test]
fn switched_grid_uses_only_the_new_roster_and_preserves_paused_playback() {
    use crate::plugins::viewer::AnimationViewer;
    use bevy_voxel_anim::{
        CharacterHollowing, LoopMode, VoxelHollowing, components::VoxelModelRef,
    };
    let (mut app, temp) = picker();
    fs::copy(
        temp.path().join("local/models/test.xml"),
        temp.path().join("local/models/second.xml"),
    )
    .unwrap();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    confirm(&mut app);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyL, "local");
    confirm(&mut app);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::KeyS, "second");
    type_key(&mut app, KeyCode::Enter, "");
    let selected = app.world().resource::<ViewerSelection>().active;
    let catalog = app.world().resource::<LoadedCatalog>();
    assert_eq!(catalog.models[selected].0, "second");
    let mut expected: Vec<_> = catalog.models.iter().map(|(_, model)| model.id()).collect();
    let library = catalog.animations.as_ref().unwrap().id();
    for key in [
        KeyCode::Space,
        KeyCode::KeyL,
        KeyCode::KeyB,
        KeyCode::KeyG,
        KeyCode::KeyX,
        KeyCode::F5,
    ] {
        type_key(&mut app, key, "");
    }
    let world = app.world_mut();
    assert_eq!(expected.len(), 2);
    for (model, set, player, hollowing) in world
        .query::<(
            &VoxelModelRef,
            &AnimationSet,
            &AnimationPlayer,
            &CharacterHollowing,
        )>()
        .iter(world)
    {
        expected.swap_remove(expected.iter().position(|&id| id == model.0.id()).unwrap());
        assert_eq!(set.0.id(), library);
        assert!(!player.playing);
        assert_eq!(hollowing.0, VoxelHollowing::Neighbours);
    }
    assert!(expected.is_empty());
    type_key(&mut app, KeyCode::KeyX, "");
    let world = app.world_mut();
    assert_eq!(world.resource::<ViewerSelection>().active, selected);
    assert!(
        !world
            .query::<&AnimationPlayer>()
            .single(world)
            .unwrap()
            .playing
    );
    assert!(world.resource::<LoopMode>().0);
    assert!(world.resource::<AnimationViewer>().show_sticks);
    assert!(world.resource::<VoxelRenderSettings>().bypass_skinning);
}

#[test]
fn mouse_selection_uses_local_animations_and_grid_and_timed_runs_block_switches() {
    let (mut app, _temp) = picker();
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    let tab = world
        .query::<(Entity, &SearchTab)>()
        .iter(world)
        .find(|(_, t)| **t == SearchTab::Packages)
        .unwrap()
        .0;
    world.entity_mut(tab).insert(PickingInteraction::Pressed);
    app.update();
    let world = app.world_mut();
    let row = world
        .query::<(Entity, &SearchResultEntry)>()
        .iter(world)
        .find(|(_, entry)| matches!(entry.0, SearchChoice::Package(_, true)))
        .unwrap()
        .0;
    world.entity_mut(row).insert(PickingInteraction::Pressed);
    app.update();
    settle(&mut app);
    let pair = app.world().resource::<ActivePackage>();
    assert_eq!(pair.package.as_str(), "mods/local");
    assert_eq!(pair.package, pair.library);
    type_key(&mut app, KeyCode::KeyX, "x");
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    let world = app.world_mut();
    assert_eq!(world.resource::<SearchState>().tab, SearchTab::Models);
    assert_eq!(world.get::<Node>(tab).unwrap().display, Display::None);
    world.init_resource::<BenchmarkProgress>();
    type_key(&mut app, KeyCode::KeyF, "f");
    assert!(!app.world().resource::<SearchState>().open);
}
