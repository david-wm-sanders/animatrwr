//! Host policy shared by the CLI and the outline comparison executable.
use animatrwr::plugins::viewer::settings::GraphicsProfile as Profile;
use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences};
use clap::{Args, ValueEnum, error::ErrorKind};

#[derive(Clone, Copy, Debug, Default, Args)]
pub(crate) struct GraphicsArgs {
    /// Auto (default) prefers High for render and Low for view and benchmark.
    /// Low uses vertex skinning. Medium uses compute skinning.
    /// High uses hardware Standard outlines and adds compaction outside captures.
    /// Ultra uses compute rasterisation with Standard outlines. Leave submission on auto.
    #[arg(
        long = "graphics",
        value_name = "GRAPHICS",
        value_enum,
        help_heading = "Graphics"
    )]
    pub(super) profile: Option<Profile>,
    /// Auto selects indirect for live High and direct for High photographs. Experimental gpu-indirect
    /// builds counted draws on the GPU for Medium in view and benchmark only.
    #[arg(long,value_enum,default_value_t=Submission::Auto,help_heading="Graphics")]
    submission: Submission,
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum Submission {
    #[default]
    Auto,
    Direct,
    Indirect,
    GpuIndirect,
}

impl GraphicsArgs {
    pub(crate) fn ultra(self) -> bool {
        matches!(self.profile, Some(Profile::Ultra))
    }

    pub(crate) fn resolve(
        self,
        fallback: VoxelFallback,
    ) -> clap::error::Result<VoxelRenderPreferences> {
        let path = match (self.profile.unwrap_or_default(), self.submission) {
            (Profile::High, Submission::Auto | Submission::Indirect) => {
                return Ok(VoxelRenderPreferences::compacted_with_fallback(fallback));
            }
            (Profile::High, _) => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    "High requires --submission indirect or auto.",
                ));
            }
            // ComputeDirect is the ordinary camera fallback, not the requested renderer.
            (Profile::Ultra, Submission::Auto) => VoxelPath::ComputeDirect,
            (Profile::Ultra, _) => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    "Ultra uses compute dispatch. Omit --submission or select auto.",
                ));
            }
            (Profile::Medium, Submission::GpuIndirect) => {
                return Ok(VoxelRenderPreferences::gpu_indirect(fallback));
            }
            (Profile::Medium, Submission::Indirect) => VoxelPath::ComputeIndirect,
            (Profile::Medium, _) => VoxelPath::ComputeDirect,
            (_, Submission::Indirect | Submission::GpuIndirect) => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    "Use --graphics medium for indirect or gpu-indirect submission.",
                ));
            }
            _ => VoxelPath::VertexDirect,
        };
        Ok(VoxelRenderPreferences::new(path, fallback))
    }

    // The dark-background reference example has no Standard camera.
    #[allow(dead_code, reason = "Used by the outline reference example only")]
    pub(crate) fn resolve_reference(mut self) -> clap::error::Result<VoxelRenderPreferences> {
        if self.ultra() {
            return Err(clap::Error::raw(
                ErrorKind::ArgumentConflict,
                "Ultra is unavailable in outline_references. Use --graphics medium.",
            ));
        }
        if matches!(self.profile, Some(Profile::High)) {
            return Err(clap::Error::raw(
                ErrorKind::ArgumentConflict,
                "High is unavailable in outline_references. Use --graphics medium --submission indirect.",
            ));
        }
        if self.profile.unwrap_or_default() == Profile::Auto {
            self.profile = Some(Profile::Low);
        }
        self.resolve_capture()
    }

    pub(crate) fn resolve_capture(self) -> clap::error::Result<VoxelRenderPreferences> {
        // Install High's pipelines before the adapter and subject are known.
        // Only Auto may fall back to Low during capture preparation.
        if self.profile.unwrap_or_default() == Profile::Auto
            && matches!(self.submission, Submission::Auto | Submission::Direct)
        {
            return Ok(VoxelRenderPreferences::compacted());
        }
        if self.profile == Some(Profile::High) && !matches!(self.submission, Submission::Auto) {
            return Err(clap::Error::raw(
                ErrorKind::ArgumentConflict,
                "High photographs draw every point directly. Leave --submission on auto.",
            ));
        }
        if matches!(self.submission, Submission::GpuIndirect) {
            return Err(clap::Error::raw(
                ErrorKind::ArgumentConflict,
                "gpu-indirect is experimental in view and benchmark only. Use --submission direct for rendering.",
            ));
        }
        self.resolve(VoxelFallback::RequireRequested)
    }

    pub(crate) fn labels(self) -> (&'static str, &'static str) {
        let profile = self.profile.unwrap_or_default().key();
        let submission = match self.submission {
            Submission::Auto => "auto",
            Submission::Direct => "direct",
            Submission::Indirect => "indirect",
            Submission::GpuIndirect => "gpu-indirect",
        };
        (profile, submission)
    }
}
