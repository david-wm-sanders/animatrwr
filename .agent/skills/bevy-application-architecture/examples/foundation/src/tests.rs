//! Exercise the desktop schedule without winit, a device or a render world.
use super::{
    input::{self, Control, Dialog, SpeedSlider},
    language::{self, Controls, Languages, Locale},
    settings::Settings,
    ui,
};
use bevy::{
    a11y::AccessibilityNode,
    input::{
        ButtonState, InputPlugin,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputDispatchPlugin, InputFocus, InputFocusPlugin},
    prelude::*,
    ui_widgets::{Activate, ButtonPlugin, SliderPlugin, SliderValue, ValueChange},
    window::PrimaryWindow,
};
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use pause_host::{PausePlugin, Playback};
use std::time::{Duration, Instant};

fn host() -> App {
    let dir = tempfile::tempdir().unwrap();
    let mut app = host_at(dir.path().join("settings.toml"));
    app.insert_non_send(dir);
    app
}

fn host_at(path: std::path::PathBuf) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy::scene::ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        InputDispatchPlugin,
        ButtonPlugin,
        SliderPlugin,
        EnhancedInputPlugin,
        PausePlugin,
        language::install,
        input::install,
        ui::install,
    ))
    .init_asset::<Font>()
    .insert_resource(Settings::load(path, None));
    app.world_mut().spawn((
        PrimaryWindow,
        Window {
            focused: true,
            ..default()
        },
    ));
    app.finish();
    app.cleanup();
    until(&mut app, |world| world.contains_resource::<Controls>());
    app.update();
    app
}

fn until(app: &mut App, ready: impl Fn(&World) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready(app.world()) {
        app.update();
        assert!(Instant::now() < deadline);
    }
}

fn find(app: &mut App, control: Control) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &Control)>()
        .iter(world)
        .find(|(_, value)| **value == control)
        .unwrap()
        .0
}

fn focus(app: &mut App, entity: Entity) {
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(entity, FocusCause::Auto);
}

fn key(app: &mut App, code: KeyCode, state: ButtonState, repeat: bool) {
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    world.write_message(KeyboardInput {
        key_code: code,
        logical_key: match code {
            KeyCode::Space => Key::Space,
            KeyCode::ArrowRight => Key::ArrowRight,
            KeyCode::Escape => Key::Escape,
            _ => panic!("unsupported test key"),
        },
        state,
        text: None,
        repeat,
        window,
    });
    app.update();
}

fn paused(app: &App) -> bool {
    app.world().resource::<Playback>().paused()
}

fn shows(app: &mut App, expected: &str) -> bool {
    let world = app.world_mut();
    world
        .query::<&Text>()
        .iter(world)
        .any(|label| label.0.contains(expected))
}

#[test]
fn shortcut_hold_release_and_focused_activation() {
    use ButtonState::*;
    let mut app = host();
    let button = find(&mut app, Control::Pause);
    key(&mut app, KeyCode::Space, Pressed, false);
    assert!(paused(&app));
    assert_eq!(
        app.world()
            .get::<AccessibilityNode>(button)
            .unwrap()
            .label(),
        Some("Resume")
    );
    app.update(); // held
    assert!(paused(&app));
    key(&mut app, KeyCode::Space, Pressed, true);
    assert!(paused(&app));
    key(&mut app, KeyCode::Space, Released, false);
    assert!(paused(&app));
    focus(&mut app, button);
    key(&mut app, KeyCode::Space, Pressed, false);
    assert!(!paused(&app));
    assert!(shows(&mut app, "Stop the cube rotating"));
    app.update();
    assert!(!paused(&app));
}

#[test]
fn lost_focus_drops_the_key_and_virtual_edge() {
    let mut app = host();
    let pause = find(&mut app, Control::Pause);
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    world.get_mut::<Window>(window).unwrap().focused = false;
    world.trigger(Activate { entity: pause });
    key(&mut app, KeyCode::Space, ButtonState::Pressed, false);
    assert!(!paused(&app));
    app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
    app.update();
    assert!(!paused(&app));
}

#[test]
fn opening_and_closing_own_the_frame() {
    use ButtonState::*;
    let mut app = host();
    let pause = find(&mut app, Control::Pause);
    let open = find(&mut app, Control::Open);
    let close = find(&mut app, Control::Close);
    focus(&mut app, open);
    app.world_mut().trigger(Activate { entity: pause });
    key(&mut app, KeyCode::Space, Pressed, false);
    assert!(app.world().resource::<Dialog>().open);
    assert!(!paused(&app));
    assert!(
        app.world()
            .get::<bevy::ui::InteractionDisabled>(pause)
            .is_some()
    );
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(close));
    key(&mut app, KeyCode::Space, Released, false);
    app.world_mut().trigger(Activate { entity: pause });
    key(&mut app, KeyCode::Space, Pressed, false);
    assert!(!app.world().resource::<Dialog>().open);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(open));
    assert!(!paused(&app));
    key(&mut app, KeyCode::Space, Released, false);
    key(&mut app, KeyCode::Space, Pressed, false);
    assert!(app.world().resource::<Dialog>().open);
    key(&mut app, KeyCode::Escape, Pressed, false);
    assert!(!app.world().resource::<Dialog>().open);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(open));
    app.update();
    assert!(!paused(&app));
}

#[test]
fn live_translation_preserves_the_paused_widget() {
    let mut app = host();
    let pause = find(&mut app, Control::Pause);
    let c = app.world().resource::<Controls>();
    for (count, expected) in [(0, "0 cubes"), (1, "1 cube"), (3, "3 cubes")] {
        assert_eq!(
            c.msg_playback_cubes(count)
                .replace(['\u{2068}', '\u{2069}'], ""),
            expected
        );
    }
    press(&mut app, Control::Pause);
    press(&mut app, Control::Open);
    adjust(&mut app, 130.0);
    press(&mut app, Control::Choose(Locale::EnXa));
    until(&mut app, |world| {
        world.resource::<Languages>().locale() == Locale::EnXa
    });
    app.update();
    assert!(paused(&app));
    assert_eq!(app.world().resource::<Settings>().speed().degrees(), 130);
    assert_eq!(find(&mut app, Control::Pause), pause);
    assert!(shows(&mut app, "[ Resume rotation ]"));
    assert!(shows(&mut app, "[ Space ]"));
    assert_eq!(
        app.world().get::<AccessibilityNode>(pause).unwrap().label(),
        Some("[ Resume rotation ]")
    );
}

fn press(app: &mut App, control: Control) {
    let entity = find(app, control);
    app.world_mut().trigger(Activate { entity });
    app.update();
}

fn slider(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<SpeedSlider>>()
        .single(world)
        .unwrap()
}

fn adjust(app: &mut App, value: f32) {
    let source = slider(app);
    app.world_mut().trigger(ValueChange {
        source,
        value,
        is_final: true,
    });
    app.update();
}

#[test]
fn preview_cancel_apply_and_reset_survive_the_right_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let mut app = host_at(path.clone());
    press(&mut app, Control::Open);
    let speed = slider(&mut app);
    focus(&mut app, speed);
    key(&mut app, KeyCode::ArrowRight, ButtonState::Pressed, false);
    assert_eq!(
        app.world().get::<SliderValue>(speed),
        Some(&SliderValue(61.0))
    );
    adjust(&mut app, 90.0);
    assert_eq!(app.world().resource::<Settings>().speed().degrees(), 90);
    let apply = find(&mut app, Control::Apply);
    app.world_mut().trigger(Activate { entity: apply });
    key(&mut app, KeyCode::Escape, ButtonState::Pressed, false);
    assert_eq!(
        app.world().get::<SliderValue>(speed),
        Some(&SliderValue(60.0))
    );
    assert!(!path.exists());
    press(&mut app, Control::Open);
    adjust(&mut app, 90.0);
    press(&mut app, Control::Apply);
    assert!(!app.world().resource::<Dialog>().open);
    drop(app);
    let mut reopened = host_at(path.clone());
    assert_eq!(
        reopened.world().resource::<Settings>().speed().degrees(),
        90
    );
    press(&mut reopened, Control::Open);
    press(&mut reopened, Control::Reset);
    press(&mut reopened, Control::Apply);
    assert_eq!(Settings::load(path, None).speed().degrees(), 60);
}

#[test]
fn cancel_restores_the_rate_without_rewinding_the_cube() {
    let mut app = host();
    press(&mut app, Control::Open);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_millis(100),
    ))
    .add_systems(Update, super::rotate.after(pause_host::PauseSet::Apply));
    let cube = app
        .world_mut()
        .spawn((super::Rotor, Transform::default()))
        .id();
    let angle = |app: &App| {
        app.world()
            .get::<Transform>(cube)
            .unwrap()
            .rotation
            .to_euler(EulerRot::YXZ)
            .0
            .to_degrees()
    };
    adjust(&mut app, 90.0);
    assert!((angle(&app) - 9.0).abs() < 0.001);
    press(&mut app, Control::Close);
    assert!((angle(&app) - 15.0).abs() < 0.001);
    press(&mut app, Control::Pause);
    assert!((angle(&app) - 15.0).abs() < 0.001);
}

#[test]
fn unfocused_slider_changes_are_discarded() {
    let mut app = host();
    press(&mut app, Control::Open);
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    world.get_mut::<Window>(window).unwrap().focused = false;
    adjust(&mut app, 180.0);
    app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
    app.update();
    assert_eq!(app.world().resource::<Settings>().speed().degrees(), 60);
}

#[test]
fn an_external_change_keeps_the_dialog_and_translates_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let mut app = host_at(path.clone());
    press(&mut app, Control::Open);
    adjust(&mut app, 120.0);
    std::fs::write(&path, "rotation_speed = 40").unwrap();
    press(&mut app, Control::Apply);
    assert!(app.world().resource::<Dialog>().open);
    assert!(shows(&mut app, "Settings changed outside the app."));
    press(&mut app, Control::Choose(Locale::EnXa));
    until(&mut app, |w| {
        w.resource::<Languages>().locale() == Locale::EnXa
    });
    app.update();
    assert!(shows(
        &mut app,
        "[ Settings changed outside the application."
    ));
    assert_eq!(app.world().resource::<Settings>().speed().degrees(), 120);
    press(&mut app, Control::Close);
    assert_eq!(app.world().resource::<Settings>().speed().degrees(), 60);
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "rotation_speed = 40"
    );
}
