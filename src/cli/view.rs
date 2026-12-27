use super::common::{CharacterArgs, dimensions, name, playback_time};
use crate::{ViewerMode, ViewerRequest};
use animatrwr::plugins::viewer::{ViewerLanguage, ViewerStartup};
use clap::Args;
use rwr_catalog::discovery::DiscoveryOptions;

#[derive(Debug, Args)]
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

    /// Open a resizable window in physical pixels. Defaults to fullscreen.
    #[arg(long, value_name = "WIDTHxHEIGHT", value_parser = dimensions)]
    pub window_size: Option<(u32, u32)>,

    /// Override the system language. Falls back to en-GB.
    #[arg(long, value_name = "LOCALE")]
    pub language: Option<ViewerLanguage>,

    /// Show the rotation button and enable F6.
    #[arg(long)]
    pub show_rot_cycle: bool,

    /// Trial whole-character fading near the camera in single view and LAB BENCH.
    /// Requires Medium or High with 4x MSAA and direct or indirect submission.
    #[arg(long, help_heading = "Graphics")]
    pub near_camera_fade: bool,
}

impl ViewArgs {
    pub(super) fn into_request(
        self,
        discovery: DiscoveryOptions,
        model: Option<String>,
    ) -> clap::error::Result<ViewerRequest> {
        let graphics = self.character.graphics;
        let (package, rotation) = self.character.into_settings(discovery);
        let requested =
            model.is_some() || self.animation.is_some() || self.time.is_some() || self.paused;
        let preferences = graphics.resolve(bevy_voxel_anim::VoxelFallback::Allow)?;
        if self.near_camera_fade
            && !matches!(
                preferences.path(),
                bevy_voxel_anim::VoxelPath::ComputeDirect
                    | bevy_voxel_anim::VoxelPath::ComputeIndirect
            )
        {
            return Err(clap::Error::raw(
                clap::error::ErrorKind::ArgumentConflict,
                "Use --near-camera-fade with --graphics medium, high or ultra and without --submission gpu-indirect.",
            ));
        }
        Ok(ViewerRequest {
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
                near_camera_fade: self.near_camera_fade,
            },
        })
    }
}
