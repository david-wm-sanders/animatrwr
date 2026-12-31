use super::super::Choice;
use super::*;
use crate::plugins::viewer::{
    AnimationViewer, ShowRotationCycle, ViewerLanguage, ViewerMode,
    i18n::{Languages, Locale},
    input::{Control, registered_controls},
    settings::autosave::SaveFailure,
    tests::{embedded_viewer_with, type_key},
    ui::tools::{Tool, tests::enable_tools},
};
use bevy::{
    ui::InteractionDisabled,
    ui_widgets::{Activate, SliderPlugin, SliderValue, ValueChange},
};
use bevy_voxel_anim::{VoxelPath, VoxelRenderPreferences, VoxelRenderSettings};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

fn load(path: &Path) -> ViewerSettings {
    ViewerSettings::load(true, || Some(path.to_owned())).unwrap()
}

fn viewer(settings: ViewerSettings, cycle: bool) -> App {
    let mut app = App::new();
    app.insert_resource(settings.saved)
        .insert_resource(settings)
        .insert_resource(VoxelRenderPreferences::new(
            VoxelPath::ComputeDirect,
            default(),
        ));
    if cycle {
        app.insert_resource(ShowRotationCycle);
    }
    let mut app = embedded_viewer_with(app, |app| {
        enable_tools(app);
        app.add_plugins(SliderPlugin);
    });
    app.update();
    app
}

fn find<T: Component + PartialEq>(app: &mut App, value: T) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &T)>()
        .iter(world)
        .find(|(_, v)| **v == value)
        .unwrap()
        .0
}

fn press(app: &mut App, action: Action) {
    let entity = find(app, action);
    app.world_mut().trigger(Activate { entity });
    app.update();
}

#[test]
fn glow_sliders_preview_clamp_save_and_reset_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    let live = |app: &App| *app.world().resource::<GlowRange>();
    let change = |app: &mut App, field, value: f32| {
        let source = find(app, field);
        app.world_mut().trigger(ValueChange {
            source,
            value,
            is_final: true,
        });
        app.update();
    };
    let open = |app: &mut App| {
        hotkey(app);
        press(app, Action::Tab(Category::Appearance));
    };
    let defaults = GlowRange::new(4., 16.).unwrap();
    assert_eq!(live(&app), defaults);
    open(&mut app);
    change(&mut app, SliderField::GlowMaximum, 15.);
    change(&mut app, SliderField::GlowMinimum, 16.);
    assert_eq!(live(&app), GlowRange::new(15., 15.).unwrap());
    press(&mut app, Action::Cancel);
    assert_eq!(live(&app), defaults);
    assert!(!path.exists());
    open(&mut app);
    change(&mut app, SliderField::GlowMaximum, 1.);
    assert_eq!(live(&app), GlowRange::new(4., 4.).unwrap());
    change(&mut app, SliderField::GlowMaximum, 16.);
    change(&mut app, SliderField::GlowMinimum, 6.4);
    let expected = GlowRange::new(6.5, 16.).unwrap();
    assert_eq!(live(&app), expected);
    press(&mut app, Action::Apply);
    let mut app = viewer(load(&path), false);
    assert_eq!(live(&app), expected);
    open(&mut app);
    press(&mut app, Action::Reset(Field::GlowRange));
    assert_eq!(live(&app), defaults);
    press(&mut app, Action::Apply);
    assert_eq!(load(&path).pinned().glow_range, Edit::Keep);
}

#[test]
fn selection_glow_previews_cancels_and_survives_restart_and_reset() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    let live = |app: &App| *app.world().resource::<SelectionGlow>();
    assert_eq!(live(&app), SelectionGlow::Off);
    hotkey(&mut app);
    press(&mut app, Action::Tab(Category::Appearance));
    press(&mut app, Action::CycleGlow);
    assert_eq!(live(&app), SelectionGlow::Cyan);
    press(&mut app, Action::Cancel);
    assert_eq!(live(&app), SelectionGlow::Off);
    assert!(!path.exists());
    hotkey(&mut app);
    press(&mut app, Action::Tab(Category::Appearance));
    press(&mut app, Action::CycleGlow);
    press(&mut app, Action::CycleGlow);
    assert_eq!(live(&app), SelectionGlow::Dark);
    press(&mut app, Action::Apply);
    assert_eq!(
        load(&path).pinned().selection_glow,
        Edit::Set(SelectionGlow::Dark)
    );
    let mut app = viewer(load(&path), false);
    assert_eq!(live(&app), SelectionGlow::Dark);
    hotkey(&mut app);
    press(&mut app, Action::Tab(Category::Appearance));
    press(&mut app, Action::Reset(Field::Glow));
    assert_eq!(live(&app), SelectionGlow::Off);
    press(&mut app, Action::CycleGlow);
    press(&mut app, Action::ResetAppearance);
    assert_eq!(live(&app), SelectionGlow::Off);
    press(&mut app, Action::Apply);
    assert_eq!(load(&path).pinned().selection_glow, Edit::default());
}

fn gear(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<(Entity, &Control), With<Tool>>()
        .iter(world)
        .find(|(_, c)| **c == Control::Settings)
        .unwrap()
        .0
}

fn hotkey(app: &mut App) {
    type_key(app, KeyCode::F10, "");
}

fn focus(app: &App) -> Option<Entity> {
    app.world().resource::<InputFocus>().get()
}

// MinimalPlugins skips visibility propagation, which Tab requires.
fn propagate_visibility(world: &mut World) {
    for mut visibility in world
        .query_filtered::<&mut InheritedVisibility, With<Node>>()
        .iter_mut(world)
    {
        *visibility = InheritedVisibility::VISIBLE;
    }
}

fn disabled(app: &mut App) -> bool {
    let apply = find(app, Action::Apply);
    app.world().get::<InteractionDisabled>(apply).is_some()
}

#[test]
fn both_views_own_one_modal_and_restore_focus_on_dismissal() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    for cycle in [false, true] {
        let mut app = viewer(load(&path), cycle);
        for grid in [false, true] {
            if grid {
                app.insert_resource(ViewerMode::StressTest);
                app.update();
            }
            let entity = gear(&mut app);
            assert!(registered_controls(app.world()).any(|c| c == Control::Settings));
            propagate_visibility(app.world_mut());
            app.world_mut().resource_mut::<InputFocus>().clear();
            for control in [
                Control::Search,
                Control::Help,
                Control::Language,
                Control::Settings,
            ] {
                type_key(&mut app, KeyCode::Tab, "");
                let current = focus(&app).unwrap();
                assert_eq!(app.world().get::<Control>(current), Some(&control));
                assert_eq!(
                    app.world().get::<ChildOf>(current).unwrap().parent(),
                    app.world().get::<ChildOf>(entity).unwrap().parent()
                );
            }
            hotkey(&mut app);
            let sync = find(&mut app, Action::ToggleSync);
            assert_eq!(focus(&app), Some(sync));
            propagate_visibility(app.world_mut());
            type_key(&mut app, KeyCode::Tab, "");
            assert_ne!(focus(&app), Some(sync));
            let dialog = app.world().resource::<Draft>().root;
            let mut child = focus(&app).unwrap();
            while child != dialog {
                child = app.world().get::<ChildOf>(child).unwrap().parent();
            }
            for code in [KeyCode::F1, KeyCode::F8, KeyCode::KeyF] {
                type_key(&mut app, code, "");
                assert!(*app.world().resource::<Dialog>() == Dialog::Settings);
            }
            type_key(&mut app, KeyCode::Escape, "");
            assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
            assert_eq!(focus(&app), Some(entity));
            app.world_mut().trigger(Activate { entity });
            app.update();
            assert!(*app.world().resource::<Dialog>() == Dialog::Settings);
            app.world_mut().write_message(Action::Apply);
            hotkey(&mut app);
            assert!(!app.world().contains_resource::<Draft>());
        }
    }
    assert!(!path.exists());
}

#[test]
fn preview_slider_and_cancel_restore_live_session_without_writing() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    let world = app.world_mut();
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    world.get_mut::<Window>(window).unwrap().present_mode = PresentMode::Immediate;
    let initial_range = world.resource::<ViewerPreferences>().fade_range;
    world
        .entity_mut(camera)
        .insert((VoxelCameraFade, initial_range));
    let transform = *world.get::<Transform>(camera).unwrap();
    hotkey(&mut app);
    app.update();
    assert_eq!(
        app.world().resource::<Draft>().edits,
        SettingsEdits::default()
    );
    assert_eq!(
        app.world().get::<Window>(window).unwrap().present_mode,
        PresentMode::Immediate
    );
    press(&mut app, Action::ToggleSync);
    assert_eq!(
        app.world().get::<Window>(window).unwrap().present_mode,
        PresentMode::AutoNoVsync
    );
    press(&mut app, Action::Tab(Category::Camera));
    let source = find(&mut app, SliderField::Distance(Distance::Hidden));
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(source, FocusCause::Auto);
    type_key(&mut app, KeyCode::ArrowLeft, "");
    assert_eq!(
        app.world().get::<SliderValue>(source),
        Some(&SliderValue(14.5))
    );
    assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
    press(&mut app, Action::ToggleFade);
    assert!(app.world().get::<VoxelCameraFade>(camera).is_none());
    press(&mut app, Action::ToggleFade);
    assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
    app.world_mut().trigger(ValueChange {
        source,
        value: 40_f32,
        is_final: true,
    });
    app.update();
    assert_eq!(
        app.world()
            .get::<VoxelCameraFadeRange>(camera)
            .unwrap()
            .distances(),
        [29.5, 30.]
    );
    press(&mut app, Action::ResetCamera);
    let edits = app.world().resource::<Draft>().edits;
    assert_eq!(edits.vsync, Edit::Set(false));
    assert_eq!(edits.fade_range, Edit::Reset);
    assert_eq!(edits.near_camera_fade, Edit::Reset);
    assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
    press(&mut app, Action::ToggleFade);
    assert!(app.world().get::<VoxelCameraFade>(camera).is_none());
    assert!(app.world().get::<VoxelCameraFadeRange>(camera).is_none());
    press(&mut app, Action::Cancel);
    assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
    assert_eq!(
        app.world().get::<VoxelCameraFadeRange>(camera),
        Some(&initial_range)
    );
    assert_eq!(app.world().get::<Transform>(camera), Some(&transform));
    assert_eq!(
        app.world().get::<Window>(window).unwrap().present_mode,
        PresentMode::Immediate
    );
    assert!(!path.exists());
}

#[test]
fn resetting_a_pinned_default_restores_automatic_model_reach() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    fs::write(&path, "[camera]\nfade_range = [15, 30]\n").unwrap();
    let mut app = viewer(load(&path), false);
    let world = app.world_mut();
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    let fixed = VoxelCameraFadeRange::default();
    world.entity_mut(camera).insert((VoxelCameraFade, fixed));
    for action in [Action::Cancel, Action::Apply] {
        hotkey(&mut app);
        press(&mut app, Action::Tab(Category::Camera));
        press(&mut app, Action::Reset(Field::Range));
        assert!(app.world().get::<VoxelCameraFadeRange>(camera).is_none());
        press(&mut app, Action::ToggleFade);
        press(&mut app, Action::ToggleFade);
        assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
        assert!(app.world().get::<VoxelCameraFadeRange>(camera).is_none());
        press(&mut app, action);
        let expected = matches!(action, Action::Cancel).then_some(fixed);
        assert_eq!(
            app.world().get::<VoxelCameraFadeRange>(camera).copied(),
            expected
        );
        assert_eq!(load(&path).camera_fade_override(), expected);
    }
}

#[test]
fn camera_reset_previews_and_saves_the_default_on_dithered_paths() {
    for renderer in [
        VoxelRenderPreferences::new(VoxelPath::VertexDirect, default()),
        VoxelRenderPreferences::gpu_indirect(default()),
    ] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.toml");
        fs::write(
            &path,
            "[camera]\nnear_camera_fade = false\nfade_range = [12, 28]\n",
        )
        .unwrap();
        let mut app = viewer(load(&path), false);
        app.insert_resource(renderer);
        let world = app.world_mut();
        let camera = world
            .query_filtered::<Entity, With<ViewerCamera>>()
            .single(world)
            .unwrap();
        hotkey(&mut app);
        press(&mut app, Action::Tab(Category::Camera));
        press(&mut app, Action::Reset(Field::Fade));
        assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
        assert_eq!(
            app.world()
                .get::<VoxelCameraFadeRange>(camera)
                .unwrap()
                .distances(),
            [12., 28.]
        );
        press(&mut app, Action::Apply);
        let saved = load(&path);
        assert!(saved.saved.near_camera_fade);
        assert_eq!(saved.pinned().near_camera_fade, Edit::Keep);
        assert_eq!(saved.saved.fade_range.distances(), [12., 28.]);
    }
}

#[test]
fn range_limits_keep_the_other_endpoint_valid() {
    let range = VoxelCameraFadeRange::new(15., 30.).unwrap();
    for (which, input, expected) in [
        (Distance::Hidden, -1., [0., 30.]),
        (Distance::Opaque, 50., [15., 32.5]),
        (Distance::Opaque, 0., [15., 15.5]),
    ] {
        assert_eq!(adjust(range, which, input).unwrap().distances(), expected);
    }
    assert!(adjust(range, Distance::Hidden, f32::NAN).is_none());
}

#[test]
fn apply_once_across_restart_respects_launch_overrides_and_explicit_resets() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    app.insert_resource(ViewerOverrides {
        vsync: Some(true),
        language: Some(ViewerLanguage::from_locale(Locale::EnGb)),
        near_camera_fade: Some(false),
        window_size: Some([910, 630]),
        ..default()
    });
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    world.get_mut::<Window>(window).unwrap().present_mode = PresentMode::Fifo;
    world
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set_physical_resolution(910, 630);
    hotkey(&mut app);
    press(&mut app, Action::CycleSize);
    press(&mut app, Action::ToggleFullscreen);
    assert_eq!(
        app.world().get::<Window>(window).unwrap().physical_size(),
        UVec2::new(910, 630)
    );
    press(&mut app, Action::ToggleSync);
    press(&mut app, Action::Tab(Category::Camera));
    // Explicitly pin the default for the next launch while this one forces it off.
    press(&mut app, Action::ToggleFade);
    press(&mut app, Action::ToggleFade);
    let world = app.world_mut();
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    assert!(world.get::<VoxelCameraFade>(camera).is_none());
    assert!(!path.exists());
    app.world_mut().write_message(Action::Apply);
    press(&mut app, Action::Apply);
    assert!(!app.world().contains_resource::<Draft>());
    assert_eq!(
        app.world().get::<Window>(window).unwrap().present_mode,
        PresentMode::Fifo
    );
    assert!(!app.world().resource::<ViewerPreferences>().near_camera_fade);
    let saved = load(&path);
    assert!(!saved.saved.vsync);
    assert!(saved.saved.near_camera_fade);
    assert_eq!(saved.pinned().near_camera_fade, Edit::Set(true));
    assert_eq!(saved.pinned().language, Edit::Keep);
    let mut app = viewer(saved, false);
    hotkey(&mut app);
    press(&mut app, Action::ResetAll);
    assert!(load(&path).saved.near_camera_fade);
    press(&mut app, Action::Apply);
    assert_eq!(load(&path).pinned(), SettingsEdits::default());
}

fn toolbar(app: &mut App, control: Control) {
    let world = app.world_mut();
    let entity = world
        .query_filtered::<(Entity, &Control), With<Tool>>()
        .iter(world)
        .find(|(_, id)| **id == control)
        .unwrap()
        .0;
    world.trigger(Activate { entity });
    app.update();
}

fn advance(app: &mut App, ms: u64) {
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_millis(ms),
    ));
    app.update();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ));
}

#[test]
fn globe_remembers_the_choice_even_when_system_and_english_match() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    advance(&mut app, 0);
    for choice in [Some(Locale::EnGb), None, Some(Locale::EnXa)] {
        toolbar(&mut app, Control::Language);
        let current = app.world().resource::<ViewerPreferences>().language;
        let selected = find(
            &mut app,
            Choice::Language(current.map(ViewerLanguage::locale)),
        );
        assert_eq!(focus(&app), Some(selected));
        let entity = find(&mut app, Choice::Language(choice));
        app.world_mut().trigger(Activate { entity });
        let deadline = Instant::now() + Duration::from_secs(5);
        while *app.world().resource::<Dialog>() != Dialog::Closed {
            app.update();
            assert!(Instant::now() < deadline);
        }
        let requested = choice.map(ViewerLanguage::from_locale);
        assert_eq!(
            app.world().resource::<Languages>().locale(),
            choice.unwrap_or(Locale::EnGb)
        );
        assert_ne!(load(&path).pinned().language, Edit::Set(requested));
        advance(&mut app, 1001);
        assert_eq!(load(&path).pinned().language, Edit::Set(requested));
    }
    let world = app.world_mut();
    world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .unwrap()
        .resolution
        .set_physical_resolution(800, 600);
    hotkey(&mut app);
    let world = app.world_mut();
    let apply = world.resource::<Controls>().msg_settings_apply();
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|label| label.as_str() == apply)
    );
    press(&mut app, Action::ResetAll);
    press(&mut app, Action::Apply);
    assert_eq!(
        load(&path).saved.language,
        Some(ViewerLanguage::from_locale(Locale::EnXa))
    );
}

#[test]
fn dismissing_the_globe_and_quitting_on_the_deadline_saves_only_the_toggle() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    advance(&mut app, 0);
    type_key(&mut app, KeyCode::KeyC, "c");
    toolbar(&mut app, Control::Language);
    app.world_mut()
        .write_message(Choice::Language(Some(Locale::EnXa)));
    app.world_mut().write_message(Choice::Close);
    app.update();
    assert_eq!(app.world().resource::<Languages>().locale(), Locale::EnGb);
    assert!(!path.exists());
    app.world_mut().write_message(AppExit::Success);
    advance(&mut app, 1000);
    assert_eq!(
        load(&path).pinned(),
        SettingsEdits {
            bone_colours: Edit::Set(true),
            ..default()
        }
    );
}

#[test]
fn inspection_actions_coalesce_restore_and_ignore_programmatic_changes() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    advance(&mut app, 0);
    type_key(&mut app, KeyCode::KeyC, "c");
    toolbar(&mut app, Control::Colours);
    advance(&mut app, 1200);
    assert!(!path.exists());
    toolbar(&mut app, Control::Skeleton);
    advance(&mut app, 700);
    type_key(&mut app, KeyCode::KeyC, "c");
    advance(&mut app, 700);
    assert!(!path.exists());
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    advance(&mut app, 301);
    let settings = load(&path);
    assert_eq!(
        settings.pinned(),
        SettingsEdits {
            bone_colours: Edit::Set(true),
            show_skeleton: Edit::Set(true),
            ..default()
        }
    );
    let mut restarted = viewer(settings, false);
    assert!(
        restarted
            .world()
            .resource::<VoxelRenderSettings>()
            .bone_colors
    );
    assert!(restarted.world().resource::<AnimationViewer>().show_sticks);
    restarted
        .world_mut()
        .resource_mut::<AnimationViewer>()
        .show_sticks = false;
    restarted
        .world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = false;
    advance(&mut restarted, 1500);
    assert!(
        load(&path).saved.inspection.show_skeleton && load(&path).saved.inspection.bone_colours
    );
}

#[test]
fn failed_autosaves_keep_the_live_choice_without_spinning_or_overwriting() {
    for conflict in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.toml");
        fs::write(&path, "# saved").unwrap();
        let mut app = viewer(load(&path), false);
        advance(&mut app, 0);
        type_key(&mut app, KeyCode::KeyC, "c");
        let original = path.metadata().unwrap().permissions();
        let failure = if conflict {
            fs::write(&path, "# changed").unwrap();
            SaveFailure::Changed
        } else {
            let mut permissions = original.clone();
            permissions.set_readonly(true);
            fs::set_permissions(&path, permissions).unwrap();
            SaveFailure::Write
        };
        let mut cursor = app
            .world()
            .resource::<Messages<SaveFailure>>()
            .get_cursor_current();
        advance(&mut app, 1001);
        assert_eq!(
            cursor
                .read(app.world().resource::<Messages<SaveFailure>>())
                .copied()
                .collect::<Vec<_>>(),
            [failure]
        );
        assert!(app.world().resource::<VoxelRenderSettings>().bone_colors);
        fs::set_permissions(&path, original).unwrap();
        app.update();
        advance(&mut app, 1200);
        assert_eq!(
            cursor
                .read(app.world().resource::<Messages<SaveFailure>>())
                .count(),
            0
        );
        assert!(!load(&path).saved.inspection.bone_colours);
        app.world_mut().write_message(AppExit::Success);
        app.update();
        if conflict {
            assert_eq!(fs::read_to_string(&path).unwrap(), "# changed");
        } else {
            assert!(load(&path).saved.inspection.bone_colours);
        }
    }
}

#[test]
fn autosave_and_tab_edits_have_independent_lifetimes() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    for close in [Action::Cancel, Action::Apply] {
        let mut app = viewer(load(&path), false);
        advance(&mut app, 0);
        type_key(&mut app, KeyCode::KeyG, "g");
        hotkey(&mut app);
        press(&mut app, Action::ToggleSync);
        if close == Action::Cancel {
            advance(&mut app, 1100);
            assert!(load(&path).saved.inspection.show_skeleton);
            assert!(load(&path).saved.vsync);
        }
        press(&mut app, close);
        let saved = load(&path).saved;
        assert_eq!(saved.inspection.show_skeleton, close == Action::Cancel);
        assert_eq!(saved.vsync, close == Action::Cancel);
    }
}

#[test]
fn exit_flushes_only_pending_inspection_choices() {
    for window_close in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.toml");
        let mut app = viewer(load(&path), false);
        advance(&mut app, 0);
        type_key(&mut app, KeyCode::KeyG, "g");
        type_key(&mut app, KeyCode::Escape, "");
        type_key(&mut app, KeyCode::KeyN, "n");
        assert!(!path.exists());
        if window_close {
            hotkey(&mut app);
            press(&mut app, Action::ToggleSync);
            app.add_systems(
                Last,
                bevy::window::exit_on_all_closed.in_set(bevy::window::ExitSystems),
            );
            let world = app.world_mut();
            let window = world
                .query_filtered::<Entity, With<PrimaryWindow>>()
                .single(world)
                .unwrap();
            world.despawn(window);
            app.world_mut().run_schedule(Last);
        } else {
            type_key(&mut app, KeyCode::Escape, "");
            type_key(&mut app, KeyCode::KeyY, "y");
        }
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        assert_eq!(
            load(&path).pinned(),
            SettingsEdits {
                show_skeleton: Edit::Set(true),
                ..default()
            }
        );
    }
}

#[test]
fn graphics_labels_keep_the_launch_request_separate_from_the_saved_preference() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let original = "[display]\ngraphics = 'ultra' # keep\n";
    fs::write(&path, original).unwrap();
    let mut app = viewer(load(&path), false);
    app.world_mut().resource_mut::<ViewerOverrides>().graphics = Some(GraphicsProfile::Medium);
    app.world_mut().resource_mut::<ViewerPreferences>().graphics = GraphicsProfile::Medium;
    hotkey(&mut app);
    let world = app.world_mut();
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.contains("Requested  ·  Medium")
                && text.contains("Active  ·  Waiting for a frame")
                && text.contains("Saved  ·  Ultra"))
    );
    press(&mut app, Action::Cancel);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn window_preview_rolls_back_and_graphics_wait_for_restart() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    fs::write(
        &path,
        "[display]\nfullscreen = false\nwindow_size = [910, 630]\ngraphics = 'medium'\n",
    )
    .unwrap();
    let mut app = viewer(load(&path), false);
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    let position = WindowPosition::At(IVec2::new(48, 72));
    let window = |app: &App| {
        let w = app.world().get::<Window>(id).unwrap();
        (w.mode, w.physical_size(), w.position)
    };
    world.get_mut::<Window>(id).unwrap().position = position;
    world
        .get_mut::<Window>(id)
        .unwrap()
        .resolution
        .set_physical_resolution(910, 630);
    let original = window(&app);
    hotkey(&mut app);
    press(&mut app, Action::CycleSize);
    assert_eq!(window(&app).1, UVec2::new(800, 600));
    press(&mut app, Action::ToggleFullscreen);
    assert!(matches!(
        window(&app).0,
        WindowMode::BorderlessFullscreen(_)
    ));
    app.world_mut().get_mut::<Window>(id).unwrap().position = WindowPosition::Automatic;
    press(&mut app, Action::CycleGraphics);
    assert_eq!(
        app.world().resource::<Draft>().values().graphics,
        GraphicsProfile::High
    );
    press(&mut app, Action::Cancel);
    assert_eq!(window(&app), original);
    assert_eq!(load(&path).saved.graphics, GraphicsProfile::Medium);
    hotkey(&mut app);
    press(&mut app, Action::CycleGraphics);
    press(&mut app, Action::ToggleFullscreen);
    press(&mut app, Action::CycleSize);
    press(&mut app, Action::Apply);
    assert_eq!(
        app.world().resource::<ViewerPreferences>().graphics,
        GraphicsProfile::Medium
    );
    assert_eq!(
        app.world().resource::<VoxelRenderPreferences>().path(),
        VoxelPath::ComputeDirect
    );
    let saved = load(&path).saved;
    assert_eq!(saved.graphics, GraphicsProfile::High);
    assert!(saved.fullscreen);
    assert_eq!(saved.window_size, [800, 600]);
    type_key(&mut app, KeyCode::F11, "");
    assert_eq!(window(&app).0, WindowMode::Windowed);
    assert_eq!(window(&app).1, UVec2::new(800, 600));
    assert!(load(&path).saved.fullscreen);
}

#[test]
fn movement_changes_apply_together_and_cancel_keeps_the_camera_still() {
    use crate::plugins::viewer::{settings::CameraTuning, tests::with_catalog};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = with_catalog(viewer(load(&path), false));
    for grid in [false, true] {
        if grid {
            type_key(&mut app, KeyCode::KeyX, "x");
            app.update();
        }
        let world = app.world_mut();
        let id = world
            .query_filtered::<Entity, With<ViewerCamera>>()
            .single(world)
            .unwrap();
        let pose = *world.get::<Transform>(id).unwrap();
        for close in [Action::Cancel, Action::Apply] {
            hotkey(&mut app);
            press(&mut app, Action::Tab(Category::Camera));
            for (speed, value) in [
                (CameraSpeed::Orbit, 70_f32),
                (CameraSpeed::Walk, 140.),
                (CameraSpeed::Shift, 1.75),
            ] {
                let source = find(&mut app, SliderField::Speed(speed));
                app.world_mut().trigger(ValueChange {
                    source,
                    value,
                    is_final: true,
                });
                app.update();
            }
            press(&mut app, Action::Reset(Field::Speed(CameraSpeed::Orbit)));
            press(&mut app, Action::ToggleInvertDrag);
            press(&mut app, close);
            let expected = if close == Action::Cancel {
                CameraTuning::default()
            } else {
                CameraTuning {
                    walk_percent: 140.,
                    shift_multiplier: 1.75,
                    invert_drag_y: true,
                    ..default()
                }
            };
            assert_eq!(
                app.world().resource::<ViewerPreferences>().movement,
                expected
            );
            assert_eq!(load(&path).saved.movement, expected);
            assert_eq!(app.world().get::<Transform>(id), Some(&pose));
        }
        hotkey(&mut app);
        press(&mut app, Action::Tab(Category::Camera));
        press(&mut app, Action::ResetCamera);
        press(&mut app, Action::Apply);
        assert_eq!(load(&path).saved.movement, CameraTuning::default());
    }
}

#[test]
fn interface_previews_and_reset_keep_language_and_hud_visibility_independent() {
    use crate::plugins::viewer::ui::{FrameStats, Status};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let original = "[interface]\nlanguage = 'en-GB' # globe\n";
    fs::write(&path, original).unwrap();
    let stats = |app: &mut App| {
        let world = app.world_mut();
        *world
            .query_filtered::<&Visibility, With<FrameStats>>()
            .single(world)
            .unwrap()
    };
    let opacity = |app: &mut App| {
        let world = app.world_mut();
        world
            .query_filtered::<&BackgroundColor, With<Status>>()
            .single(world)
            .unwrap()
            .0
            .alpha()
    };
    let mut app = viewer(load(&path), false);
    for close in [Action::Cancel, Action::Apply] {
        hotkey(&mut app);
        press(&mut app, Action::Tab(Category::Interface));
        for (slider, value) in [
            (InterfaceSlider::Opacity, 100_f32),
            (InterfaceSlider::Help, 1.),
            (InterfaceSlider::Notice, 10.),
        ] {
            let source = find(&mut app, SliderField::Interface(slider));
            app.world_mut().trigger(ValueChange {
                source,
                value,
                is_final: true,
            });
            app.update();
        }
        press(&mut app, Action::ToggleStatistics);
        assert_eq!(stats(&mut app), Visibility::Hidden);
        assert!((opacity(&mut app) - 1.).abs() < 0.001);
        advance(&mut app, 1251);
        let world = app.world_mut();
        let samples = world
            .query_filtered::<&TextColor, With<widgets::TimingSample>>()
            .iter(world)
            .map(|colour| colour.0.alpha())
            .collect::<Vec<_>>();
        assert_eq!(samples.len(), 2);
        assert!(samples.contains(&0.) && samples.contains(&1.));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        press(&mut app, close);
        if close == Action::Cancel {
            assert_eq!(stats(&mut app), Visibility::Inherited);
            assert!((opacity(&mut app) - 0.6).abs() < 0.001);
            assert_eq!(*app.world().resource::<Feedback>(), Feedback::default());
        }
    }
    let mut app = viewer(load(&path), false);
    assert_eq!(
        *app.world().resource::<Feedback>(),
        Feedback {
            panel_opacity_percent: 100.,
            help_seconds: 1.,
            notice_seconds: 10.,
            show_statistics: false,
        }
    );
    assert_eq!(stats(&mut app), Visibility::Hidden);
    type_key(&mut app, KeyCode::KeyH, "h");
    hotkey(&mut app);
    press(&mut app, Action::Tab(Category::Interface));
    press(&mut app, Action::ResetInterface);
    assert_eq!(stats(&mut app), Visibility::Hidden);
    press(&mut app, Action::Cancel);
    assert!(!app.world().resource::<AnimationViewer>().show_ui);
    type_key(&mut app, KeyCode::KeyH, "h");
    assert_eq!(stats(&mut app), Visibility::Hidden);
    hotkey(&mut app);
    press(&mut app, Action::Tab(Category::Interface));
    press(&mut app, Action::ResetInterface);
    press(&mut app, Action::Apply);
    assert_eq!(stats(&mut app), Visibility::Inherited);
    assert_eq!(load(&path).saved.feedback, Feedback::default());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn appearance_previews_cancel_and_save_with_pending_inspection() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    for grid in [false, true] {
        fs::write(
            &path,
            "[outlines.standard]\nminimum_width = 1.25 # pinned\n",
        )
        .unwrap();
        let mut app = viewer(load(&path), false);
        if grid {
            app.insert_resource(ViewerMode::StressTest);
        }
        advance(&mut app, 0);
        let before = *app.world().resource::<VoxelOutlineSettings>();
        let clear = app.world().resource::<ClearColor>().0;
        assert_eq!(before.minimum_width.to_bits(), 1.25f32.to_bits());
        for close in [Action::Cancel, Action::Apply] {
            if close == Action::Apply {
                type_key(&mut app, KeyCode::KeyC, "c");
                type_key(&mut app, KeyCode::KeyG, "g");
            }
            hotkey(&mut app);
            press(&mut app, Action::Tab(Category::Appearance));
            let world = app.world_mut();
            let limits = world
                .query_filtered::<&Node, With<widgets::StandardLimits>>()
                .single(world)
                .unwrap();
            assert_eq!(limits.display, Display::None);
            for (field, value) in [
                (SliderField::Channel(Swatch::Ink, 0), 255_f32),
                (SliderField::Channel(Swatch::Background, 1), 192.),
                (SliderField::Width(OutlineSlider::Thickness), 149.),
            ] {
                let source = find(&mut app, field);
                app.world_mut().trigger(ValueChange {
                    source,
                    value,
                    is_final: true,
                });
                app.update();
            }
            // A draft can retain a Standard edit while the renderer has
            // fallen back to Classic. Apply it alongside pending C and G.
            app.world_mut().write_message(Action::Adjust(
                SliderField::Width(OutlineSlider::Maximum),
                3.24,
            ));
            press(&mut app, Action::ToggleOutlines);
            let expected = app.world().resource::<Draft>().values().appearance;
            assert!(!expected.enabled);
            assert_eq!(expected.ink, [255, 0, 0]);
            assert_eq!(expected.background.unwrap()[1], 192);
            assert_eq!(expected.thickness_percent.to_bits(), 150f32.to_bits());
            assert_eq!(expected.maximum_width.to_bits(), 3.25f32.to_bits());
            assert_eq!(
                *app.world().resource::<VoxelOutlineSettings>(),
                expected.outlines()
            );
            assert_eq!(app.world().resource::<ClearColor>().0, expected.clear());
            press(&mut app, close);
            if close == Action::Cancel {
                assert_eq!(*app.world().resource::<VoxelOutlineSettings>(), before);
                assert_eq!(app.world().resource::<ClearColor>().0, clear);
                assert_eq!(load(&path).saved.appearance.outlines(), before);
            } else {
                let saved = load(&path).saved;
                assert_eq!(saved.appearance, expected);
                assert!(saved.inspection.bone_colours && saved.inspection.show_skeleton);
                assert!(
                    fs::read_to_string(&path)
                        .unwrap()
                        .contains("minimum_width = 1.25 # pinned")
                );
            }
        }
        let mut restarted = viewer(load(&path), false);
        assert!(!restarted.world().resource::<VoxelOutlineSettings>().enabled);
        hotkey(&mut restarted);
        press(&mut restarted, Action::Tab(Category::Appearance));
        press(&mut restarted, Action::ResetAppearance);
        press(&mut restarted, Action::Apply);
        assert_eq!(load(&path).saved.appearance, Appearance::default());
        assert!(load(&path).saved.inspection.bone_colours);
    }
}

#[test]
fn playback_apply_leaves_the_finished_clip_intact_and_restores_defaults_on_launch() {
    use bevy_rwr_assets::VoxelAnimationAsset;
    use bevy_voxel_anim::{LoopMode, components::AnimationSet};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    let world = app.world_mut();
    let (id, set) = world
        .query::<(Entity, &AnimationSet)>()
        .single(world)
        .unwrap();
    let handle = set.0.clone();
    let end = {
        let mut assets = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let clip = &mut assets.get_mut(&handle).unwrap().clips[0];
        clip.looped = false;
        clip.end_time
    };
    let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
    player.time = end;
    player.playing = false;
    let clip = player.clip_name.clone();
    for close in [Action::Cancel, Action::Apply] {
        hotkey(&mut app);
        press(&mut app, Action::Tab(Category::Playback));
        for (slider, value) in [
            (PlaybackSlider::Speed, 125_f32),
            (PlaybackSlider::Transition, 0.),
        ] {
            let source = find(&mut app, SliderField::Playback(slider));
            app.world_mut().trigger(ValueChange {
                source,
                value,
                is_final: true,
            });
            app.update();
        }
        press(&mut app, Action::ToggleLooping);
        press(&mut app, Action::ToggleStartPaused);
        assert!(!path.exists());
        assert_eq!(app.world().get::<AnimationPlayer>(id).unwrap().speed, 1.);
        press(&mut app, close);
        let player = app.world().get::<AnimationPlayer>(id).unwrap();
        assert_eq!(player.clip_name, clip);
        assert_eq!(player.time, end);
        assert!(!player.playing);
        assert!(!app.world().resource::<LoopMode>().0);
    }
    assert_eq!(app.world().get::<AnimationPlayer>(id).unwrap().speed, 1.25);
    type_key(&mut app, KeyCode::Space, "");
    let player = app.world().get::<AnimationPlayer>(id).unwrap();
    assert!(player.playing && player.time < end);
    let text = fs::read_to_string(&path).unwrap();
    // Only the schema and four Playback keys should be active in the template.
    let keys: Vec<_> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('=').map(|(key, _)| key.trim()))
        .collect();
    assert_eq!(
        keys,
        [
            "schema_version",
            "speed_percent",
            "transition_seconds",
            "looping",
            "start_paused"
        ]
    );
    let loaded = load(&path);
    assert_eq!(
        loaded.saved.playback,
        Playback {
            speed_percent: 125.,
            transition_seconds: 0.,
            looping: true,
            start_paused: true,
        }
    );
    let mut app = viewer(loaded, false);
    let world = app.world_mut();
    assert!(world.resource::<LoopMode>().0);
    let player = world.query::<&AnimationPlayer>().single(world).unwrap();
    assert!(!player.playing);
    assert_eq!(player.speed, 1.25);
    type_key(&mut app, KeyCode::KeyL, "l");
    assert!(!app.world().resource::<LoopMode>().0);
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    hotkey(&mut app);
    press(&mut app, Action::Tab(Category::Playback));
    press(&mut app, Action::ResetPlayback);
    press(&mut app, Action::Apply);
    assert_eq!(load(&path).saved.playback, Playback::default());
}

#[test]
fn keyboard_and_button_tabs_keep_focus_and_section_edits() {
    let root = tempfile::tempdir().unwrap();
    let mut app = viewer(load(&root.path().join("settings.toml")), false);
    hotkey(&mut app);
    press(&mut app, Action::CycleGraphics);
    let camera = find(&mut app, Action::Tab(Category::Camera));
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(camera, FocusCause::Auto);
    type_key(&mut app, KeyCode::Enter, "");
    assert!(app.world().resource::<Draft>().category == Category::Camera);
    let slider = find(&mut app, SliderField::Distance(Distance::Opaque));
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(slider, FocusCause::Auto);
    type_key(&mut app, KeyCode::ArrowLeft, "");
    press(&mut app, Action::Tab(Category::Display));
    assert_eq!(
        app.world().resource::<Draft>().edits.graphics,
        Edit::Set(GraphicsProfile::Low)
    );
    press(&mut app, Action::ResetDisplay);
    press(&mut app, Action::Tab(Category::Camera));
    assert_eq!(focus(&app), Some(slider));
    let draft = app.world().resource::<Draft>();
    assert_eq!(draft.edits.graphics, Edit::Reset);
    assert_eq!(draft.values().fade_range.distances(), [15., 29.5]);
}

#[test]
fn failures_preserve_the_draft_and_external_changes_block_retries() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let mut app = viewer(load(&path), false);
    hotkey(&mut app);
    press(&mut app, Action::ToggleSync);
    let lock = fs::File::create(path.with_added_extension("lock")).unwrap();
    lock.lock().unwrap();
    press(&mut app, Action::Apply);
    assert!(app.world().resource::<Draft>().problem == Some(Problem::Write));
    assert!(!disabled(&mut app));
    drop(lock);
    press(&mut app, Action::Apply);
    assert!(!load(&path).saved.vsync);
    hotkey(&mut app);
    press(&mut app, Action::ToggleSync);
    fs::write(&path, "# external edit").unwrap();
    press(&mut app, Action::Apply);
    assert!(app.world().resource::<Draft>().problem == Some(Problem::Changed));
    assert!(disabled(&mut app));
    press(&mut app, Action::Apply);
    press(&mut app, Action::Cancel);
    assert_eq!(fs::read_to_string(&path).unwrap(), "# external edit");
}

#[test]
fn disabled_and_invalid_sources_never_allow_apply() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    fs::write(&path, "[").unwrap();
    for settings in [ViewerSettings::load(false, || None).unwrap(), load(&path)] {
        let mut app = viewer(settings, false);
        type_key(&mut app, KeyCode::KeyC, "c");
        advance(&mut app, 1001);
        hotkey(&mut app);
        assert!(disabled(&mut app));
        press(&mut app, Action::ToggleSync);
        press(&mut app, Action::Apply);
        assert!(app.world().contains_resource::<Draft>());
        press(&mut app, Action::Cancel);
        app.world_mut().write_message(AppExit::Success);
        app.update();
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "[");
}
