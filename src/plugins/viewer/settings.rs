//! Viewer preferences. Only the interactive host opts into filesystem access.
mod appearance;
pub(super) mod autosave;
mod edit;
mod feedback;
mod movement;
#[cfg(test)]
mod persistence_tests;
mod playback;
mod save;

use super::{ViewerLanguage, stress_test::Grid};
pub(crate) use appearance::hex;
pub use appearance::{Appearance, GlowRange, OutlineSlider, SelectionGlow};
use bevy::prelude::Resource;
use bevy_voxel_anim::VoxelCameraFadeRange;
pub use edit::{Edit, SettingsEdits};
pub use feedback::{Feedback, InterfaceSlider};
pub use movement::{CameraSpeed, CameraTuning};
pub use playback::{Playback, PlaybackSlider};
pub use save::SaveError;
use serde::Deserialize;
use std::{fs, io, path::PathBuf};
use thiserror::Error;

const DEFAULTS: &str = include_str!("../../../assets/settings.default.toml");
const SCHEMA: u32 = 1;
// Keep the editable range within half the grid spacing. Automatic forward
// reach can extend further and cause neighbouring characters to fade together.
pub(super) const MAX_OPAQUE: f32 = Grid::SPACING / 2.;

/// User-facing profiles shared by the settings document and the command line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum GraphicsProfile {
    /// Use the application's default graphics policy.
    #[default]
    Auto,
    /// Vertex skinning.
    Low,
    /// Compute skinning.
    Medium,
    /// Compact voxels before indirect drawing in view and benchmark only.
    High,
    /// Experimental tiled compute rasterisation in view only.
    Ultra,
}

impl GraphicsProfile {
    /// Stable lowercase spelling in the settings file and benchmark output.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Ultra => "ultra",
        }
    }

    /// All profiles are built in. Device support is checked per view at runtime.
    #[deprecated(note = "Use the requested profile directly. All profiles are built in.")]
    #[must_use]
    pub const fn supported(self) -> Self {
        self
    }
}

/// Explicit launch options retain precedence while the user edits saved choices.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ViewerOverrides {
    /// An explicit size also requests windowed mode.
    pub window_size: Option<[u32; 2]>,
    /// Graphics selection for this launch only.
    pub graphics: Option<GraphicsProfile>,
    /// A forced display synchronisation mode.
    pub vsync: Option<bool>,
    /// A forced camera fade toggle.
    pub near_camera_fade: Option<bool>,
    /// A startup language override. The globe can change it during the session.
    pub language: Option<ViewerLanguage>,
}

impl ViewerOverrides {
    /// Resolve interactive settings without changing the saved document.
    /// The renderer argument is retained for callers that select a path at startup.
    pub fn resolve(
        self,
        saved: ViewerPreferences,
        _renderer: bevy_voxel_anim::VoxelRenderPreferences,
    ) -> ViewerPreferences {
        self.resolve_session(saved)
    }

    pub(crate) fn resolve_session(self, saved: ViewerPreferences) -> ViewerPreferences {
        ViewerPreferences {
            fullscreen: self.window_size.is_none() && saved.fullscreen,
            window_size: self.window_size.unwrap_or(saved.window_size),
            graphics: self.graphics.unwrap_or(saved.graphics),
            vsync: self.vsync.unwrap_or(saved.vsync),
            language: self.language.or(saved.language),
            near_camera_fade: self.near_camera_fade.unwrap_or(saved.near_camera_fade),
            ..saved
        }
    }
}

/// All viewer paths can fade nearby characters, using ordered coverage or smooth blending.
pub fn supports_camera_fade(_preferences: bevy_voxel_anim::VoxelRenderPreferences) -> bool {
    true
}

/// Complete preferences for a single layer. A missing language selects system detection.
#[derive(Clone, Copy, Debug, PartialEq, Resource)]
pub struct ViewerPreferences {
    /// Start in borderless fullscreen.
    pub fullscreen: bool,
    /// Windowed dimensions in physical pixels.
    pub window_size: [u32; 2],
    /// The desired profile, separate from the actual renderer in use.
    pub graphics: GraphicsProfile,
    /// Synchronise the window with the display.
    pub vsync: bool,
    /// Interactive movement rates, independent of the camera pose.
    pub movement: CameraTuning,
    /// Fade nearby characters and their outlines in interactive views.
    pub near_camera_fade: bool,
    /// World distances from the character's bind capsule axis.
    pub fade_range: VoxelCameraFadeRange,
    /// Explicit locale, if selected.
    pub language: Option<ViewerLanguage>,
    /// HUD appearance and timing.
    pub feedback: Feedback,
    /// Initial playback behaviour and clip changes.
    pub playback: Playback,
    /// Viewer background and outline preferences.
    pub appearance: Appearance,
    /// Last inspection choices shared between the two interactive views.
    pub inspection: Inspection,
}

/// File provenance also determines whether Apply or autosave may write.
#[derive(Debug)]
pub enum SettingsSource {
    /// The user requested a session without any configuration file access.
    Disabled,
    /// The original document retains comments and explicit values equal to defaults.
    File {
        /// Path to the user document.
        path: PathBuf,
        /// Absent on first launch.
        original: Option<String>,
    },
    /// Protect an unreadable or incompatible file from being replaced.
    Blocked(SettingsError),
}

/// Preferences before CLI overrides and device fallback. The host inserts
/// the resolved [`ViewerPreferences`] separately for the current session.
#[derive(Debug, Resource)]
pub struct ViewerSettings {
    /// Values shipped with this build.
    pub defaults: ViewerPreferences,
    /// Saved choices overlaid on the embedded defaults.
    pub saved: ViewerPreferences,
    /// Original document or the reason persistence is unavailable.
    pub source: SettingsSource,
}

/// An error locating, reading or validating the viewer preferences.
#[derive(Debug, Error)]
pub enum SettingsError {
    /// Bevy could not resolve a platform preferences folder.
    #[error("could not locate the user preferences directory")]
    Directory,
    /// Reading failed for a reason other than an absent file.
    #[error("cannot read {path}: {source}")]
    Read {
        /// File being read.
        path: PathBuf,
        /// Original filesystem error.
        source: io::Error,
    },
    /// The document cannot safely be applied.
    #[error("invalid settings in {path}: {source}")]
    Invalid {
        /// Source document.
        path: PathBuf,
        /// Syntax, type or validation error.
        source: SettingsIssue,
    },
}

/// Invalid content in a settings document.
#[derive(Debug, Error)]
pub enum SettingsIssue {
    /// A document could not be parsed for a lossless edit.
    #[error(transparent)]
    EditSyntax(Box<toml_edit::TomlError>),
    /// A structural change would risk discarding other content.
    #[error("cannot safely edit {section}.{key} in this layout, use a [{section}] table")]
    Layout {
        /// Section containing the setting.
        section: &'static str,
        /// Name of the setting.
        key: &'static str,
    },
    /// A source location is required to preserve the rest of the file.
    #[error("could not locate the original TOML value for a safe edit")]
    MissingSpan,
    /// Invalid TOML or field type.
    #[error(transparent)]
    Toml(#[from] toml::de::Error),
    /// This build cannot interpret the file version.
    #[error("unsupported schema_version {0}, expected {SCHEMA}")]
    Version(u32),
    /// Distances must be finite, ordered and fit the interactive grid.
    #[error("camera.fade_range must satisfy 0 <= hidden < opaque <= {MAX_OPAQUE}")]
    Range,
    /// Out-of-range or non-finite movement setting.
    #[error("camera.{key} must be between {min} and {max}")]
    Movement {
        /// Name in the camera table.
        key: &'static str,
        /// Lowest supported setting.
        min: f32,
        /// Highest supported setting.
        max: f32,
    },
    /// Invalid playback speed or cross-fade.
    #[error("playback.{key} = {value} must be between {min} and {max}")]
    Playback {
        /// Setting name.
        key: &'static str,
        /// Rejected input.
        value: f32,
        /// Inclusive lower limit.
        min: f32,
        /// Inclusive upper limit.
        max: f32,
    },
    /// Invalid panel opacity or popup duration.
    #[error("interface.{key} = {value} must be between {min} and {max}")]
    Interface {
        /// Setting name.
        key: &'static str,
        /// Rejected input.
        value: f32,
        /// Inclusive lower limit.
        min: f32,
        /// Inclusive upper limit.
        max: f32,
    },
    /// Windowed dimensions must be positive.
    #[error("display.window_size requires two positive pixel dimensions")]
    WindowSize,
    /// The requested language is unavailable.
    #[error("interface.language: {0}")]
    Language(String),
    /// Out-of-range, non-finite or malformed appearance preference.
    #[error("{key} = {value} must be {expected}")]
    Appearance {
        /// Complete TOML path.
        key: &'static str,
        /// Rejected input.
        value: String,
        /// Required syntax or range.
        expected: String,
    },
}

#[derive(Deserialize)]
struct Document {
    schema_version: u32,
    display: Display,
    camera: Camera,
    interface: Interface,
    playback: Playback,
    viewer: Inspection,
    appearance: appearance::Background,
    outlines: appearance::Outlines,
}

/// Diagnostic modes remembered through their toolbar actions.
#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Inspection {
    /// Replace voxel colours with the bone palette.
    pub bone_colours: bool,
    /// Show sticks over the model.
    pub show_skeleton: bool,
}

#[derive(Deserialize)]
struct Display {
    vsync: bool,
    fullscreen: bool,
    window_size: [u32; 2],
    graphics: GraphicsProfile,
}

#[derive(Deserialize)]
struct Camera {
    #[serde(flatten)]
    movement: CameraTuning,
    near_camera_fade: bool,
    fade_range: [f32; 2],
}

#[derive(Deserialize)]
struct Interface {
    language: String,
    #[serde(flatten)]
    feedback: Feedback,
}

impl Document {
    fn validate(self) -> Result<ViewerPreferences, SettingsIssue> {
        if self.schema_version != SCHEMA {
            return Err(SettingsIssue::Version(self.schema_version));
        }
        if self.display.window_size.contains(&0) {
            return Err(SettingsIssue::WindowSize);
        }
        let [hidden, opaque] = self.camera.fade_range;
        let fade_range = VoxelCameraFadeRange::new(hidden, opaque)
            .filter(|_| opaque <= MAX_OPAQUE)
            .ok_or(SettingsIssue::Range)?;
        let language = match self.interface.language.as_str() {
            "system" => None,
            // A debug build may have saved the layout test locale in the
            // same file. Keep the rest of the profile usable in release.
            #[cfg(not(any(debug_assertions, test)))]
            "en-XA" => None,
            tag => Some(tag.parse().map_err(SettingsIssue::Language)?),
        };
        Ok(ViewerPreferences {
            fullscreen: self.display.fullscreen,
            window_size: self.display.window_size,
            graphics: self.display.graphics,
            vsync: self.display.vsync,
            movement: self.camera.movement.validate()?,
            near_camera_fade: self.camera.near_camera_fade,
            fade_range,
            language,
            inspection: self.viewer,
            feedback: self.interface.feedback.validate()?,
            playback: self.playback.validate()?,
            appearance: self.outlines.validate(self.appearance)?,
        })
    }
}

// Only tables merge. Arrays remain whole settings and unknown fields stay
// in the original document for the lossless writer.
fn merge(base: &mut toml::Table, overrides: toml::Table) {
    for (key, value) in overrides {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(section)), toml::Value::Table(fields)) => {
                merge(section, fields);
            }
            (Some(field), value) => *field = value,
            (None, _) => {}
        }
    }
}

fn overlay(mut base: toml::Table, text: &str) -> Result<ViewerPreferences, SettingsIssue> {
    merge(&mut base, toml::from_str(text)?);
    base.try_into::<Document>()?.validate()
}

impl ViewerSettings {
    /// A saved range fixes every character's distances, even when the numbers
    /// match the embedded defaults. An absent key allows automatic model reach.
    pub fn camera_fade_override(&self) -> Option<VoxelCameraFadeRange> {
        match self.pinned().fade_range {
            Edit::Set(range) => Some(range),
            Edit::Keep | Edit::Reset => None,
        }
    }

    /// The original, validated document distinguishes explicit defaults from inheritance.
    pub(super) fn pinned(&self) -> SettingsEdits {
        let SettingsSource::File {
            original: Some(text),
            ..
        } = &self.source
        else {
            return SettingsEdits::default();
        };
        let Ok(table) = toml::from_str::<toml::Table>(text) else {
            return SettingsEdits::default();
        };
        let has = |section: &str, key: &str| {
            section
                .split('.')
                .try_fold(&table, |t, part| t.get(part)?.as_table())
                .is_some_and(|t| t.contains_key(key))
        };
        let mut pins = SettingsEdits::default();
        let appearance = self.saved.appearance;
        if has("appearance", "background_colour") {
            pins.background = Edit::Set(appearance.background);
        }
        if has("outlines", "enabled") {
            pins.outlines = Edit::Set(appearance.enabled);
        }
        if has("outlines", "selection_glow") {
            pins.selection_glow = Edit::Set(appearance.selection_glow);
        }
        if has("outlines", "glow_range") {
            pins.glow_range = Edit::Set(appearance.glow_range);
        }
        if has("outlines", "colour") {
            pins.ink = Edit::Set(appearance.ink);
        }
        for slider in OutlineSlider::ALL {
            if has(slider.section(), slider.key()) {
                pins.widths[slider as usize] = Edit::Set(appearance.value(slider));
            }
        }
        if has("display", "fullscreen") {
            pins.fullscreen = Edit::Set(self.saved.fullscreen);
        }
        if has("display", "window_size") {
            pins.window_size = Edit::Set(self.saved.window_size);
        }
        if has("display", "graphics") {
            pins.graphics = Edit::Set(self.saved.graphics);
        }
        if has("display", "vsync") {
            pins.vsync = Edit::Set(self.saved.vsync);
        }
        if has("camera", "near_camera_fade") {
            pins.near_camera_fade = Edit::Set(self.saved.near_camera_fade);
        }
        if has("camera", "fade_range") {
            pins.fade_range = Edit::Set(self.saved.fade_range);
        }
        if has("camera", "invert_drag_y") {
            pins.invert_drag_y = Edit::Set(self.saved.movement.invert_drag_y);
        }
        for speed in CameraSpeed::ALL {
            if has("camera", speed.key()) {
                pins.speeds[speed as usize] = Edit::Set(self.saved.movement.value(speed));
            }
        }
        for slider in PlaybackSlider::ALL {
            if has("playback", slider.key()) {
                pins.playback[slider as usize] = Edit::Set(self.saved.playback.value(slider));
            }
        }
        if has("playback", "looping") {
            pins.looping = Edit::Set(self.saved.playback.looping);
        }
        if has("playback", "start_paused") {
            pins.start_paused = Edit::Set(self.saved.playback.start_paused);
        }
        if has("interface", "language") {
            pins.language = Edit::Set(self.saved.language);
        }
        for slider in InterfaceSlider::ALL {
            if has("interface", slider.key()) {
                pins.interface[slider as usize] = Edit::Set(self.saved.feedback.value(slider));
            }
        }
        if has("interface", "show_statistics") {
            pins.show_statistics = Edit::Set(self.saved.feedback.show_statistics);
        }
        if has("viewer", "bone_colours") {
            pins.bone_colours = Edit::Set(self.saved.inspection.bone_colours);
        }
        if has("viewer", "show_skeleton") {
            pins.show_skeleton = Edit::Set(self.saved.inspection.show_skeleton);
        }
        pins
    }

    /// Read a user file once. With persistence disabled even path lookup is skipped.
    /// A user file failure retains the defaults and a diagnostic in [`SettingsSource::Blocked`].
    /// Only an invalid embedded document prevents startup.
    pub fn load(
        enabled: bool,
        path: impl FnOnce() -> Option<PathBuf>,
    ) -> Result<Self, SettingsError> {
        let embedded = |source| SettingsError::Invalid {
            path: "settings.default.toml".into(),
            source,
        };
        let base = toml::from_str::<toml::Table>(DEFAULTS).map_err(|e| embedded(e.into()))?;
        let defaults = base
            .clone()
            .try_into::<Document>()
            .map_err(|e| embedded(e.into()))?
            .validate()
            .map_err(embedded)?;
        let (saved, source) = if enabled {
            Self::read_file(path(), base, defaults)
                .unwrap_or_else(|error| (defaults, SettingsSource::Blocked(error)))
        } else {
            (defaults, SettingsSource::Disabled)
        };
        Ok(Self {
            defaults,
            saved,
            source,
        })
    }

    fn read_file(
        path: Option<PathBuf>,
        base: toml::Table,
        defaults: ViewerPreferences,
    ) -> Result<(ViewerPreferences, SettingsSource), SettingsError> {
        let path = path.ok_or(SettingsError::Directory)?;
        let (saved, original) = match fs::read_to_string(&path) {
            Ok(text) => {
                let saved = overlay(base, &text).map_err(|source| SettingsError::Invalid {
                    path: path.clone(),
                    source,
                })?;
                (saved, Some(text))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (defaults, None),
            Err(source) => return Err(SettingsError::Read { path, source }),
        };
        Ok((saved, SettingsSource::File { path, original }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_defaults_match_the_unconfigured_viewer() {
        let settings = ViewerSettings::load(false, || panic!("disabled lookup")).unwrap();
        assert!(matches!(settings.source, SettingsSource::Disabled));
        assert_eq!(settings.saved, settings.defaults);
        assert_eq!(
            settings.defaults,
            ViewerPreferences {
                fullscreen: true,
                window_size: [1280, 720],
                graphics: GraphicsProfile::Auto,
                vsync: true,
                movement: CameraTuning::default(),
                near_camera_fade: true,
                fade_range: VoxelCameraFadeRange::default(),
                language: None,
                inspection: Inspection::default(),
                feedback: Feedback::default(),
                playback: Playback::default(),
                appearance: Appearance::default(),
            }
        );
        assert_eq!(settings.defaults.fade_range.distances(), [15., 30.]);
    }

    #[test]
    fn absent_file_and_unavailable_directory_have_different_write_policies() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("animatrwr/settings.toml");
        let first = ViewerSettings::load(true, || Some(path.clone())).unwrap();
        assert!(matches!(
            first.source,
            SettingsSource::File { original: None, .. }
        ));
        assert_eq!(first.saved, first.defaults);
        assert!(!path.parent().unwrap().exists());
        let unknown = ViewerSettings::load(true, || None).unwrap();
        assert!(matches!(
            unknown.source,
            SettingsSource::Blocked(SettingsError::Directory)
        ));
        let unreadable = ViewerSettings::load(true, || Some(temp.path().into())).unwrap();
        assert!(matches!(
            unreadable.source,
            SettingsSource::Blocked(SettingsError::Read { .. })
        ));
    }

    #[test]
    fn partial_file_keeps_comments_unknown_keys_and_explicit_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("settings.toml");
        let text = "# custom\r\n[display]\r\nvsync = true # pinned\r\n[camera]\r\nfade_range = [0, 32.5]\r\nfuture = 4\r\n[other]\r\nx = 42\r\n";
        fs::write(&path, text).unwrap();
        let settings = ViewerSettings::load(true, || Some(path.clone())).unwrap();
        let SettingsSource::File { original, .. } = settings.source else {
            panic!("valid partial file")
        };
        assert_eq!(original.as_deref(), Some(text));
        assert_eq!(settings.saved.fade_range.distances(), [0., 32.5]);
        assert!(settings.saved.near_camera_fade);
        assert!(settings.saved.vsync);
        assert_eq!(settings.saved.language, None);
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn bad_documents_are_rejected_as_a_whole_and_left_untouched() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("settings.toml");
        for invalid in [
            "[camera",
            "schema_version=2",
            "schema_version='1'",
            "camera=42",
            "[interface]\nlanguage='invalid-language-tag-999'",
            "[interface]\npanel_opacity_percent=39.9",
            "[interface]\npanel_opacity_percent=100.1",
            "[interface]\nhelp_seconds=nan",
            "[interface]\nhelp_seconds=0.9",
            "[interface]\nnotice_seconds=inf",
            "[interface]\nnotice_seconds=10.1",
            "[interface]\nshow_statistics='yes'",
            "[playback]\nspeed_percent=9.9",
            "[playback]\nspeed_percent=301",
            "[playback]\nspeed_percent=nan",
            "[playback]\ntransition_seconds=-0.01",
            "[playback]\ntransition_seconds=2.01",
            "[playback]\ntransition_seconds=inf",
            "[playback]\nstart_paused=1",
            "[playback]\nlooping='true'",
            "[camera]\nnear_camera_fade='true'",
            "[camera]\nfade_range=[15.0]",
            "[camera]\nfade_range=[-1, 30]",
            "[camera]\nfade_range=[30,15]",
            "[camera]\nfade_range=[15,15]",
            "[camera]\nfade_range=[15,32.51]",
            "[camera]\nfade_range=[nan,30]",
            "[camera]\nfade_range=[0,inf]",
        ] {
            let text = format!("display.vsync=false\n{invalid}\n");
            fs::write(&path, &text).unwrap();
            let settings = ViewerSettings::load(true, || Some(path.clone())).unwrap();
            assert_eq!(settings.saved, settings.defaults, "{invalid}");
            let SettingsSource::Blocked(error) = settings.source else {
                panic!("{invalid}")
            };
            assert!(error.to_string().contains(&path.display().to_string()));
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }
}
