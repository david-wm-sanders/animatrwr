//! Selectable roll conventions. Every method keeps the sampled particle pivot.
use super::TransportRangeError;
use bevy::prelude::*;
use bevy_rwr_assets::{AnimationClip, Keyframe};
use std::{collections::VecDeque, fmt};

#[cfg(test)]
pub(crate) mod pose_controls;
mod transport;
use transport::Guide;
#[cfg(test)]
pub(crate) use transport::shared::Pool as GuidePool;

/// How to orient a stick's off-axis voxels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RotationMethod {
    /// Minimum swing from the bind direction, independently at every sample.
    ShortestArc,
    /// Gradually replace twist near reversal with key-to-key transport.
    #[default]
    LocalTransport,
    /// Interpolate key orientations and swing the result onto the sampled direction.
    CorrectedSlerp,
}

/// Transition angles measured from the bind direction, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransportRange {
    low: f32,
    high: f32,
}

impl Default for TransportRange {
    fn default() -> Self {
        Self {
            low: 150.,
            high: 175.,
        }
    }
}

impl TransportRange {
    /// Accept only finite angles with 0 ≤ low < high ≤ 180 degrees.
    pub fn new(low: f32, high: f32) -> Result<Self, TransportRangeError> {
        if low >= 0. && low < high && high <= 180. {
            Ok(Self { low, high })
        } else {
            Err(TransportRangeError { low, high })
        }
    }

    /// Lower and upper limits, in degrees.
    pub fn degrees(self) -> (f32, f32) {
        (self.low, self.high)
    }

    fn weight(self, angle: f32) -> f32 {
        let x = ((angle - self.low) / (self.high - self.low)).clamp(0., 1.);
        x * x * (3. - 2. * x)
    }
}

/// Shared playback configuration. The range survives changes of method.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct RotationSettings {
    /// Active method, defaulting to local transport at 150°–175°.
    pub method: RotationMethod,
    /// Used only for local transport.
    pub range: TransportRange,
}

impl fmt::Display for RotationSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.method {
            RotationMethod::ShortestArc => f.write_str("shortest-arc"),
            RotationMethod::CorrectedSlerp => f.write_str("corrected-slerp"),
            RotationMethod::LocalTransport => write!(
                f,
                "local-transport transport_range={},{}",
                self.range.low, self.range.high
            ),
        }
    }
}

/// Reusable scratch space for live evaluation or a sequence of paused samples.
/// Transport guides are shared across identical stick paths, never across changed inputs.
#[derive(Default)]
pub struct PoseSampler {
    pub(super) settings: RotationSettings,
    guides: VecDeque<Guide>,
    #[cfg(test)]
    pub(crate) pool: Option<std::sync::Arc<GuidePool>>,
    #[cfg(test)]
    pending: VecDeque<std::sync::Arc<Guide>>,
    #[cfg(test)]
    pub(crate) builds: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Sample<'a> {
    pub clip: &'a AnimationClip,
    pub time: f32,
    pub looping: bool,
    pub frames: (&'a Keyframe, &'a Keyframe, f32),
}

impl Sample<'_> {
    pub fn position(self, index: usize) -> Vec3 {
        let (left, right, f) = self.frames;
        left.positions[index].lerp(right.positions[index], f)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Stick {
    pub rest: Vec3,
    pub a: usize,
    pub b: usize,
}

impl Stick {
    fn at_key(self, frame: &Keyframe) -> Quat {
        let d = (frame.positions[self.b] - frame.positions[self.a])
            .try_normalize()
            .unwrap_or(self.rest);
        Quat::from_rotation_arc(self.rest, d)
    }
}

// Unlike from_rotation_arc's near-identity shortcut, retain small alignment corrections.
fn swing(from: Vec3, to: Vec3) -> Quat {
    let axis = from.cross(to);
    let dot = from.dot(to).clamp(-1., 1.);
    if dot > -1. + 2. * f32::EPSILON
        && let Some(n) = axis.try_normalize()
    {
        Quat::from_axis_angle(n, axis.length().atan2(dot))
    } else {
        Quat::from_rotation_arc(from, to)
    }
}

fn align(q: Quat, rest: Vec3, d: Vec3) -> Quat {
    (swing((q * rest).normalize(), d) * q).normalize()
}

fn twist(from: Quat, to: Quat, axis: Vec3) -> f32 {
    let delta = (to * from.conjugate()).normalize();
    (2. * delta.xyz().dot(axis).atan2(delta.w).to_degrees() + 180.).rem_euclid(360.) - 180.
}

impl PoseSampler {
    /// Create a sampler for a particular selection.
    pub fn new(settings: RotationSettings) -> Self {
        Self {
            settings,
            ..default()
        }
    }

    pub(super) fn configure(&mut self, settings: RotationSettings) {
        if self.settings != settings {
            self.guides.clear();
            self.settings = settings;
        }
    }

    fn orientation(&mut self, stick: Stick, sample: Sample<'_>, d: Vec3) -> Quat {
        match self.settings.method {
            RotationMethod::ShortestArc => Quat::from_rotation_arc(stick.rest, d),
            RotationMethod::CorrectedSlerp => {
                let (a, b, f) = sample.frames;
                let start = stick.at_key(a);
                let mut end = stick.at_key(b);
                if start.dot(end) < 0. {
                    end = -end;
                }
                align(start.slerp(end, f).normalize(), stick.rest, d)
            }
            RotationMethod::LocalTransport => self.local(stick, sample, d),
        }
    }

    pub(super) fn rotation(
        &mut self,
        stick: Stick,
        d: Vec3,
        old: Sample<'_>,
        new: Sample<'_>,
        amount: f32,
    ) -> Quat {
        if self.settings.method == RotationMethod::ShortestArc {
            return Quat::from_rotation_arc(stick.rest, d);
        }
        if amount >= 1. {
            return self.orientation(stick, new, d);
        }
        if amount <= 0. {
            return self.orientation(stick, old, d);
        }
        // Both guides use the blended direction, including for the transport thresholds.
        // Interpolate only the remaining twist around that common axis.
        let a = self.orientation(stick, old, d);
        let b = self.orientation(stick, new, d);
        if a == b {
            return a;
        }
        (Quat::from_axis_angle(d, twist(a, b, d).to_radians() * amount) * a).normalize()
    }
}
