//! Enhanced Input owns the modal bindings. Preserve the order and repeat count
//! of key presses within one frame, which a sampled bool alone cannot express.
use bevy::{input::keyboard::KeyboardInput, prelude::*};
use bevy_enhanced_input::prelude::*;

#[derive(Component, Clone, Default)]
pub(super) struct Picker;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(in crate::plugins::viewer) enum Command {
    Cycle,
    Up,
    Down,
    Confirm,
    Cancel,
    First,
    Last,
    PageUp,
    PageDown,
}

#[derive(InputAction)]
#[action_output(bool)]
struct Navigate;

#[derive(InputAction)]
#[action_output(Vec2)]
pub(super) struct Scroll;

#[derive(Component, Clone, Copy)]
pub(super) struct Shortcut(KeyCode);

fn binding(command: Command, key: KeyCode) -> impl Scene {
    let shortcut = Shortcut(key);
    bsn! {
        Action::<Navigate>::new()
        command
        shortcut
        Bindings [ Binding(key) ]
    }
}

pub(super) fn bindings() -> impl Scene {
    bsn! {
        Picker
        ContextPriority::<Picker>::new(7)
        Actions<Picker> [
            @binding(Command::Cycle,KeyCode::Tab)
            --
            @binding(Command::Up,KeyCode::ArrowUp)
            --
            @binding(Command::Down,KeyCode::ArrowDown)
            --
            @binding(Command::First,KeyCode::Home)
            --
            @binding(Command::Last,KeyCode::End)
            --
            @binding(Command::PageUp,KeyCode::PageUp)
            --
            @binding(Command::PageDown,KeyCode::PageDown)
            --
            @binding(Command::Confirm,KeyCode::Enter)
            --
            @binding(Command::Confirm,KeyCode::NumpadEnter)
            --
            @binding(Command::Cancel,KeyCode::Escape)
            --
            Action::<Scroll>::new() Bindings [ Binding(Binding::mouse_wheel()) ]
        ]
    }
}

#[derive(Resource, Default)]
pub(in crate::plugins::viewer) struct PickerInput {
    pub active: bool,
    pub backwards: bool,
    pub commands: Vec<Command>,
    /// Enhanced Input converts both line and pixel events to fractional lines.
    pub wheel: f32,
}

pub(super) fn collect(
    activity: Single<&ContextActivity<Picker>>,
    actions: Query<(&Shortcut, &Command, &TriggerState)>,
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Single<&Action<Scroll>>,
    mut picker: ResMut<PickerInput>,
) {
    picker.commands.clear();
    picker.wheel = 0.;
    picker.active = ***activity;
    if !picker.active {
        events.clear();
        return;
    }
    picker.backwards = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    picker.wheel = scroll.y;
    for event in events.read().filter(|ev| ev.state.is_pressed()) {
        if let Some((_, &command, _)) = actions
            .iter()
            .find(|(key, _, state)| key.0 == event.key_code && **state == TriggerState::Fired)
            && (!event.repeat
                || matches!(
                    command,
                    Command::Up | Command::Down | Command::PageUp | Command::PageDown
                ))
        {
            picker.commands.push(command);
        }
    }
}
