//! The two camera controllers consume the same rates. A grid's temporary
//! wheel multiplier belongs to its free camera and never enters this document.
use super::SettingsIssue;
use serde::Deserialize;

/// Camera movement controls in the viewer's units.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct CameraTuning {
    /// Single-view keys and buttons.
    pub orbit_percent: f32,
    /// Single-view keys and buttons.
    pub zoom_percent: f32,
    /// Single-view wheel and trackpad.
    pub wheel_percent: f32,
    /// Right drag and captured pointer motion in either view.
    pub drag_percent: f32,
    /// Reverse only the vertical component of pointer motion.
    pub invert_drag_y: bool,
    /// Initial LAB BENCH movement speed.
    pub walk_percent: f32,
    /// Acceleration while holding Shift.
    pub shift_multiplier: f32,
}

impl Default for CameraTuning {
    fn default() -> Self {
        Self {
            orbit_percent: 100.,
            zoom_percent: 100.,
            wheel_percent: 100.,
            drag_percent: 100.,
            invert_drag_y: false,
            walk_percent: 100.,
            shift_multiplier: 3.,
        }
    }
}

/// Numeric camera fields with individual overrides and resets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraSpeed {
    /// Single-view orbit.
    Orbit,
    /// Single-view zoom using keys or buttons.
    Zoom,
    /// Single-view wheel steps.
    Wheel,
    /// Pointer motion.
    Drag,
    /// LAB BENCH walking.
    Walk,
    /// Shift multiplier.
    Shift,
}

impl CameraSpeed {
    pub(crate) const ALL: [Self; 6] = [
        Self::Orbit,
        Self::Zoom,
        Self::Wheel,
        Self::Drag,
        Self::Walk,
        Self::Shift,
    ];

    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Orbit => "orbit_percent",
            Self::Zoom => "zoom_percent",
            Self::Wheel => "wheel_percent",
            Self::Drag => "drag_percent",
            Self::Walk => "walk_percent",
            Self::Shift => "shift_multiplier",
        }
    }

    pub(crate) const fn limits(self) -> (f32, f32) {
        match self {
            Self::Shift => (1., 8.),
            _ => (10., 300.),
        }
    }
}

impl CameraTuning {
    pub(super) fn validate(self) -> Result<Self, SettingsIssue> {
        for speed in CameraSpeed::ALL {
            let (min, max) = speed.limits();
            if !(min..=max).contains(&self.value(speed)) {
                return Err(SettingsIssue::Movement {
                    key: speed.key(),
                    min,
                    max,
                });
            }
        }
        Ok(self)
    }

    pub(crate) const fn field(&mut self, speed: CameraSpeed) -> &mut f32 {
        match speed {
            CameraSpeed::Orbit => &mut self.orbit_percent,
            CameraSpeed::Zoom => &mut self.zoom_percent,
            CameraSpeed::Wheel => &mut self.wheel_percent,
            CameraSpeed::Drag => &mut self.drag_percent,
            CameraSpeed::Walk => &mut self.walk_percent,
            CameraSpeed::Shift => &mut self.shift_multiplier,
        }
    }

    pub(crate) const fn value(mut self, speed: CameraSpeed) -> f32 {
        *self.field(speed)
    }
}
