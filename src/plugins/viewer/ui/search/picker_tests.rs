use super::*;
use crate::plugins::viewer::tests::{type_key, viewer_with_catalog};
use rwr_catalog::{
    discovery::DiscoveredRoots,
    integration::{ActivePackage, PackageRequest},
};
use std::fs;

// Simulate publication independently of the viewer asset server. Only the
// directory index and startup selectors need to see these fixture files.
fn picker() -> (App, tempfile::TempDir, ActivePackage) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for dir in ["winter/models", "local/models", "shared"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(
        root.join("winter/models/test.xml"),
        include_str!("../../../../assets/soldier_agent_female_xmas.model"),
    )
    .unwrap();
    for dir in ["local", "shared"] {
        fs::write(root.join(dir).join("soldier_animations.xml"), "unparsed").unwrap();
    }
    let mut sources = App::new();
    PackageRequest {
        package: Some("mods/winter".into()),
        animations_from: Some("mods/shared".into()),
        ..default()
    }
    .configure_with_roots(
        &mut sources,
        DiscoveredRoots {
            asset_roots: vec![("mods".into(), root.canonicalize().unwrap())],
            ..default()
        },
    )
    .unwrap();
    let mut app = viewer_with_catalog();
    app.insert_resource(
        sources
            .world_mut()
            .remove_resource::<RegisteredRoots>()
            .unwrap(),
    );
    let active = sources
        .world_mut()
        .remove_resource::<ActivePackage>()
        .unwrap();
    (app, temp, active)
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
    assert!(search.preview.is_none());
}

#[test]
fn embedded_picker_requires_confirmation_and_escape_discards_the_preview() {
    let (mut app, _temp, requested) = picker();
    // Startup selected a pair but loading failed and left the embedded model.
    app.insert_resource(requested);
    *app.world_mut().resource_mut::<LoadedCatalog>() = default();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::Enter, "");
    assert!(app.world().resource::<SearchState>().preview.is_none());
    type_key(&mut app, KeyCode::KeyS, "shared");
    type_key(&mut app, KeyCode::Enter, "");
    let search = app.world().resource::<SearchState>();
    assert_eq!(
        search.preview.as_ref().unwrap().library.as_str(),
        "mods/shared"
    );
    type_key(&mut app, KeyCode::Escape, "");
    let search = app.world().resource::<SearchState>();
    assert!(!search.open && search.pending.is_none() && search.preview.is_none());
    assert!(app.world().resource::<Pairings>().history.is_empty());
    assert!(app.world().resource::<LoadedCatalog>().models.is_empty());
}

#[test]
fn only_successfully_published_libraries_are_suggested_on_return() {
    let (mut app, temp, active) = picker();
    // A successful load publishes both resources together.
    app.insert_resource(active);
    app.world_mut()
        .resource_mut::<LoadedCatalog>()
        .set_changed();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::Enter, "");
    let pair = app.world().resource::<Pairings>().active.clone().unwrap();
    assert_eq!(
        app.world().resource::<SearchState>().preview.as_ref(),
        Some(&pair)
    );
    type_key(&mut app, KeyCode::Escape, "");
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
    type_key(&mut app, KeyCode::KeyL, "local");
    type_key(&mut app, KeyCode::Enter, "");
    let preview = app
        .world()
        .resource::<SearchState>()
        .preview
        .as_ref()
        .unwrap();
    assert_eq!(preview.package, pair.package);
    assert_eq!(preview.library.as_str(), "mods/local");
    // The candidate disappears after preview. Failed resolution publishes nothing.
    fs::remove_file(temp.path().join("local/soldier_animations.xml")).unwrap();
    let index =
        rwr_catalog::PackageIndex::new(&app.world().resource::<RegisteredRoots>().roots).unwrap();
    assert!(
        index
            .resolve(preview.package.as_str(), Some(preview.library.as_str()))
            .is_err()
    );
    type_key(&mut app, KeyCode::Escape, "");
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::Enter, "");
    assert_eq!(
        app.world().resource::<SearchState>().preview.as_ref(),
        Some(&pair)
    );
    assert_eq!(
        app.world().resource::<Pairings>().active.as_ref(),
        Some(&pair)
    );
}

#[test]
fn mouse_selection_uses_local_animations_and_grid_and_timed_runs_block_switches() {
    let (mut app, _temp, _active) = picker();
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
    let pair = app
        .world()
        .resource::<SearchState>()
        .preview
        .as_ref()
        .unwrap();
    assert_eq!(pair.package.as_str(), "mods/local");
    assert_eq!(pair.package, pair.library);
    type_key(&mut app, KeyCode::Escape, "");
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
