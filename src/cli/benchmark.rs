use super::common::CharacterArgs;
use crate::{ViewerMode, ViewerRequest};
use animatrwr::plugins::viewer::{BenchmarkPreset, ViewerLanguage};
use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences};
use clap::{Args, ValueEnum};
use rwr_catalog::discovery::DiscoveryOptions;

#[derive(Debug, Args)]
pub(super) struct BenchmarkArgs {
    #[command(flatten)]
    pub character: CharacterArgs,

    /// Render to an 800x600 image without opening a window. Requires a GPU.
    #[arg(long)]
    pub headless: bool,

    /// Legacy spelling for Medium indirect plus voxel compaction.
    #[arg(long, hide = true)]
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
        let mut preferences = graphics.resolve(VoxelFallback::RequireRequested)?;
        if graphics.ultra() {
            return Err(clap::Error::raw(
                clap::error::ErrorKind::ArgumentConflict,
                "Ultra is available only in the interactive viewer. Use --graphics high for timed LAB BENCH runs.",
            ));
        }
        if self.compact_voxels {
            if preferences.path() != VoxelPath::ComputeIndirect || preferences.compacts_voxels() {
                return Err(clap::Error::raw(
                    clap::error::ErrorKind::ArgumentConflict,
                    "--compact-voxels requires --graphics medium --submission indirect. Use --graphics high on its own instead.",
                ));
            }
            preferences =
                VoxelRenderPreferences::compacted_with_fallback(VoxelFallback::RequireRequested);
        }
        Ok(ViewerRequest {
            settings: None,
            preferences,
            requested: graphics.labels(),
            ultra: false,
            startup: None,
            package,
            rotation,
            language: self.language,
            mode: ViewerMode::Benchmark {
                headless: self.headless,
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
