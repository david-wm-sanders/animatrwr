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
        Ok(ViewerRequest {
            preferences: graphics.resolve(bevy_voxel_anim::VoxelFallback::Allow)?,
            requested: graphics.labels(),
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
            },
        })
    }
}
