//! Exercise the desktop schedule without winit, a device or a render world.
use super::{
    input::{self, Control, Dialog},
    language::{self, Controls, Languages, Locale},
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
    ui_widgets::{Activate, ButtonPlugin},
    window::PrimaryWindow,
};
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use pause_host::{PausePlugin, Playback};
use std::time::{Duration, Instant};

fn host() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy::scene::ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        InputDispatchPlugin,
        ButtonPlugin,
        EnhancedInputPlugin,
        PausePlugin,
        language::install,
        input::install,
        ui::install,
    ))
    .init_asset::<Font>();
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
        logical_key: if code == KeyCode::Space {
            Key::Space
        } else {
            Key::Escape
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
    for control in [Control::Pause, Control::Open, Control::Choose(Locale::EnXa)] {
        let entity = find(&mut app, control);
        app.world_mut().trigger(Activate { entity });
        app.update();
    }
    until(&mut app, |world| {
        world.resource::<Languages>().locale() == Locale::EnXa
    });
    app.update();
    assert!(paused(&app));
    assert_eq!(find(&mut app, Control::Pause), pause);
    assert!(shows(&mut app, "[ Resume rotation ]"));
    assert!(shows(&mut app, "[ Space ]"));
    assert_eq!(
        app.world().get::<AccessibilityNode>(pause).unwrap().label(),
        Some("[ Resume rotation ]")
    );
}
