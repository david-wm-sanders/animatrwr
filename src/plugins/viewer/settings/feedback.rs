//! Shared limits for editing the interface in TOML and in the viewer.
use super::SettingsIssue;
use bevy::prelude::Resource;
use serde::Deserialize;

/// Live interface values. Previews never change the saved profile.
#[derive(Resource, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Feedback {
    /// Background opacity of the status panel and toolbar in percent.
    pub panel_opacity_percent: f32,
    /// Hold time for hover and focus help.
    pub help_seconds: f32,
    /// Hold time for ordinary notifications.
    pub notice_seconds: f32,
    /// Statistics still follow the master HUD visibility toggle.
    pub show_statistics: bool,
}

impl Default for Feedback {
    fn default() -> Self {
        Self {
            panel_opacity_percent: 60.,
            help_seconds: 3.,
            notice_seconds: 1.5,
            show_statistics: true,
        }
    }
}

/// Numeric interface fields, in the same order as the settings tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterfaceSlider {
    /// HUD and toolbar background.
    Opacity,
    /// Hover and keyboard focus help.
    Help,
    /// Successful actions and captures.
    Notice,
}

impl InterfaceSlider {
    pub(crate) const ALL: [Self; 3] = [Self::Opacity, Self::Help, Self::Notice];

    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Opacity => "panel_opacity_percent",
            Self::Help => "help_seconds",
            Self::Notice => "notice_seconds",
        }
    }

    pub(crate) const fn limits(self) -> (f32, f32) {
        match self {
            Self::Opacity => (40., 100.),
            Self::Help | Self::Notice => (1., 10.),
        }
    }
}

impl Feedback {
    pub(crate) const fn field(&mut self, slider: InterfaceSlider) -> &mut f32 {
        match slider {
            InterfaceSlider::Opacity => &mut self.panel_opacity_percent,
            InterfaceSlider::Help => &mut self.help_seconds,
            InterfaceSlider::Notice => &mut self.notice_seconds,
        }
    }

    pub(crate) const fn value(mut self, slider: InterfaceSlider) -> f32 {
        *self.field(slider)
    }

    pub(super) fn validate(self) -> Result<Self, SettingsIssue> {
        for slider in InterfaceSlider::ALL {
            let (min, max) = slider.limits();
            let value = self.value(slider);
            if !(min..=max).contains(&value) {
                return Err(SettingsIssue::Interface {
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
