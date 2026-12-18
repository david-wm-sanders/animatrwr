use super::*;
use crate::plugins::viewer::tests::{
    embedded_viewer, embedded_viewer_with, send_world_key, type_key,
};
use crate::plugins::viewer::ui::tools::tests::{enable_tools, popup_text};
use rwr_catalog::{
    discovery::DiscoveredRoots,
    integration::{ActivePackage, PackageRequest},
};
use std::fs;

use crate::plugins::viewer::catalog::ViewerSelection;
use bevy_voxel_anim::{VoxelGeometryCache, VoxelRenderSettings};

fn picker() -> (App, tempfile::TempDir) {
    picker_with(|_| {})
}

fn picker_with(configure: impl FnOnce(&mut App)) -> (App, tempfile::TempDir) {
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
    (embedded_viewer_with(app, configure), temp)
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

fn visible_matches(world: &mut World) -> Vec<String> {
    let children = world
        .query_filtered::<&Children, With<SearchResultsContainer>>()
        .single(world)
        .unwrap();
    children
        .iter()
        .filter(|id| world.get::<Node>(*id).unwrap().display != Display::None)
        .filter_map(|id| world.get::<SearchResultContent>(id)?.name.clone())
        .collect()
}

#[test]
fn switching_to_a_shared_library_interleaves_matching_models_and_clips() {
    let (mut app, temp) = picker();
    let models = temp.path().join("winter/models");
    for name in ["alpha", "second"] {
        fs::copy(models.join("test.xml"), models.join(format!("{name}.xml"))).unwrap();
    }
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    confirm(&mut app);
    let world = app.world_mut();
    let handle = world
        .resource::<LoadedCatalog>()
        .animations
        .clone()
        .unwrap();
    {
        let mut animations = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let animation = &mut *animations.get_mut(&handle).unwrap();
        animation.name_to_index.clear();
        for name in ["zest", "east", "rest"] {
            animation.name_to_index.insert(name.into(), 0);
        }
    }
    type_key(&mut app, KeyCode::KeyF, "f");
    let all = ["alpha", "east", "second", "rest", "test", "zest"];
    assert_eq!(visible_matches(app.world_mut()), all);
    type_key(&mut app, KeyCode::KeyE, "e");
    assert_eq!(
        visible_matches(app.world_mut()),
        ["second", "east", "test", "rest", "zest"]
    );
    type_key(&mut app, KeyCode::Backspace, "");
    assert_eq!(visible_matches(app.world_mut()), all);
    type_key(&mut app, KeyCode::KeyE, "es");
    assert_eq!(visible_matches(app.world_mut()), ["test", "rest", "zest"]);
    type_key(&mut app, KeyCode::Enter, "");
    let world = app.world();
    let index = world.resource::<ViewerSelection>().active;
    assert_eq!(world.resource::<LoadedCatalog>().models[index].0, "test");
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
    world.write_message(crate::plugins::viewer::input::Control::Photo);
    world.run_schedule(PreUpdate);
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
            .query::<&crate::plugins::viewer::switch::Progress>()
            .iter(world)
            .any(|phase| matches!(phase, crate::plugins::viewer::switch::Progress::Loading))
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

fn previous_tab(app: &mut App) {
    send_world_key(
        app.world_mut(),
        KeyCode::ShiftLeft,
        "",
        bevy::input::ButtonState::Pressed,
        false,
    );
    type_key(app, KeyCode::Tab, "");
    send_world_key(
        app.world_mut(),
        KeyCode::ShiftLeft,
        "",
        bevy::input::ButtonState::Released,
        false,
    );
    app.update();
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
    assert!(world.query::<&Text>().iter(world).any(|t| {
        t.replace(['\u{2068}', '\u{2069}'], "")
            .contains("Skipped 1 model")
    }));
    type_key(&mut app, KeyCode::KeyF, "f");
    previous_tab(&mut app);
    assert_eq!(
        app.world().resource::<SearchState>().tab,
        SearchTab::Libraries
    );
    type_key(&mut app, KeyCode::KeyB, "bad");
    type_key(&mut app, KeyCode::Enter, "");
    settle(&mut app);
    let state = app.world().resource::<SearchState>();
    let error = state.error.as_ref().unwrap();
    assert!(
        matches!(error, SwitchFailure::Rejected {counts, ..} if counts.incompatible == 1),
        "{error:?}"
    );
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
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 1);
}

#[test]
fn switched_grid_uses_only_the_new_roster_and_preserves_paused_playback() {
    use crate::plugins::viewer::{AnimationViewer, ViewerStartup};
    use bevy_voxel_anim::{LoopMode, components::VoxelModelRef};
    let (mut app, temp) = picker_with(|app| {
        app.insert_resource(ViewerStartup {
            animation: Some("0".into()),
            time: 0.75,
            paused: true,
            ..default()
        });
    });
    assert!(!app.world().contains_resource::<ViewerStartup>());
    // The switch should carry the user's latest playback choice.
    type_key(&mut app, KeyCode::Space, "");
    fs::copy(
        temp.path().join("local/models/test.xml"),
        temp.path().join("local/models/second.xml"),
    )
    .unwrap();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    confirm(&mut app);
    let id = app.world().resource::<ViewerSelection>().character.unwrap();
    let player = app.world().get::<AnimationPlayer>(id).unwrap();
    assert!(player.playing);
    assert_eq!(player.clip_name, "dancing, flossing");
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
    ] {
        type_key(&mut app, key, "");
    }
    let world = app.world_mut();
    assert_eq!(expected.len(), 2);
    for (model, set, player) in world
        .query::<(&VoxelModelRef, &AnimationSet, &AnimationPlayer)>()
        .iter(world)
    {
        expected.swap_remove(expected.iter().position(|&id| id == model.0.id()).unwrap());
        assert_eq!(set.0.id(), library);
        assert!(!player.playing);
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
    world.trigger(bevy::ui_widgets::Activate { entity: tab });
    app.update();
    let world = app.world_mut();
    let row = world
        .query::<(Entity, &SearchResultEntry)>()
        .iter(world)
        .find(|(_, entry)| matches!(entry.0, SearchChoice::Package(_, true)))
        .unwrap()
        .0;
    world.trigger(bevy::ui_widgets::Activate { entity: row });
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

#[test]
fn scrollbar_and_picker_share_logical_offsets_without_moving_the_camera() {
    use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy::ui_widgets::{ControlOrientation, Scrollbar};
    let (mut app, _temp) = picker();
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    let scrollbar = world.query::<&Scrollbar>().single(world).unwrap();
    assert_eq!(scrollbar.orientation, ControlOrientation::Vertical);
    assert!((scrollbar.min_thumb_length - 24.).abs() < f32::EPSILON);
    let target = scrollbar.target;
    assert!(world.get::<SearchResultsContainer>(target).is_some());
    let editor = world.resource::<InputFocus>().get().unwrap();
    *world.get_mut::<ComputedNode>(target).unwrap() = ComputedNode {
        size: Vec2::splat(200.),
        content_size: Vec2::new(200., 1000.),
        inverse_scale_factor: 0.5,
        ..ComputedNode::DEFAULT
    };
    let offset = |app: &App| app.world().get::<ScrollPosition>(target).unwrap().y;
    for (unit, y, expected) in [
        (MouseScrollUnit::Line, -1., 33.),
        (MouseScrollUnit::Pixel, -50., 49.5),
        (MouseScrollUnit::Line, 2., 0.),
    ] {
        app.world_mut().write_message(MouseWheel {
            phase: bevy::input::touch::TouchPhase::Moved,
            unit,
            x: 0.,
            y,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!((offset(&app) - expected).abs() < 1e-5);
        assert!(
            app.world()
                .resource::<crate::plugins::viewer::input::Frame>()
                .wheel
                .abs()
                < f32::EPSILON
        );
    }
    type_key(&mut app, KeyCode::End, "");
    assert!((offset(&app) - 400.).abs() < 1e-5);
    type_key(&mut app, KeyCode::PageUp, "");
    assert!((offset(&app) - 333.).abs() < 1e-5);
    type_key(&mut app, KeyCode::KeyZ, "zz");
    assert!(offset(&app).abs() < f32::EPSILON);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(editor));
}

#[test]
fn field_owns_spaces_cursor_edits_and_ime_until_commit() {
    use bevy::window::Ime;
    let mut app = embedded_viewer(App::new());
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<SearchEditor>>()
        .single(world)
        .unwrap();
    assert_eq!(world.resource::<InputFocus>().get(), Some(id));
    assert!(world.resource::<SearchState>().query.is_empty());
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Space, " ");
    type_key(&mut app, KeyCode::KeyD, "dg");
    type_key(&mut app, KeyCode::ArrowLeft, "");
    type_key(&mut app, KeyCode::KeyO, "o");
    assert_eq!(app.world().resource::<SearchState>().query, "f dog");
    type_key(&mut app, KeyCode::Escape, "");
    type_key(&mut app, KeyCode::KeyF, "f");
    let window = Entity::PLACEHOLDER;
    app.world_mut().write_message(Ime::Preedit {
        window,
        value: "danc".into(),
        cursor: Some((4, 4)),
    });
    app.update();
    assert!(app.world().get::<EditableText>(id).unwrap().is_composing());
    set_language(&mut app, crate::plugins::viewer::i18n::Locale::EnXa);
    assert!(app.world().get::<EditableText>(id).unwrap().is_composing());
    type_key(&mut app, KeyCode::Escape, "");
    assert!(app.world().resource::<SearchState>().open);
    app.world_mut().write_message(Ime::Commit {
        window,
        value: "dancing".into(),
    });
    type_key(&mut app, KeyCode::Enter, "");
    let search = app.world().resource::<SearchState>();
    assert!(search.open);
    assert_eq!(search.query, "dancing");
    type_key(&mut app, KeyCode::Escape, "");
    assert!(!app.world().resource::<SearchState>().open);
    assert_ne!(app.world().resource::<InputFocus>().get(), Some(id));
}

#[test]
fn disabled_rows_and_modal_close_use_widget_activation() {
    use bevy::{ui::InteractionDisabled, ui_widgets::Activate};
    let (mut app, _temp) = picker();
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    let row = world
        .query_filtered::<Entity, With<SearchResultEntry>>()
        .iter(world)
        .next()
        .unwrap();
    let close = world
        .query_filtered::<Entity, With<layout::Close>>()
        .single(world)
        .unwrap();
    world.entity_mut(row).insert(InteractionDisabled);
    world.trigger(Activate { entity: row });
    app.update();
    assert!(app.world().resource::<SearchState>().open);
    app.world_mut().trigger(Activate { entity: close });
    app.update();
    assert!(!app.world().resource::<SearchState>().open);
    assert!(app.world().resource::<InputFocus>().get().is_none());
}

fn set_language(app: &mut App, locale: crate::plugins::viewer::i18n::Locale) {
    use crate::plugins::viewer::i18n::Languages;
    app.world_mut()
        .resource_mut::<Languages>()
        .set_locale(locale);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        app.update();
        if app.world().resource::<Languages>().locale() == locale {
            break;
        }
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
    app.update();
}

fn visible_row_text(world: &World, row: Entity) -> Vec<String> {
    fn collect(world: &World, entity: Entity, cells: &mut Vec<String>) {
        if world
            .get::<Node>(entity)
            .is_some_and(|n| n.display == Display::None)
        {
            return;
        }
        if let Some(text) = world.get::<Text>(entity) {
            cells.push(text.0.clone());
        }
        if let Some(span) = world.get::<TextSpan>(entity) {
            cells.push(span.trim().to_string());
        }
        if let Some(children) = world.get::<Children>(entity) {
            for id in children.iter() {
                collect(world, id, cells);
            }
        }
    }
    let mut cells = Vec::new();
    collect(world, row, &mut cells);
    cells
}

#[test]
fn package_columns_share_a_header_and_keyboard_selection_keeps_the_qualified_key() {
    let (mut app, temp) = picker();
    let title = "An unusually long package title for the winter catalogue";
    fs::write(
        temp.path().join("winter/package_config.xml"),
        format!(r#"<package name="{title}"/>"#),
    )
    .unwrap();
    type_key(&mut app, KeyCode::KeyF, "f");
    let world = app.world_mut();
    let header = world
        .query_filtered::<Entity, With<packages::Header>>()
        .single(world)
        .unwrap();
    assert!(visible_row_text(world, header).is_empty());
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyC, "custom");
    let world = app.world();
    assert_eq!(
        visible_row_text(world, header),
        ["Package", "Origin", "Animation library"]
    );
    let focused = world.resource::<SearchNavigation>().focused.unwrap();
    assert_eq!(
        visible_row_text(world, focused),
        ["local", "(mods/local)", "Custom", "Local animations"]
    );
    type_key(&mut app, KeyCode::ArrowDown, "");
    let world = app.world();
    let focused = world.resource::<SearchNavigation>().focused.unwrap();
    assert_eq!(
        visible_row_text(world, focused),
        [title, "(mods/winter)", "Custom", "Library required"]
    );
    type_key(&mut app, KeyCode::Enter, "");
    let state = app.world().resource::<SearchState>();
    assert_eq!(state.tab, SearchTab::Libraries);
    assert_eq!(state.pending.as_ref().unwrap().as_str(), "mods/winter");
    type_key(&mut app, KeyCode::Tab, "");
    assert!(visible_row_text(app.world(), header).is_empty());
}

#[test]
fn translating_library_choices_keeps_focus_query_scroll_and_confirmation() {
    use crate::plugins::viewer::i18n::Locale;
    let (mut app, _temp) = picker();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    let world = app.world_mut();
    let row = world.resource::<SearchNavigation>().focused.unwrap();
    let field = world.resource::<InputFocus>().get();
    let viewport = world
        .query_filtered::<Entity, With<SearchResultsContainer>>()
        .single(world)
        .unwrap();
    world.get_mut::<ScrollPosition>(viewport).unwrap().y = 12.;
    set_language(&mut app, Locale::EnXa);
    let world = app.world_mut();
    assert!(world.resource::<PickerInput>().active);
    assert_eq!(world.resource::<InputFocus>().get(), field);
    assert_eq!(world.resource::<SearchNavigation>().focused, Some(row));
    assert!((world.get::<ScrollPosition>(viewport).unwrap().y - 12.).abs() < f32::EPSILON);
    assert_eq!(world.resource::<SearchState>().query, "shared");
    let cells = visible_row_text(world, row);
    assert!(
        cells.iter().any(|t| t.contains("Åñïmåţïöñš öñļý")),
        "{cells:?}"
    );
    assert!(cells.iter().any(|t| t == "(mods/shared)"));
    confirm(&mut app);
    let pair = app.world().resource::<ActivePackage>();
    assert_eq!(pair.package.as_str(), "mods/winter");
    assert_eq!(pair.library.as_str(), "mods/shared");
    choose_winter(&mut app);
    let world = app.world_mut();
    let selected = world.resource::<SearchNavigation>().focused.unwrap();
    let cells = visible_row_text(world, selected);
    assert!(cells.iter().any(|t| t.contains("Pŕévïöüš")), "{cells:?}");
    assert!(cells.iter().any(|t| t.contains("Åçţïvé")));
    assert!(cells.iter().any(|t| t == "(mods/shared)"));
    assert!(world.resource::<SearchState>().request.is_none());
}

#[test]
fn language_change_during_replacement_does_not_publish_cancelled_work() {
    use crate::plugins::viewer::{i18n::Locale, switch::Progress};
    use rwr_catalog::integration::{CatalogInput, CatalogLoading};
    let (mut app, _temp) = picker();
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyS, "shared");
    type_key(&mut app, KeyCode::Enter, "");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let world = app.world_mut();
        if world
            .query::<&Progress>()
            .iter(world)
            .any(|p| matches!(p, Progress::Loading))
        {
            break;
        }
        assert!(std::time::Instant::now() < until);
        app.update();
    }
    // Keep the pending batch behind the startup barrier while Fluent prepares.
    let mut startup = app.world_mut().resource_mut::<CatalogLoading>();
    startup.finished = false;
    startup.pending_animations = Some(CatalogInput::Xml(Handle::default()));
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(250),
    ));
    set_language(&mut app, Locale::EnXa);
    let world = app.world_mut();
    let (message, visibility) = world
        .query_filtered::<(&Text, &Visibility), With<Progress>>()
        .single(world)
        .unwrap();
    assert!(message.contains("Wåïtïng"));
    assert_eq!(*visibility, Visibility::Visible);
    assert_eq!(
        world
            .resource::<SearchState>()
            .request
            .as_ref()
            .unwrap()
            .package
            .as_str(),
        "mods/winter"
    );
    let mut startup = world.resource_mut::<CatalogLoading>();
    startup.pending_animations = None;
    startup.finished = true;
    type_key(&mut app, KeyCode::Escape, "");
    set_language(&mut app, Locale::EnGb);
    assert!(!app.world().resource::<SearchState>().open);
    assert!(app.world().resource::<LoadedCatalog>().models.is_empty());
    assert!(app.world().resource::<Pairings>().history.is_empty());
}

#[test]
fn failed_package_switch_keeps_the_picker_visible_and_restarts_feedback_on_retry() {
    use crate::plugins::viewer::switch::Progress;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let (mut app, temp) = picker_with(enable_tools);
    fs::copy(
        temp.path().join("bad/soldier_animations.xml"),
        temp.path().join("local/soldier_animations.xml"),
    )
    .unwrap();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyL, "local");
    let world = app.world_mut();
    let panel = world
        .query_filtered::<Entity, With<SearchPanel>>()
        .single(world)
        .unwrap();
    let progress = world
        .query_filtered::<Entity, With<Progress>>()
        .single(world)
        .unwrap();
    let focused = world.resource::<SearchNavigation>().focused.unwrap();
    for _ in 0..2 {
        type_key(&mut app, KeyCode::Enter, "");
        let world = app.world();
        assert!(world.resource::<SearchState>().request.is_some());
        assert_eq!(world.get::<Visibility>(panel), Some(&Visibility::Visible));
        assert_eq!(world.get::<Visibility>(progress), Some(&Visibility::Hidden));
        settle(&mut app);
        let world = app.world();
        assert_eq!(world.get::<Visibility>(panel), Some(&Visibility::Visible));
        assert_eq!(world.resource::<SearchNavigation>().focused, Some(focused));
        assert_eq!(world.resource::<SearchState>().query, "local");
        assert!(
            popup_text(&mut app)
                .unwrap()
                .contains("test has 15 particles")
        );
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(5)));
        app.update();
        assert!(popup_text(&mut app).is_some());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )));
        app.update();
        assert!(popup_text(&mut app).is_none());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    }
}

#[test]
fn a_single_particle_mismatch_keeps_the_model_and_counts_across_languages() {
    use crate::plugins::viewer::i18n::Locale;
    let (mut app, _temp) = picker_with(enable_tools);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyL, "local");
    confirm(&mut app);
    let character = app.world().resource::<ViewerSelection>().character.unwrap();
    type_key(&mut app, KeyCode::KeyF, "f");
    previous_tab(&mut app);
    type_key(&mut app, KeyCode::KeyB, "bad");
    type_key(&mut app, KeyCode::Enter, "");
    settle(&mut app);
    let message = popup_text(&mut app).unwrap();
    assert!(
        message.contains("test has 15 particles. This library requires 1."),
        "{message}"
    );
    assert!(message.contains("Choose a compatible library."));
    set_language(&mut app, Locale::EnXa);
    let translated = popup_text(&mut app).unwrap();
    assert!(
        translated.contains("test håš 15") && translated.contains("réqüïréš·· 1."),
        "{translated}"
    );
    assert_eq!(
        app.world().resource::<ViewerSelection>().character,
        Some(character)
    );
    assert!(app.world().get::<AnimationPlayer>(character).is_some());
    let state = app.world().resource::<SearchState>();
    assert!(state.request.is_none() && state.error.is_some());
    assert_eq!(
        app.world().resource::<ActivePackage>().library.as_str(),
        "mods/local"
    );
}

#[test]
fn ambiguous_packages_suggest_a_unique_key_and_keep_technical_details_in_logs() {
    use crate::plugins::viewer::i18n::Locale;
    use rwr_catalog::{PackageCandidate, PackageIndex};
    let (mut app, temp) = picker();
    let other = tempfile::tempdir().unwrap();
    fs::create_dir_all(other.path().join("winter/models")).unwrap();
    let index = PackageIndex::new(&DiscoveredRoots {
        asset_roots: vec![
            ("mods".into(), temp.path().to_owned()),
            ("extra".into(), other.path().to_owned()),
        ],
        ..default()
    })
    .unwrap();
    let ambiguous = SwitchFailure::Discovery(index.package("WiNtEr").unwrap_err());
    let key = index.package("mods/winter").unwrap().key.clone();
    let duplicate = SwitchFailure::Discovery(SelectionError::AmbiguousPackage {
        selector: key.to_string(),
        candidates: ["first", "second"]
            .map(|path| PackageCandidate {
                keys: vec![key.clone()],
                path: path.into(),
            })
            .into(),
    });
    let unknown = SwitchFailure::Loading(CatalogLoadError::SharedAnimationsUnavailable);
    for locale in [Locale::EnGb, Locale::EnXa] {
        set_language(&mut app, locale);
        let hud = app.world().resource::<Hud>();
        let (_, message) = switch_failure(hud, &ambiguous);
        assert!(
            message.contains("WiNtEr")
                && (message.contains("mods/winter") || message.contains("extra/winter")),
            "{message}"
        );
        assert!(!message.contains("--workshop-dir"));
        let (_, conflict) = switch_failure(hud, &duplicate);
        assert!(
            conflict.contains("mods/winter")
                && conflict.contains(if locale == Locale::EnGb {
                    "asset roots"
                } else {
                    "rööţš"
                }),
            "{conflict}"
        );
        let (_, fallback) = switch_failure(hud, &unknown);
        assert!(fallback.contains(&hud.msg_error_check_log()));
        assert!(!fallback.contains(&unknown.to_string()));
    }
}

#[test]
fn translating_a_rejection_preserves_the_previous_scene_and_error() {
    use crate::plugins::viewer::i18n::Locale;
    let (mut app, _temp) = picker_with(enable_tools);
    choose_winter(&mut app);
    type_key(&mut app, KeyCode::KeyB, "bad");
    type_key(&mut app, KeyCode::Enter, "");
    settle(&mut app);
    let summary = popup_text(&mut app).unwrap();
    assert!(
        summary.contains("Switch failed")
            && summary.contains("Skipped 2 models")
            && summary.contains("Choose a compatible animation library."),
        "{summary}"
    );
    set_language(&mut app, Locale::EnXa);
    let message = popup_text(&mut app).unwrap();
    assert!(
        message.contains("Swïtch") && message.contains("Škïppëd") && message.contains("çömpåţïblé"),
        "{message}"
    );
    assert!(app.world().resource::<SearchState>().error.is_some());
    assert!(app.world().resource::<LoadedCatalog>().models.is_empty());
    assert!(app.world().resource::<Pairings>().history.is_empty());
    type_key(&mut app, KeyCode::Escape, "");
    assert!(popup_text(&mut app).is_none());
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::Tab, "");
    type_key(&mut app, KeyCode::KeyC, "Custom");
    let world = app.world_mut();
    assert!(
        world
            .query::<(&SearchResultEntry, &Node)>()
            .iter(world)
            .any(|(row, node)| node.display != Display::None
                && matches!(&row.0,SearchChoice::Package(key,_) if key.as_str()=="mods/winter"))
    );
}

#[test]
fn catalogue_and_language_cycles_reuse_the_input_controller_and_picker_rows() {
    use crate::plugins::viewer::{camera::ViewerCamera, i18n::Locale};
    use bevy_enhanced_input::{
        context::instance::ContextInstances,
        prelude::{ActionSettings, Binding},
    };
    fn entities<T: Component>(world: &mut World) -> Vec<Entity> {
        let mut result = world
            .query_filtered::<Entity, With<T>>()
            .iter(world)
            .collect::<Vec<_>>();
        result.sort_unstable();
        result
    }
    let controller = |world: &mut World| {
        let contexts = world
            .resource::<ContextInstances<PreUpdate>>()
            .iter()
            .map(|ctx| (ctx.entity(), ctx.name().to_string()))
            .collect::<Vec<_>>();
        (
            contexts,
            entities::<ActionSettings>(world),
            entities::<Binding>(world),
        )
    };
    let (mut app, _temp) = picker();
    let initial = controller(app.world_mut());
    assert_eq!(initial.0.len(), 8);
    assert!(initial.0.iter().all(|ctx| ctx.0 == initial.0[0].0));
    assert!(!initial.1.is_empty() && !initial.2.is_empty());
    let camera = entities::<ViewerCamera>(app.world_mut());
    for locale in [Locale::EnXa, Locale::EnGb, Locale::EnXa, Locale::EnGb] {
        choose_winter(&mut app);
        type_key(&mut app, KeyCode::KeyS, "shared");
        let rows = entities::<SearchResultEntry>(app.world_mut());
        let selected = app.world().resource::<SearchNavigation>().focused;
        let model = entities::<AnimationPlayer>(app.world_mut());
        set_language(&mut app, locale);
        assert_eq!(entities::<SearchResultEntry>(app.world_mut()), rows);
        assert_eq!(app.world().resource::<SearchNavigation>().focused, selected);
        assert_eq!(entities::<AnimationPlayer>(app.world_mut()), model);
        confirm(&mut app);
        for key in [KeyCode::KeyX, KeyCode::F1, KeyCode::Escape, KeyCode::KeyX] {
            type_key(&mut app, key, "");
            assert_eq!(controller(app.world_mut()), initial);
        }
        type_key(&mut app, KeyCode::KeyF, "f");
        type_key(&mut app, KeyCode::Tab, "");
        type_key(&mut app, KeyCode::KeyL, "local");
        confirm(&mut app);
        assert_eq!(
            app.world().resource::<ActivePackage>().package.as_str(),
            "mods/local"
        );
        assert_eq!(controller(app.world_mut()), initial);
        assert_eq!(entities::<ViewerCamera>(app.world_mut()), camera);
    }
}
