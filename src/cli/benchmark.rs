use super::common::CharacterArgs;
use crate::{ViewerMode, ViewerRequest};
use animatrwr::plugins::viewer::{BenchmarkPreset, ViewerLanguage};
use clap::{Args, ValueEnum};
use rwr_catalog::discovery::DiscoveryOptions;

#[derive(Debug, Args)]
pub(super) struct BenchmarkArgs {
    #[command(flatten)]
    pub character: CharacterArgs,

    /// Render to an 800x600 image without opening a window. Requires a GPU.
    #[arg(long)]
    pub headless: bool,

    /// Experimentally compact visible voxels before indirect draws (Vulkan, 4x MSAA).
    #[cfg(feature = "visibility-probe")]
    #[arg(long)]
    pub compact_voxels: bool,

    /// Measurement duration and sample count.
    #[arg(long, value_enum, default_value_t = Preset::Quick)]
    pub preset: Preset,

    /// Frame the whole grid or move closer.
    #[arg(long, value_enum, default_value_t = Grid::Full)]
    pub grid: Grid,

    /// Overlay green skeletons during measurement.
    #[arg(long, value_enum, default_value_t = Skeleton::Off)]
    pub skeleton: Skeleton,

    /// Override the display language.
    #[arg(long, value_name = "LOCALE")]
    pub language: Option<ViewerLanguage>,
}

impl BenchmarkArgs {
    pub(super) fn into_request(
        self,
        discovery: DiscoveryOptions,
    ) -> clap::error::Result<ViewerRequest> {
        let graphics = self.character.graphics;
        let (package, rotation) = self.character.into_settings(discovery);
        let preferences = graphics.resolve(bevy_voxel_anim::VoxelFallback::RequireRequested)?;
        #[cfg(feature = "visibility-probe")]
        if self.compact_voxels && preferences.path() != bevy_voxel_anim::VoxelPath::ComputeIndirect
        {
            return Err(clap::Error::raw(
                clap::error::ErrorKind::ArgumentConflict,
                "--compact-voxels requires --graphics medium --submission indirect",
            ));
        }
        Ok(ViewerRequest {
            preferences,
            requested: graphics.labels(),
            startup: None,
            package,
            rotation,
            language: self.language,
            mode: ViewerMode::Benchmark {
                headless: self.headless,
                #[cfg(feature = "visibility-probe")]
                compact_voxels: self.compact_voxels,
                preset: match self.preset {
                    Preset::Quick => BenchmarkPreset::Quick,
                    Preset::Standard => BenchmarkPreset::Standard,
                },
                partial_grid: self.grid == Grid::Partial,
                sticks: self.skeleton == Skeleton::Overlay,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum Preset {
    Quick,
    Standard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum Grid {
    Full,
    Partial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum Skeleton {
    Off,
    Overlay,
}
