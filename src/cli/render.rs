use super::common::{CharacterArgs, dimensions, finite, name, playback_time, target};
use animatrwr::plugins::photographrwr::{PhotoRequest, Sampling, SkeletonMode};
use clap::{Args, Subcommand, ValueEnum, error::ErrorKind};
use rwr_catalog::discovery::DiscoveryOptions;
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Subcommand)]
pub(super) enum Render {
    /// Capture one pose.
    #[command(
        after_help = "Example: animatrwr render shot soldier_agent_female -a running -t 0.35 --camera oblique -s 800x600 -o agent.png"
    )]
    Shot {
        /// Model stem or exact XML path relative to models/.
        #[arg(value_parser = name)]
        model: String,
        /// PNG filename.
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
        #[command(flatten)]
        pose: PoseArgs,
        #[command(flatten)]
        options: RenderArgs,
    },
    /// Save numbered frames for one complete clip.
    #[command(
        after_help = "Example: animatrwr render sequence costume_panda -a running --fps 30 -o frames"
    )]
    Sequence {
        /// Model stem or exact XML path relative to models/.
        #[arg(value_parser = name)]
        model: String,
        /// Directory for numbered PNG frames.
        #[arg(short, long, value_name = "DIR")]
        output: PathBuf,
        /// Sample playback at this rate. Defaults to authored keys.
        #[arg(long, value_name = "RATE", value_parser = positive)]
        fps: Option<f32>,
        #[command(flatten)]
        options: RenderArgs,
    },
    /// Capture one pose per compatible model.
    #[command(
        after_help = "Example: animatrwr render catalogue -p game/vanilla.winter --animations-from game/vanilla -o winter"
    )]
    Catalogue {
        /// Directory for one PNG per compatible model.
        #[arg(short, long, value_name = "DIR")]
        output: PathBuf,
        #[command(flatten)]
        pose: PoseArgs,
        #[command(flatten)]
        options: RenderArgs,
    },
}

#[derive(Debug, Args)]
pub(super) struct PoseArgs {
    /// Playback time in seconds.
    #[arg(short, long, value_name = "SECONDS", value_parser = playback_time, default_value_t = 0.0)]
    pub time: f32,
}

#[derive(Debug, Args)]
pub(super) struct RenderArgs {
    #[command(flatten)]
    pub character: CharacterArgs,

    /// Clip name or numeric alias.
    #[arg(short, long, value_name = "CLIP", default_value = "still", value_parser = name)]
    pub animation: String,

    /// Output dimensions in pixels.
    #[arg(short, long, value_name = "WIDTHxHEIGHT", default_value = "1024x1024", value_parser = dimensions)]
    pub size: (u32, u32),

    /// Allow existing output files to be replaced.
    #[arg(long)]
    pub overwrite: bool,

    /// Include a steady cyan selection glow. Requires a voxel model and High or Ultra.
    #[arg(long)]
    pub glow: bool,

    /// Include the bone-coloured skeleton.
    #[arg(long, value_enum, default_value_t = Skeleton::Off)]
    pub skeleton: Skeleton,

    /// Show joints with overlay or only.
    #[arg(long)]
    pub joint_markers: bool,

    #[command(flatten, next_help_heading = "Camera")]
    pub camera: CameraArgs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum Skeleton {
    Off,
    Overlay,
    Only,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum CameraPreset {
    /// From the front of the bind pose (+Z).
    Front,
    /// From behind the bind pose (-Z).
    Back,
    /// From the character's left in bind pose (+X).
    Left,
    /// From the character's right in bind pose (-X).
    Right,
    /// Directly overhead (+Y).
    Top,
    /// Elevated perspective at 45° yaw and 35.264° pitch.
    Oblique,
}

impl CameraPreset {
    const fn yaw_pitch(self) -> (f32, f32) {
        match self {
            Self::Front => (0., 0.),
            Self::Back => (180., 0.),
            Self::Left => (90., 0.),
            Self::Right => (-90., 0.),
            Self::Top => (0., 90.),
            Self::Oblique => (45., 35.264),
        }
    }
}

#[derive(Debug, Args)]
pub(super) struct CameraArgs {
    /// Starting view. Explicit --yaw and --pitch override their respective angles in any order.
    #[arg(long = "camera", value_enum, default_value_t = CameraPreset::Front)]
    preset: CameraPreset,

    /// Horizontal orbit in degrees, from +Z towards +X for positive angles.
    #[arg(long, allow_negative_numbers = true, value_parser = finite)]
    pub yaw: Option<f32>,

    /// Vertical orbit in degrees. Positive angles raise the camera towards +Y.
    #[arg(long, allow_negative_numbers = true, value_parser = finite)]
    pub pitch: Option<f32>,

    /// Camera roll in degrees, positive clockwise from the photographer's view.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true, value_parser = finite)]
    pub roll: f32,

    /// Optical magnification at fixed distance, including with --distance. Above 1 may crop.
    #[arg(long, default_value_t = 1.0, value_parser = positive)]
    pub zoom: f32,

    /// Vertical field of view in degrees before zoom (0 to 180, exclusive). Automatic distance adjusts to fit.
    #[arg(long, default_value_t = 45.0, value_parser = field_of_view)]
    pub fov: f32,

    /// Set positive orbit distance in world units. Bypasses fitting and ignores --padding.
    #[arg(long, value_parser = positive)]
    pub distance: Option<f32>,

    /// Orbit centre in world units. Defaults to the pose centre. Distance still fits unless specified.
    #[arg(long, value_name = "X,Y,Z", value_parser = target, allow_hyphen_values = true)]
    pub target: Option<[f32; 3]>,

    /// Minimum automatic margin per side before zoom, in percent (0 to below 50).
    #[arg(long, default_value_t = 5.0, value_parser = margin)]
    pub padding: f32,
}

fn positive(input: &str) -> Result<f32, &'static str> {
    let value = finite(input)?;
    (value > 0.)
        .then_some(value)
        .ok_or("expected a positive number")
}

fn field_of_view(input: &str) -> Result<f32, &'static str> {
    let value = finite(input)?;
    (value > 0. && value < 180.)
        .then_some(value)
        .ok_or("expected an angle greater than 0 and less than 180 degrees")
}

fn margin(input: &str) -> Result<f32, &'static str> {
    let value = finite(input)?;
    (0.0..50.)
        .contains(&value)
        .then_some(value)
        .ok_or("expected at least 0 and less than 50 percent")
}

impl Render {
    pub(super) fn into_request(
        self,
        discovery: DiscoveryOptions,
    ) -> clap::error::Result<super::Request> {
        let (model, output, sampling, options) = match self {
            Self::Shot {
                model,
                output,
                pose,
                options,
            } => (Some(model), output, Sampling::Pose(pose.time), options),
            Self::Sequence {
                model,
                output,
                fps,
                options,
            } => (Some(model), output, Sampling::Sequence { fps }, options),
            Self::Catalogue {
                output,
                pose,
                options,
            } => (None, output, Sampling::Pose(pose.time), options),
        };
        let skeleton = match options.skeleton {
            Skeleton::Off if options.joint_markers => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    "--joint-markers requires --skeleton overlay or --skeleton only",
                ));
            }
            Skeleton::Off => SkeletonMode::Disabled,
            Skeleton::Overlay => SkeletonMode::Overlay,
            Skeleton::Only => SkeletonMode::Only,
        };
        let preferences = options.character.graphics.resolve_capture()?;
        let ultra = options.character.graphics.ultra();
        if options.glow
            && (skeleton == SkeletonMode::Only || !(ultra || preferences.compacts_voxels()))
        {
            return Err(clap::Error::raw(
                ErrorKind::ArgumentConflict,
                "--glow requires a voxel model and --graphics auto, high or ultra",
            ));
        }
        let single_file = model.is_some() && matches!(sampling, Sampling::Pose(_));
        validate_output(&output, single_file, options.overwrite)
            .map_err(|error| clap::Error::raw(ErrorKind::ValueValidation, error))?;
        let (package, rotation) = options.character.into_settings(discovery);
        let camera = options.camera;
        let (yaw, pitch) = camera.preset.yaw_pitch();
        let photo = PhotoRequest {
            glow: options.glow,
            model,
            animation: options.animation,
            sampling,
            output,
            overwrite: options.overwrite,
            skeleton,
            joint_markers: options.joint_markers,
            width: options.size.0,
            height: options.size.1,
            yaw: camera.yaw.unwrap_or(yaw),
            pitch: camera.pitch.unwrap_or(pitch),
            roll: camera.roll,
            zoom: camera.zoom,
            fov: camera.fov,
            distance: camera.distance,
            target: camera.target,
            padding: camera.padding,
        };
        Ok(super::Request::Render {
            ultra,
            preferences,
            package,
            photo,
            rotation,
        })
    }
}

#[derive(Debug, thiserror::Error)]
enum OutputError {
    #[error("--output must be a .png filename for a single photograph")]
    Filename,
    #[error("--output '{0}' is a directory, expected a PNG file")]
    Directory(PathBuf),
    #[error("'{0}' already exists. Choose another path or use --overwrite")]
    Existing(PathBuf),
    #[error("--output requires a directory at '{0}'")]
    Parent(PathBuf),
    #[error("cannot access '{path}': {source}")]
    Access { path: PathBuf, source: io::Error },
}

fn validate_output(path: &Path, single_file: bool, overwrite: bool) -> Result<(), OutputError> {
    if single_file
        && !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return Err(OutputError::Filename);
    }
    // New directories are fine. Check the closest existing ancestor without
    // creating anything. Numbered and catalogue filenames are checked once known.
    for entry in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => {
                return Err(OutputError::Access {
                    path: entry.into(),
                    source,
                });
            }
        };
        if single_file && entry == path {
            if metadata.is_dir() {
                return Err(OutputError::Directory(path.into()));
            }
            if !overwrite {
                return Err(OutputError::Existing(path.into()));
            }
        } else if !metadata.is_dir() {
            return Err(OutputError::Parent(entry.into()));
        }
        break;
    }
    Ok(())
}
