//! Gather edges in PreUpdate, settle modal ownership in Update, then commit.
use super::language::{Languages, Locale, Switch};
use super::settings::Settings;
use bevy::{
    input_focus::{FocusCause, InputFocus, InputFocusSystems},
    picking::PickingSystems,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, ValueChange},
    window::PrimaryWindow,
};
use bevy_enhanced_input::prelude::*;
use pause_host::{PauseSet, TogglePause};
use simulation::Speed;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    Pause,
    Open,
    Choose(Locale),
    Reset,
    Apply,
    Close,
}

#[derive(Component, Default, Clone)]
pub(super) struct SpeedSlider;

#[derive(Resource, Default)]
pub(super) struct Dialog {
    pub open: bool,
    restore: Option<Entity>,
}

#[derive(Component, Clone, Default)]
struct Play;
#[derive(Component, Clone, Default)]
struct Modal;

#[derive(InputAction)]
#[action_output(bool)]
struct Pause;
#[derive(InputAction)]
#[action_output(bool)]
struct Dismiss;

#[derive(Resource)]
struct ButtonInputId(CustomInput);

#[derive(Resource, Default)]
struct Frame {
    button: bool,
    menu: Option<Control>,
    adjustment: Option<Speed>,
    pause: bool,
}

pub(super) fn install(app: &mut App) {
    app.add_input_context::<Play>()
        .add_input_context::<Modal>()
        .init_resource::<Dialog>()
        .init_resource::<Frame>()
        .add_observer(activate)
        .add_observer(adjust)
        .add_systems(Startup, controller)
        .add_systems(
            PreUpdate,
            stage
                .after(PickingSystems::Last)
                .after(InputFocusSystems::Dispatch)
                .before(EnhancedInputSystems::Update),
        )
        .add_systems(PreUpdate, collect.after(EnhancedInputSystems::Apply))
        .add_systems(Update, (menu, commit).chain().before(PauseSet::Apply));
}

fn controller(mut commands: Commands, mut inputs: ResMut<CustomInputs>) {
    let button = inputs.register_input();
    commands.insert_resource(ButtonInputId(button));
    commands.spawn_scene(bsn! {
        Play
        Actions<Play> [
            Action::<Pause>::new()
            Bindings [
                Binding(KeyCode::Space)
                --
                Binding(Binding::Custom(button))
            ]
        ]
        Modal
        ContextActivity::<Modal>::new(false)
        Actions<Modal> [
            Action::<Dismiss>::new()
            Bindings [ Binding(KeyCode::Escape) ]
        ]
    });
}

fn activate(
    event: On<Activate>,
    buttons: Query<&Control, Without<InteractionDisabled>>,
    dialog: Res<Dialog>,
    mut frame: ResMut<Frame>,
) {
    let Ok(&control) = buttons.get(event.entity) else {
        return;
    };
    match (dialog.open, control) {
        (false, Control::Pause) => frame.button = true,
        (true, Control::Close) => frame.menu = Some(Control::Close),
        (false, Control::Open) | (true, Control::Choose(_) | Control::Apply | Control::Reset)
            if frame.menu != Some(Control::Close) =>
        {
            frame.menu = Some(control)
        }
        _ => {}
    }
}

fn adjust(
    event: On<ValueChange<f32>>,
    sliders: Query<(), With<SpeedSlider>>,
    dialog: Res<Dialog>,
    mut frame: ResMut<Frame>,
) {
    if dialog.open && sliders.contains(event.source) {
        frame.adjustment = Speed::new(event.value.into());
    }
}

fn stage(
    mut commands: Commands,
    controller: Single<(Entity, &ContextActivity<Play>, &ContextActivity<Modal>)>,
    window: Single<&Window, With<PrimaryWindow>>,
    dialog: Res<Dialog>,
    mut frame: ResMut<Frame>,
    mut inputs: ResMut<CustomInputs>,
    id: Res<ButtonInputId>,
) {
    let (entity, play, modal) = *controller;
    let active = window.focused && !dialog.open;
    let editing = window.focused && dialog.open;
    if **play != active || **modal != editing {
        commands.entity(entity).insert((
            ContextActivity::<Play>::new(active),
            ContextActivity::<Modal>::new(editing),
        ));
    }
    if !window.focused {
        frame.menu = None;
        frame.adjustment = None;
    }
    if std::mem::take(&mut frame.button) && active {
        inputs.insert(id.0, true.into());
    }
}

fn collect(
    pause: Single<&TriggerState, With<Action<Pause>>>,
    dismiss: Single<&TriggerState, With<Action<Dismiss>>>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    focus: Res<InputFocus>,
    keys: Res<ButtonInput<KeyCode>>,
    (mut inputs, id): (ResMut<CustomInputs>, Res<ButtonInputId>),
    mut frame: ResMut<Frame>,
) {
    // Focused widgets already received Space. Only their Activate can request pause.
    let shortcut =
        focus.get().is_none_or(|target| target == window.0) && keys.just_pressed(KeyCode::Space);
    let clicked = inputs.remove(&id.0).is_some();
    frame.pause = window.1.focused && **pause == TriggerState::Fired && (clicked || shortcut);
    if window.1.focused && **dismiss == TriggerState::Fired && keys.just_pressed(KeyCode::Escape) {
        frame.menu = Some(Control::Close);
    }
}

fn menu(
    mut frame: ResMut<Frame>,
    mut dialog: ResMut<Dialog>,
    mut focus: ResMut<InputFocus>,
    controls: Query<(Entity, &Control)>,
    entities: Query<()>,
    (mut languages, mut change): (ResMut<Languages>, ResMut<Switch>),
    mut settings: ResMut<Settings>,
) {
    if let Some(speed) = frame.adjustment.take() {
        settings.preview(speed);
    }
    match (dialog.open, frame.menu.take()) {
        (false, Some(Control::Open)) => {
            let Some((close, _)) = controls.iter().find(|(_, c)| **c == Control::Close) else {
                return;
            };
            dialog.restore = focus.get();
            dialog.open = true;
            focus.set(close, FocusCause::Auto);
        }
        (true, Some(Control::Reset)) => settings.reset(),
        (true, Some(action @ (Control::Close | Control::Apply))) => {
            if action == Control::Close {
                settings.cancel();
            } else if !settings.apply() {
                return;
            }
            dialog.open = false;
            if let Some(prior) = dialog.restore.take().filter(|e| entities.contains(*e)) {
                focus.set(prior, FocusCause::Auto);
            } else {
                focus.clear();
            }
        }
        (true, Some(Control::Choose(target))) => change.request(target, &mut languages),
        _ => {}
    }
}

fn commit(mut frame: ResMut<Frame>, dialog: Res<Dialog>, mut requests: MessageWriter<TogglePause>) {
    // A dialog that opens or closes this frame owns the entire gesture.
    if std::mem::take(&mut frame.pause) && !dialog.open && !dialog.is_changed() {
        requests.write(TogglePause);
    }
}
