//! Single-view surface preview. Its clock is independent of the character's clip.
use super::{
    DemoCharacter, ViewerMode, benchmark::BenchmarkProgress, camera::ViewerCamera,
    catalog::ViewerSelection,
};
use bevy::prelude::*;
use bevy_voxel_anim::{SurfaceFade, VoxelPath, VoxelRenderPreferences, VoxelSurfaceOpacity};
use std::time::Duration;

/// How the viewer applies the current reveal fraction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpacityMode {
    /// Apply the same multiplier to the whole visible surface.
    Uniform,
    /// Move a soft band upwards from the character's boots.
    #[default]
    Sweep,
}

/// Control the single-view preview on Medium compute/direct.
/// Settings alone leave the preview off until a fade or scrub is requested.
#[derive(Message, Clone, Copy, Debug)]
pub enum OpacityAction {
    /// Select a presentation while retaining the current fraction.
    Mode(OpacityMode),
    /// Hold a reveal fraction in 0..=1, independent of the easing curve.
    Scrub(f32),
    /// Reveal from the current position, or from hidden when off.
    FadeIn,
    /// Conceal from the current position, or from fully visible when off.
    FadeOut,
    /// Time for a complete fade in either direction. Ignore zero.
    Duration(Duration),
    /// Acceleration and deceleration time at each end, capped at half the duration.
    Easing(Duration),
    /// Positive sweep width in multiples of the reference height.
    Width(f32),
    /// Non-negative extra travel at each end in local model units.
    Padding(f32),
    /// Remove the effect and restore the default settings.
    Off,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Motion {
    #[default]
    Off,
    Held,
    In,
    Out,
}

// Keep the reference band fixed while the character runs or raises a foot.
const HEIGHT: f32 = 55.0;

#[derive(Resource)]
pub(super) struct Preview {
    // Settings belong to the selected root even before a fade adds a camera component.
    character: Option<Entity>,
    pub mode: OpacityMode,
    pub motion: Motion,
    // Advance in whole clock ticks so a complete fade reaches the exact endpoint.
    elapsed: Duration,
    pub duration: Duration,
    pub easing: Duration,
    pub width: f32,
    pub padding: f32,
}

impl Default for Preview {
    fn default() -> Self {
        let duration = Duration::from_secs(5);
        Self {
            character: None,
            mode: OpacityMode::Sweep,
            motion: Motion::Off,
            elapsed: duration,
            duration,
            easing: Duration::from_millis(250),
            width: 3.0,
            padding: 6.0,
        }
    }
}

impl Preview {
    fn ramp(&self) -> f64 {
        self.easing.div_duration_f64(self.duration).min(0.5)
    }

    // Integrate a linear speed ramp, cruise at constant speed, then mirror
    // the ramp. The area under the speed curve is 1 - ramp.
    fn progress(&self) -> f64 {
        let ramp = self.ramp();
        let phase = self.elapsed.div_duration_f64(self.duration);
        let t = phase.min(1.0 - phase);
        let distance = if t < ramp {
            0.5 * t * t / ramp
        } else {
            t - 0.5 * ramp
        } / (1.0 - ramp);
        if phase < 0.5 {
            distance
        } else {
            1.0 - distance
        }
    }

    // Invert the curve so a slider position is the actual visible fraction.
    // Use the same inverse when changing speed partway through a fade.
    fn seek(&mut self, progress: f64) {
        let ramp = self.ramp();
        let distance = progress.min(1.0 - progress) * (1.0 - ramp);
        let t = if distance < 0.5 * ramp {
            (2.0 * ramp * distance).sqrt()
        } else {
            distance + 0.5 * ramp
        };
        let offset = self.duration.mul_f64(t);
        self.elapsed = if progress < 0.5 {
            offset
        } else {
            self.duration.saturating_sub(offset)
        };
    }

    fn apply(&mut self, action: OpacityAction) {
        match action {
            OpacityAction::Off => *self = Self::default(),
            OpacityAction::Mode(mode) => self.mode = mode,
            OpacityAction::FadeIn => {
                if self.motion == Motion::Off {
                    self.elapsed = Duration::ZERO;
                }
                self.motion = Motion::In;
            }
            OpacityAction::FadeOut => self.motion = Motion::Out,
            OpacityAction::Scrub(value) if value.is_finite() => {
                self.seek(f64::from(value.clamp(0.0, 1.0)));
                self.motion = Motion::Held;
            }
            OpacityAction::Duration(duration) if !duration.is_zero() => {
                let progress = self.progress();
                self.duration = duration;
                self.seek(progress);
            }
            OpacityAction::Easing(easing) => {
                let progress = self.progress();
                self.easing = easing;
                self.seek(progress);
            }
            OpacityAction::Width(width) if width > 0.0 && (width * HEIGHT).is_finite() => {
                self.width = width;
            }
            OpacityAction::Padding(padding) if padding >= 0.0 && padding.is_finite() => {
                self.padding = padding;
            }
            _ => {}
        }
    }

    fn advance(&mut self, delta: Duration) {
        let finished = match self.motion {
            Motion::In => {
                self.elapsed = self.elapsed.saturating_add(delta).min(self.duration);
                self.elapsed == self.duration
            }
            Motion::Out => {
                self.elapsed = self.elapsed.saturating_sub(delta);
                self.elapsed.is_zero()
            }
            Motion::Off | Motion::Held => return,
        };
        if finished {
            self.motion = Motion::Held;
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "The slider and shader take a unit fraction as f32"
    )]
    pub fn fraction(&self) -> f32 {
        self.progress() as f32
    }

    fn fade(&self) -> SurfaceFade {
        let progress = self.fraction();
        match self.mode {
            OpacityMode::Uniform => SurfaceFade::Uniform(progress),
            OpacityMode::Sweep => SurfaceFade::Sweep {
                progress,
                bottom: 0.0,
                top: HEIGHT,
                width: self.width * HEIGHT,
                padding: self.padding,
            },
        }
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct UpdatePreview;

pub(super) fn register(app: &mut App) {
    app.add_message::<OpacityAction>()
        .init_resource::<Preview>()
        .add_systems(
            PostUpdate,
            update
                .in_set(UpdatePreview)
                .run_if(not(resource_exists::<BenchmarkProgress>)),
        );
}

#[derive(bevy::ecs::system::SystemParam)]
struct Subject<'w, 's> {
    mode: Res<'w, ViewerMode>,
    preferences: Res<'w, VoxelRenderPreferences>,
    selection: Res<'w, ViewerSelection>,
    demo: Query<'w, 's, Entity, With<DemoCharacter>>,
}

impl Subject<'_, '_> {
    fn character(&self) -> Option<Entity> {
        if *self.mode != ViewerMode::SingleModel
            || self.preferences.path() != VoxelPath::ComputeDirect
        {
            return None;
        }
        self.selection.character.or_else(|| self.demo.single().ok())
    }
}

fn update(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut actions: MessageReader<OpacityAction>,
    mut preview: ResMut<Preview>,
    subject: Subject,
    cameras: Query<(Entity, Option<&VoxelSurfaceOpacity>), With<ViewerCamera>>,
) {
    let active = preview.motion != Motion::Off;
    if preview.character.is_none() && actions.is_empty() {
        return;
    }
    let Ok((camera, current)) = cameras.single() else {
        actions.clear();
        *preview = default();
        return;
    };
    if let Some(character) = subject.character()
        && preview.character.is_none_or(|owner| owner == character)
    {
        // Advance the previous motion up to the input instant. A new fade
        // never inherits the time since the preceding frame.
        if matches!(preview.motion, Motion::In | Motion::Out) {
            preview.advance(time.delta());
        }
        for action in actions.read() {
            preview.character = Some(character);
            preview.apply(*action);
        }
        if preview.motion != Motion::Off {
            let effect = VoxelSurfaceOpacity {
                character,
                fade: preview.fade(),
            };
            if current != Some(&effect) {
                commands.entity(camera).insert(effect);
            }
            return;
        }
    } else {
        // A replacement can finish loading in the same frame as a slider event.
        // Discard input still addressed to the previous character.
        actions.clear();
        *preview = default();
    }
    if active {
        commands.entity(camera).remove::<VoxelSurfaceOpacity>();
    }
}

#[cfg(test)]
mod tests;
