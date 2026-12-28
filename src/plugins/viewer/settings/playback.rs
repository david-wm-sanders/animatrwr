//! Viewer defaults are separate from a player's current clip, time and play state.
use super::SettingsIssue;
use serde::Deserialize;

/// Playback settings shared by single view and the interactive grid.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Playback {
    /// Percentage of the authored speed.
    pub speed_percent: f32,
    /// Cross-fade duration in real seconds. Zero cuts directly to the next clip.
    pub transition_seconds: f32,
    /// Initial state of the loop override. Authored loops always repeat.
    pub looping: bool,
    /// Hold the initial pose until the user presses Play.
    pub start_paused: bool,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            speed_percent: 100.,
            transition_seconds: 0.2,
            looping: false,
            start_paused: false,
        }
    }
}

/// Numeric controls in the Playback tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackSlider {
    /// Playback multiplier in percent.
    Speed,
    /// Clip cross-fade in seconds.
    Transition,
}

impl PlaybackSlider {
    pub(crate) const ALL: [Self; 2] = [Self::Speed, Self::Transition];

    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Speed => "speed_percent",
            Self::Transition => "transition_seconds",
        }
    }

    pub(crate) const fn limits(self) -> (f32, f32) {
        match self {
            Self::Speed => (10., 300.),
            Self::Transition => (0., 2.),
        }
    }

    pub(crate) const fn unit(self) -> &'static str {
        match self {
            Self::Speed => "%",
            Self::Transition => " s",
        }
    }
}

impl Playback {
    pub(crate) const fn field(&mut self, slider: PlaybackSlider) -> &mut f32 {
        match slider {
            PlaybackSlider::Speed => &mut self.speed_percent,
            PlaybackSlider::Transition => &mut self.transition_seconds,
        }
    }

    pub(crate) const fn value(mut self, slider: PlaybackSlider) -> f32 {
        *self.field(slider)
    }

    pub(super) fn validate(self) -> Result<Self, SettingsIssue> {
        for slider in PlaybackSlider::ALL {
            let (min, max) = slider.limits();
            let value = self.value(slider);
            if !(min..=max).contains(&value) {
                return Err(SettingsIssue::Playback {
                    key: slider.key(),
                    value,
                    min,
                    max,
                });
            }
        }
        Ok(self)
    }
}
