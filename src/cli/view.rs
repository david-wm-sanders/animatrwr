use super::common::{CharacterArgs, dimensions, name, playback_time};
use crate::{ViewerMode, ViewerRequest};
use animatrwr::plugins::viewer::settings::ViewerSettings;
use animatrwr::plugins::viewer::{ViewerLanguage, ViewerStartup};
use clap::Args;
use rwr_catalog::discovery::DiscoveryOptions;

#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent clap switches for one viewer session"
)]
pub(super) struct ViewArgs {
    #[command(flatten)]
    pub character: CharacterArgs,

    /// Clip name or numeric alias.
    #[arg(short, long, value_name = "CLIP", value_parser = name, help_heading = "Playback")]
    pub animation: Option<String>,

    /// Start at this playback time in seconds. Defaults to zero.
    #[arg(short, long, value_name = "SECONDS", value_parser = playback_time, help_heading = "Playback")]
    pub time: Option<f32>,

    /// Hold the starting pose until playback is resumed.
    #[arg(long, help_heading = "Playback")]
    pub paused: bool,

    /// Force a resizable window in physical pixels for this session.
    #[arg(long, value_name = "WIDTHxHEIGHT", value_parser = dimensions)]
    pub window_size: Option<(u32, u32)>,

    /// Override the system language. Falls back to en-GB.
    #[arg(long, value_name = "LOCALE")]
    pub language: Option<ViewerLanguage>,

    /// Show the rotation button and enable F6.
    #[arg(long)]
    pub show_rot_cycle: bool,

    /// Compatibility with the original opt-in switches.
    #[arg(long, alias = "oit-pair", hide = true)]
    pub oit_fades: bool,

    /// Use ordinary rendering for overlapping fades on High or Ultra this session.
    #[arg(long, conflicts_with = "oit_fades", help_heading = "Graphics")]
    pub no_oit_fades: bool,

    /// Ignore the user settings file for this session.
    #[arg(long)]
    pub no_settings: bool,

    /// Override display synchronisation for this session.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Graphics")]
    pub vsync: Option<bool>,

    /// Fade nearby characters and outlines on all graphics profiles (on by default).
    /// Use --near-camera-fade=false to disable for this session.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true", help_heading = "Graphics")]
    pub near_camera_fade: Option<bool>,
}

impl ViewArgs {
    pub(super) fn into_request(
        self,
        discovery: DiscoveryOptions,
        model: Option<String>,
        preferences_dir: impl FnOnce() -> Option<std::path::PathBuf>,
    ) -> clap::error::Result<ViewerRequest> {
        // Only interactive requests read settings. Resolve the profile before
        // checking submission constraints, using this same file snapshot at startup.
        let settings = ViewerSettings::load(!self.no_settings, || {
            preferences_dir().map(|dir| dir.join("animatrwr/settings.toml"))
        })
        .map_err(|err| clap::Error::raw(clap::error::ErrorKind::Io, err))?;
        let mut graphics = self.character.graphics;
        let explicit = graphics.profile;
        graphics.profile.get_or_insert(settings.saved.graphics);
        let (package, rotation) = self.character.into_settings(discovery);
        let requested =
            model.is_some() || self.animation.is_some() || self.time.is_some() || self.paused;
        let preferences = graphics.resolve(bevy_voxel_anim::VoxelFallback::Allow)?;
        if (self.oit_fades || self.no_oit_fades)
            && !(graphics.ultra() || preferences.compacts_voxels())
        {
            let flag = if self.no_oit_fades {
                "--no-oit-fades"
            } else {
                "--oit-fades"
            };
            return Err(clap::Error::raw(
                clap::error::ErrorKind::ArgumentConflict,
                format!("{flag} requires --graphics high or ultra"),
            ));
        }
        Ok(ViewerRequest {
            settings: Some(Box::new(settings)),
            preferences,
            requested: graphics.labels(),
            ultra: graphics.ultra(),
            startup: requested.then_some(ViewerStartup {
                model,
                animation: self.animation,
                time: self.time.unwrap_or_default(),
                paused: self.paused,
            }),
            package,
            rotation,
            language: self.language,
            mode: ViewerMode::Interactive {
                window_size: self.window_size,
                show_rot_cycle: self.show_rot_cycle,
                no_oit_fades: self.no_oit_fades,
                graphics: explicit,
                vsync: self.vsync,
                near_camera_fade: self.near_camera_fade,
            },
        })
    }
}
