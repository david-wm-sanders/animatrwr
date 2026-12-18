//! Host policy shared by the CLI and the outline comparison executable.
use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences};
use clap::{Args, ValueEnum, error::ErrorKind};

#[derive(Clone, Copy, Debug, Default, Args)]
pub(crate) struct GraphicsArgs {
    /// Auto and low use vertex skinning. Medium requests compute skinning.
    #[arg(long,value_enum,default_value_t=Profile::Auto,help_heading="Graphics")]
    graphics: Profile,
    /// Auto uses direct draws. CPU-built indirect draws require --graphics medium.
    #[arg(long,value_enum,default_value_t=Submission::Auto,help_heading="Graphics")]
    submission: Submission,
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum Profile {
    #[default]
    Auto,
    Low,
    Medium,
}
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum Submission {
    #[default]
    Auto,
    Direct,
    Indirect,
}

impl GraphicsArgs {
    pub(crate) fn resolve(
        self,
        fallback: VoxelFallback,
    ) -> clap::error::Result<VoxelRenderPreferences> {
        let path = match (self.graphics, self.submission) {
            (Profile::Medium, Submission::Indirect) => VoxelPath::ComputeIndirect,
            (Profile::Medium, _) => VoxelPath::ComputeDirect,
            (_, Submission::Indirect) => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    "indirect submission requires --graphics medium --submission indirect",
                ));
            }
            _ => VoxelPath::VertexDirect,
        };
        Ok(VoxelRenderPreferences::new(path, fallback))
    }

    pub(crate) fn labels(self) -> (&'static str, &'static str) {
        let profile = match self.graphics {
            Profile::Auto => "auto",
            Profile::Low => "low",
            Profile::Medium => "medium",
        };
        let submission = match self.submission {
            Submission::Auto => "auto",
            Submission::Direct => "direct",
            Submission::Indirect => "indirect",
        };
        (profile, submission)
    }
}
