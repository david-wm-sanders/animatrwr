//! Merge continuous camera bindings with elapsed-time widget gestures.
use super::{CameraInput, Control, Frame, TAP_SECONDS, VirtualInputs};
use crate::plugins::viewer::{AnimationViewer, ViewerMode, ui::ToolPanel};
use bevy::{picking::hover::Hovered, prelude::*, ui::Pressed};
use bevy_enhanced_input::prelude::*;

macro_rules! axes {
    ($output:ty, $($name:ident),*) => {$(
        #[derive(InputAction)]
        #[action_output($output)]
        struct $name;
    )*};
}
axes!(f32, Left, Right, Up, Down, Forward, Backward);
axes!(Vec2, Delta, Wheel);
axes!(bool, Drag, Fast, Reverse);

const DIRECTIONS: [Control; 6] = [
    Control::Left,
    Control::Right,
    Control::Up,
    Control::Down,
    Control::Forward,
    Control::Backward,
];

fn axis<A: InputAction<Output = f32>>(id: Control, input: CustomInput) -> impl Scene {
    let key = id.keys()[0];
    bsn! {
        Action::<A>::new()
        ActionSettings { require_reset:true, accumulation:Accumulation::MaxAbs }
        Bindings [ Binding(key) -- Binding(Binding::Custom(input)) ]
    }
}

pub(super) fn bindings<F: FnMut(Control) -> CustomInput>(bind: &mut F) -> impl Scene + use<F> {
    let [left, right, up, down, forward, backward] = DIRECTIONS.map(&mut *bind);
    let fast = bind(Control::Fast);
    let shift = Control::Fast.keys()[0];
    bsn! {
        CameraInput
        Actions<CameraInput> [
            @axis::<Left>(Control::Left,left)
            --
            @axis::<Right>(Control::Right,right)
            --
            @axis::<Up>(Control::Up,up)
            --
            @axis::<Down>(Control::Down,down)
            --
            @axis::<Forward>(Control::Forward,forward)
            --
            @axis::<Backward>(Control::Backward,backward)
            --
            Action::<Drag>::new() ActionSettings {require_reset:true} Bindings [ Binding(MouseButton::Right) ]
            --
            Action::<Delta>::new() Bindings [ Binding(Binding::mouse_motion()) ]
            --
            Action::<Wheel>::new() Bindings [ Binding(Binding::mouse_wheel()) ]
            --
            Action::<Fast>::new() Bindings [ Binding(shift) -- Binding(Binding::Custom(fast)) ]
            --
            Action::<Reverse>::new() Bindings [ Binding(KeyCode::ControlLeft) ]
        ]
    }
}

// Activate arrives on release, so only add the untravelled part of left tap.
// Cancellation never generates Activate.
pub(super) fn stage_motion(
    time: Res<Time>,
    activity: Single<&ContextActivity<CameraInput>>,
    viewer: Res<AnimationViewer>,
    buttons: Query<(&Control, Has<Pressed>, &Hovered)>,
    bindings: Res<VirtualInputs>,
    mut inputs: ResMut<CustomInputs>,
    mut held: Local<[f32; 6]>,
) {
    if !***activity || !viewer.show_ui {
        held.fill(0.);
        return;
    }
    let dt = time.delta_secs();
    let pressed = |id| {
        buttons
            .iter()
            .any(|(&c, press, hover)| c == id && press && hover.0)
    };
    if pressed(Control::Fast) {
        inputs.insert(bindings.0[&Control::Fast], true.into());
    }
    for (elapsed, dir) in held.iter_mut().zip(DIRECTIONS) {
        let id = bindings.0[&dir];
        if inputs.remove(&id).is_some() {
            let remaining = TAP_SECONDS - std::mem::take(elapsed);
            if remaining > 0. && dt > 0. {
                inputs.insert(id, (remaining / dt).into());
            }
        } else if pressed(dir) {
            *elapsed += dt;
            inputs.insert(id, 1.0f32.into());
        } else {
            *elapsed = 0.;
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Axes<'w, 's> {
    left: Single<'w, 's, &'static Action<Left>>,
    right: Single<'w, 's, &'static Action<Right>>,
    up: Single<'w, 's, &'static Action<Up>>,
    down: Single<'w, 's, &'static Action<Down>>,
    forward: Single<'w, 's, &'static Action<Forward>>,
    backward: Single<'w, 's, &'static Action<Backward>>,
    delta: Single<'w, 's, &'static Action<Delta>>,
    wheel: Single<'w, 's, &'static Action<Wheel>>,
    drag: Single<'w, 's, &'static Action<Drag>>,
    fast: Single<'w, 's, &'static Action<Fast>>,
    reverse: Single<'w, 's, &'static Action<Reverse>>,
}

type Surface = Or<(With<ToolPanel>, With<crate::plugins::viewer::ui::Status>)>;
pub(super) fn read_motion(
    time: Res<Time>,
    axes: Axes,
    mode: Res<ViewerMode>,
    mut frame: ResMut<Frame>,
    hover: Query<&Hovered, Surface>,
    keys: Res<ButtonInput<KeyCode>>,
    mut blocked: Local<[bool; 6]>,
) {
    let over_tools = hover.iter().any(|hover| hover.0);
    let active = frame.camera_active();
    let mut values = [
        ***axes.left,
        ***axes.right,
        ***axes.up,
        ***axes.down,
        ***axes.forward,
        ***axes.backward,
    ];
    for ((value, blocked), dir) in values.iter_mut().zip(blocked.iter_mut()).zip(DIRECTIONS) {
        let key = dir.keys()[0];
        *blocked = keys.pressed(key)
            && (*blocked || !active || (mode.is_changed() && !keys.just_pressed(key)));
        if *blocked || !active {
            *value = 0.;
        }
    }
    let [left, right, up, down, forward, backward] = values;
    frame.horizontal = (right - left) * time.delta_secs();
    frame.vertical = (up - down) * time.delta_secs();
    frame.forward = (forward - backward) * time.delta_secs();
    frame.modifiers.fast = active && ***axes.fast;
    frame.modifiers.reverse = active && ***axes.reverse;
    frame.delta = ***axes.delta;
    // Once the camera owns the drag, crossing a panel must not interrupt it.
    frame.drag = active && ***axes.drag && (frame.drag || !over_tools);
    frame.wheel = if active && !over_tools {
        axes.wheel.y
    } else {
        0.
    };
    frame.wheel += f32::from(u8::from(frame.has(Control::Faster)))
        - f32::from(u8::from(frame.has(Control::Slower)));
}
