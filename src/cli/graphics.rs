//! Host policy shared by the CLI and the outline comparison executable.
use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences};
use clap::{Args, ValueEnum, error::ErrorKind};

#[derive(Clone, Copy, Debug, Default, Args)]
pub(crate) struct GraphicsArgs {
    /// Auto and low use vertex skinning. Medium requests compute skinning.
    #[arg(long,value_enum,default_value_t=Profile::Auto,help_heading="Graphics")]
    graphics: Profile,
    /// Auto uses the profile default. Experimental gpu-indirect builds counted
    /// draws on the GPU for Medium in view and benchmark only.
    #[arg(long,value_enum,default_value_t=Submission::Auto,help_heading="Graphics")]
    submission: Submission,
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum Profile {
    #[default]
    Auto,
    Low,
    Medium,
    /// Experimental viewer only. Compact voxels before indirect drawing (Vulkan, 4x MSAA).
    #[cfg(feature = "visibility-probe")]
    High,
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
    pub(crate) fn resolve(
        self,
        fallback: VoxelFallback,
    ) -> clap::error::Result<VoxelRenderPreferences> {
        let path = match (self.graphics, self.submission) {
            #[cfg(feature = "visibility-probe")]
            (Profile::High, submission) => {
                if fallback != VoxelFallback::Allow {
                    return Err(clap::Error::raw(
                        ErrorKind::ArgumentConflict,
                        "High is experimental in view only. Use --graphics medium for benchmarks and exports.",
                    ));
                }
                if !matches!(submission, Submission::Auto | Submission::Indirect) {
                    return Err(clap::Error::raw(
                        ErrorKind::ArgumentConflict,
                        "High requires --submission indirect or auto.",
                    ));
                }
                return Ok(VoxelRenderPreferences::compacted());
            }
            (Profile::Medium, Submission::GpuIndirect) => {
                return Ok(VoxelRenderPreferences::gpu_indirect(fallback));
            }
            (Profile::Medium, Submission::Indirect) => VoxelPath::ComputeIndirect,
            (Profile::Medium, _) => VoxelPath::ComputeDirect,
            (_, Submission::Indirect | Submission::GpuIndirect) => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    "indirect submission requires --graphics medium",
                ));
            }
            _ => VoxelPath::VertexDirect,
        };
        Ok(VoxelRenderPreferences::new(path, fallback))
    }

    pub(crate) fn resolve_capture(self) -> clap::error::Result<VoxelRenderPreferences> {
        if matches!(self.submission, Submission::GpuIndirect) {
            return Err(clap::Error::raw(
                ErrorKind::ArgumentConflict,
                "gpu-indirect is experimental in view and benchmark only. Use --submission direct for rendering.",
            ));
        }
        self.resolve(VoxelFallback::RequireRequested)
    }

    pub(crate) fn labels(self) -> (&'static str, &'static str) {
        let profile = match self.graphics {
            Profile::Auto => "auto",
            Profile::Low => "low",
            Profile::Medium => "medium",
            #[cfg(feature = "visibility-probe")]
            Profile::High => "high",
        };
        let submission = match self.submission {
            Submission::Auto => "auto",
            Submission::Direct => "direct",
            Submission::Indirect => "indirect",
            Submission::GpuIndirect => "gpu-indirect",
        };
        (profile, submission)
    }
}
