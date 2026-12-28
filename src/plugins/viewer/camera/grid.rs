//! Grid camera integration in Bevy's pre-fixed-loop slot. Input has already
//! been resolved by Enhanced Input, including wheel unit conversion.
use super::{
    Frame, FreeCamera, FreeCameraState, GRID_WALK_SPEED, ViewerCamera, ViewerPreferences,
    pointer_delta,
};
use crate::plugins::viewer::input::Control;
use bevy::{
    curve::{Interval, SampleAutoCurve},
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

#[derive(Component, Default)]
pub(in crate::plugins::viewer) struct PointerLock {
    toggled: bool,
    pub active: bool,
}

type CameraData<'a> = (
    &'a mut Transform,
    &'a mut FreeCamera,
    &'a mut FreeCameraState,
    &'a mut PointerLock,
);

pub(super) fn drive(
    frame: Res<Frame>,
    time: Res<Time>,
    preferences: Option<Res<ViewerPreferences>>,
    mut cameras: Query<CameraData, With<ViewerCamera>>,
    mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let tuning = preferences.as_deref().map_or_else(default, |p| p.movement);
    for (mut transform, mut config, mut state, mut pointer) in &mut cameras {
        // Applying a new base speed preserves the current wheel multiplier.
        if config.is_added() || preferences.as_ref().is_some_and(DetectChanges::is_changed) {
            config.walk_speed = GRID_WALK_SPEED * (tuning.walk_percent / 100.);
            config.run_speed = config.walk_speed * tuning.shift_multiplier;
        }
        if pointer.is_added() {
            let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
            state.yaw = yaw;
            state.pitch = pitch;
        }
        let active = state.enabled && frame.camera_active();
        pointer.toggled = active && (pointer.toggled ^ frame.has(Control::Capture));
        let grab = active && (pointer.toggled || frame.drag);
        if grab != pointer.active {
            pointer.active = grab;
            for mut cursor in &mut windows {
                cursor.grab_mode = if grab {
                    CursorGrabMode::Locked
                } else {
                    CursorGrabMode::None
                };
                cursor.visible = !grab;
            }
        }
        if !active {
            state.velocity = Vec3::ZERO;
            state.enabled = false;
            continue;
        }
        state.speed_multiplier = (state.speed_multiplier
            * (config.scroll_factor * frame.wheel).exp())
        .clamp(f32::EPSILON, f32::MAX);
        translate(
            &frame,
            &config,
            &mut state,
            &mut transform,
            time.delta_secs(),
        );
        if grab && frame.delta != Vec2::ZERO {
            let delta = pointer_delta(frame.delta, tuning) * (config.sensitivity / 180.);
            let limit = std::f32::consts::FRAC_PI_2;
            state.pitch = (state.pitch - delta.y).clamp(-limit, limit);
            state.yaw -= delta.x;
            transform.rotation = Quat::from_euler(EulerRot::YXZ, state.yaw, state.pitch, 0.);
        }
        snap(&frame, &config, &mut state, &transform);
    }
}

fn translate(
    frame: &Frame,
    config: &FreeCamera,
    state: &mut FreeCameraState,
    transform: &mut Transform,
    dt: f32,
) {
    // Q/E are down/up in the grid. Direction components already contain
    // elapsed seconds. Normalise diagonals without losing a short tap.
    let movement = Vec3::new(frame.horizontal, -frame.vertical, frame.forward);
    let travel = if let Some(direction) = movement.try_normalize() {
        let speed = if frame.modifiers.fast {
            config.run_speed
        } else {
            config.walk_speed
        };
        state.velocity = direction * speed * state.speed_multiplier;
        state.velocity * dt.max(movement.abs().max_element())
    } else {
        state
            .velocity
            .smooth_nudge(&Vec3::ZERO, config.friction.max(0.), dt);
        if state.velocity.length_squared() < 1e-6 {
            state.velocity = Vec3::ZERO;
        }
        state.velocity * dt
    };
    let offset = transform.right() * travel.x + Vec3::Y * travel.y + transform.forward() * travel.z;
    transform.translation += offset;
}

fn snap(frame: &Frame, config: &FreeCamera, state: &mut FreeCameraState, transform: &Transform) {
    let sign = if frame.modifiers.reverse { -1. } else { 1. };
    let (direction, up) = if frame.has(Control::Top) {
        (Vec3::Y * sign, Vec3::Z * sign)
    } else if frame.has(Control::Side) {
        (Vec3::X * sign, Vec3::Y)
    } else if frame.has(Control::Front) {
        (Vec3::NEG_Z * sign, Vec3::Y)
    } else {
        return;
    };
    let target = Transform::default().looking_to(direction, up).rotation;
    let start = transform.rotation;
    let duration = start.angle_between(target) / config.rotation_speed;
    state.rotation_curve = Interval::new(0., duration)
        .ok()
        .and_then(|interval| SampleAutoCurve::new(interval, [start, target]).ok())
        .map(|curve| (0., curve));
}
