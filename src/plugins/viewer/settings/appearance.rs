//! Validate the file and the live editor against the same numeric limits.
use super::SettingsIssue;
use bevy::prelude::*;
use bevy_voxel_anim::VoxelOutlineSettings;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Background {
    background_colour: String,
}

#[derive(Deserialize)]
pub(super) struct Outlines {
    enabled: bool,
    selection_glow: SelectionGlow,
    glow_range: [f32; 2],
    colour: String,
    thickness_percent: f32,
    standard: Widths,
}

#[derive(Deserialize)]
struct Widths {
    minimum_width: f32,
    maximum_width: f32,
}

/// Steady viewer-only selection marker, independent of outline ink.
#[derive(Resource, Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SelectionGlow {
    /// Leave the actor unmarked.
    #[default]
    Off,
    /// Bright contrast on dark backgrounds.
    Cyan,
    /// Dark contrast on light backgrounds.
    Dark,
}

impl SelectionGlow {
    pub(crate) const fn next(self) -> Self {
        match self {
            Self::Off => Self::Cyan,
            Self::Cyan => Self::Dark,
            Self::Dark => Self::Off,
        }
    }

    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Cyan => "cyan",
            Self::Dark => "dark",
        }
    }
}

/// Distant and close selection radii in physical pixels. Equal radii disable scaling.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct GlowRange([f32; 2]);

impl Default for GlowRange {
    fn default() -> Self {
        Self([4., 16.])
    }
}

impl GlowRange {
    pub(crate) const MIN: f32 = 1.;
    pub(crate) const MAX: f32 = 16.;

    /// Reject reversed, non-finite or unsupported radii.
    pub fn new(far: f32, near: f32) -> Option<Self> {
        (Self::MIN <= far && far <= near && near <= Self::MAX).then_some(Self([far, near]))
    }

    /// Return the minimum and maximum radius in that order.
    pub const fn radii(self) -> [f32; 2] {
        self.0
    }
}

/// Viewer colours are stored in sRGB bytes. None preserves the exact original clear colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// Optional sRGB background override.
    pub background: Option<[u8; 3]>,
    /// Draw outlines in either renderer.
    pub enabled: bool,
    /// Highlight the active model in single view and the interactive grid.
    pub selection_glow: SelectionGlow,
    /// Screen-space limits for the selection glow.
    pub glow_range: GlowRange,
    /// Default sRGB outline colour.
    pub ink: [u8; 3],
    /// Scale the original outline width before clamping.
    pub thickness_percent: f32,
    /// Standard exterior floor in screen pixels.
    pub minimum_width: f32,
    /// Standard exterior ceiling in screen pixels.
    pub maximum_width: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            background: None,
            enabled: true,
            selection_glow: SelectionGlow::Off,
            glow_range: GlowRange::default(),
            ink: [0; 3],
            thickness_percent: 100.,
            minimum_width: 1.,
            maximum_width: 4.,
        }
    }
}

/// Shared controls for Classic and Standard, followed by the Standard pixel limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineSlider {
    /// Scale across all profiles.
    Thickness,
    /// Standard minimum pixel width.
    Minimum,
    /// Standard maximum pixel width.
    Maximum,
}

impl OutlineSlider {
    pub(crate) const fn step(self) -> f32 {
        match self {
            Self::Thickness => 5.,
            Self::Minimum | Self::Maximum => 0.25,
        }
    }

    // Feathers uses SliderStep for keys and clicks. Dragging rounds to
    // decimal places, so snap those events too. Leave file values untouched.
    pub(crate) fn snap(self, value: f32) -> f32 {
        let (lo, hi) = self.limits();
        let step = self.step();
        (value.clamp(lo, hi) / step).round() * step
    }

    pub(crate) const fn unit(self) -> &'static str {
        match self {
            Self::Thickness => "%",
            Self::Minimum | Self::Maximum => " px",
        }
    }

    pub(crate) const ALL: [Self; 3] = [Self::Thickness, Self::Minimum, Self::Maximum];

    pub(crate) const fn limits(self) -> (f32, f32) {
        match self {
            Self::Thickness => (25., 200.),
            Self::Minimum => (1., 2.),
            Self::Maximum => (2., 4.),
        }
    }

    pub(super) const fn section(self) -> &'static str {
        match self {
            Self::Thickness => "outlines",
            Self::Minimum | Self::Maximum => "outlines.standard",
        }
    }

    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Thickness => "thickness_percent",
            Self::Minimum => "minimum_width",
            Self::Maximum => "maximum_width",
        }
    }
}

impl Appearance {
    pub(crate) const fn value(self, slider: OutlineSlider) -> f32 {
        match slider {
            OutlineSlider::Thickness => self.thickness_percent,
            OutlineSlider::Minimum => self.minimum_width,
            OutlineSlider::Maximum => self.maximum_width,
        }
    }

    pub(crate) const fn field(&mut self, slider: OutlineSlider) -> &mut f32 {
        match slider {
            OutlineSlider::Thickness => &mut self.thickness_percent,
            OutlineSlider::Minimum => &mut self.minimum_width,
            OutlineSlider::Maximum => &mut self.maximum_width,
        }
    }

    pub(crate) fn clear(self) -> Color {
        self.background
            .map_or(Color::srgb(0.1, 0.1, 0.12), |[r, g, b]| {
                Color::srgb_u8(r, g, b)
            })
    }

    pub(crate) fn outlines(self) -> VoxelOutlineSettings {
        let [r, g, b] = self.ink;
        VoxelOutlineSettings {
            enabled: self.enabled,
            colour: Color::srgb_u8(r, g, b).to_linear().to_vec3(),
            thickness: self.thickness_percent / 100.,
            minimum_width: self.minimum_width,
            maximum_width: self.maximum_width,
        }
    }
}

pub(crate) fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn rgb(key: &'static str, value: &str) -> Result<[u8; 3], SettingsIssue> {
    if let Some(digits) = value.strip_prefix('#')
        && digits.len() == 6
        && digits.bytes().all(|c| c.is_ascii_hexdigit())
        && let Ok(number) = u32::from_str_radix(digits, 16)
    {
        let [_, r, g, b] = number.to_be_bytes();
        return Ok([r, g, b]);
    }
    Err(SettingsIssue::Appearance {
        key,
        value: format!("{value:?}"),
        expected: "an sRGB colour in #RRGGBB format".into(),
    })
}

impl Outlines {
    pub(super) fn validate(self, background: Background) -> Result<Appearance, SettingsIssue> {
        let [far, near] = self.glow_range;
        let glow_range = GlowRange::new(far, near).ok_or_else(|| SettingsIssue::Appearance {
            key: "outlines.glow_range",
            value: format!("{:?}", self.glow_range),
            expected: format!(
                "{} <= minimum <= maximum <= {} pixels",
                GlowRange::MIN,
                GlowRange::MAX
            ),
        })?;
        let appearance = Appearance {
            background: match background.background_colour.as_str() {
                "default" => None,
                text => Some(rgb("appearance.background_colour", text)?),
            },
            enabled: self.enabled,
            ink: rgb("outlines.colour", &self.colour)?,
            selection_glow: self.selection_glow,
            glow_range,
            thickness_percent: self.thickness_percent,
            minimum_width: self.standard.minimum_width,
            maximum_width: self.standard.maximum_width,
        };
        // The two ranges meet at 2 px, so valid endpoints cannot cross.
        for slider in OutlineSlider::ALL {
            let (min, max) = slider.limits();
            let value = appearance.value(slider);
            if !(min..=max).contains(&value) {
                return Err(SettingsIssue::Appearance {
                    key: match slider {
                        OutlineSlider::Thickness => "outlines.thickness_percent",
                        OutlineSlider::Minimum => "outlines.standard.minimum_width",
                        OutlineSlider::Maximum => "outlines.standard.maximum_width",
                    },
                    value: value.to_string(),
                    expected: format!("between {min} and {max}"),
                });
            }
        }
        Ok(appearance)
    }
}
