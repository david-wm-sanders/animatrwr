//! Validate application modes before starting Bevy or discovering game assets.
use animatrwr::plugins::photographrwr::{PhotoRequest, Sampling, SkeletonMode};
use animatrwr::plugins::viewer::ViewerLanguage;
use bevy_voxel_anim::{RotationMethod, RotationSettings, TransportRange};
use clap::{Args, CommandFactory, Parser, error::ErrorKind};
use std::path::{Path, PathBuf};

const EXAMPLES: &str = "Examples:
  animatrwr --window-size 1280x720
  animatrwr --rwr-dir \"C:/Games/Running With Rifles\"
  animatrwr --list-packages
  animatrwr --check-package --package game/ww2_base
  animatrwr --check-package --package game/vanilla.winter --animations-from game/vanilla
  animatrwr --check-all-packages --asset-root \"scratch=D:/RWR mods/media/packages\"
  animatrwr --package game/vanilla.winter --animations-from game/vanilla
  animatrwr --benchmark --package game/ww2_base
  animatrwr --render --package workshop/2263465540/running_from_exterminatus --model am_commissar --animation 0 --output commissar.png
  animatrwr --benchmark --standard --partial-grid
  animatrwr --render --model soldier_agent_female --animation running --time 0.35 --output agent.png
  animatrwr --render --model costume_panda --animation running --sequence --fps 30 --output frames
  animatrwr --render --model costume_panda --sticks --output overlay.png
  animatrwr --render --model costume_panda --sticks-only --joint-markers --output skeleton.png
  animatrwr --render --all-models --output catalogue";

#[derive(Parser)]
#[command(group(clap::ArgGroup::new("stick_source").args(["render", "benchmark"])))]
#[command(group(clap::ArgGroup::new("stick_mode").args(["sticks", "sticks_only"])))]
#[command(version, about = "View and benchmark animated RWR voxel models", after_help = EXAMPLES)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch maps to a separate command-line flag"
)]
pub struct Cli {
    /// Override the discovered Running With Rifles installation directory.
    #[arg(long, value_name = "PATH")]
    pub rwr_dir: Option<PathBuf>,

    /// Start the interactive viewer in a resizable window (physical pixels).
    #[arg(long, value_name = "WIDTHxHEIGHT", value_parser = window_size,
        conflicts_with_all = ["benchmark", "render", "inventory"])]
    pub window_size: Option<(u32, u32)>,

    /// Viewer language tag. Defaults to the system language, falling back to en-GB.
    #[arg(long, value_name = "LOCALE", conflicts_with_all = ["render", "inventory"])]
    pub language: Option<ViewerLanguage>,

    /// Bone rotation for the viewer, LAB BENCH and Photographrwr.
    #[arg(long, value_parser = rotation_method,
        value_name = "shortest-arc|local-transport|corrected-slerp",
        default_value = "local-transport", conflicts_with = "inventory")]
    rotation: RotationMethod,

    /// Enable F6 and the Special button to cycle bone rotation in the interactive viewer.
    #[arg(long, conflicts_with_all = ["benchmark", "render", "inventory"])]
    pub show_rot_cycle: bool,

    /// Local transport transition in degrees from bind.
    #[arg(long, value_parser = transport_range, value_name = "LOW,HIGH",
        default_value = "150,175", conflicts_with = "inventory")]
    transport_range: TransportRange,

    /// Run the automated LAB BENCH benchmark.
    #[arg(long, conflicts_with = "render")]
    pub benchmark: bool,

    /// Run the Standard preset instead of Quick.
    #[arg(long, requires = "benchmark")]
    pub standard: bool,

    /// Benchmark a closer view of the grid.
    #[arg(long, requires = "benchmark")]
    pub partial_grid: bool,

    /// Overlay skeletons in LAB BENCH or bone-coloured sticks in a photograph.
    #[arg(long, requires = "stick_source")]
    pub sticks: bool,

    /// Export transparent PNGs with headless Photographrwr.
    #[arg(long, requires_all = ["subject", "output"])]
    pub render: bool,

    #[command(flatten, next_help_heading = "Package discovery")]
    pub packages: PackageArgs,

    #[command(flatten, next_help_heading = "Photographrwr")]
    photo: Photographrwr,
}

#[derive(Args)]
#[group(skip)]
#[command(group(clap::ArgGroup::new("inventory")
    .args(["list_packages", "check_package", "check_all_packages"])
    .conflicts_with_all(["benchmark", "standard", "partial_grid", "sticks", "render", "Photographrwr"])))]
pub struct PackageArgs {
    /// List packages and local animation availability without scanning model XML.
    #[arg(long, conflicts_with_all = ["package", "animations_from"])]
    pub list_packages: bool,

    /// Check a package against its local or explicitly selected animation library.
    #[arg(long, requires = "package")]
    pub check_package: bool,

    /// Check all local pairings, reporting packages that need a library.
    #[arg(long, conflicts_with_all = ["package", "animations_from"])]
    pub check_all_packages: bool,

    /// Qualified package key or unique folder name. Defaults to game/vanilla.
    #[arg(long, value_name = "KEY", value_parser = name)]
    pub package: Option<String>,

    /// Use the local animations of another package.
    #[arg(long, requires = "package", value_name = "KEY", value_parser = name)]
    pub animations_from: Option<String>,

    /// Replace automatic Workshop discovery with an item parent directory (repeatable).
    #[arg(long, value_name = "PATH")]
    pub workshop_dir: Vec<PathBuf>,

    /// Add a named directory of packages (repeatable).
    #[arg(long, value_name = "ALIAS=PATH", value_parser = asset_root)]
    pub asset_root: Vec<(String, PathBuf)>,
}

fn window_size(input: &str) -> Result<(u32, u32), &'static str> {
    const ERROR: &str = "expected positive pixel dimensions, for example 1280x720";
    let (width, height) = input.split_once(['x', 'X']).ok_or(ERROR)?;
    let pixels = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|&n| n > 0 && !s.starts_with('+'))
            .ok_or(ERROR)
    };
    Ok((pixels(width)?, pixels(height)?))
}

fn asset_root(input: &str) -> Result<(String, PathBuf), String> {
    let (alias, path) = input
        .split_once('=')
        .filter(|(alias, path)| !alias.trim().is_empty() && !path.is_empty())
        .ok_or("expected ALIAS=PATH, for example mods=D:/mods/media/packages")?;
    Ok((alias.into(), path.into()))
}

#[derive(Args)]
#[group(requires = "render")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch maps to a separate command-line flag"
)]
struct Photographrwr {
    /// Render just the bone-coloured skeleton against transparency.
    #[arg(long, requires = "render", conflicts_with = "benchmark")]
    sticks_only: bool,

    /// Draw a small sphere at each particle with --sticks or --sticks-only.
    #[arg(long, requires_all = ["stick_mode", "render"], conflicts_with = "benchmark")]
    joint_markers: bool,

    /// Select a model by file stem or exact XML path relative to models/.
    #[arg(long, group = "subject", value_parser = name)]
    model: Option<String>,

    /// Export one image per compatible model.
    #[arg(long, group = "subject", conflicts_with = "sequence")]
    all_models: bool,

    /// Animation clip name or numeric alias.
    #[arg(long, default_value = "still", value_parser = name)]
    animation: String,

    /// Playback time in seconds for a single pose.
    #[arg(long, default_value_t = 0.0, conflicts_with = "sequence")]
    time: f32,

    /// Export one numbered PNG per authored keyframe unless --fps is supplied.
    #[arg(long)]
    sequence: bool,

    /// Sample a sequence at this many frames per second of playback.
    #[arg(long, requires = "sequence")]
    fps: Option<f32>,

    /// PNG filename for a single shot, directory for sequences and catalogues.
    #[arg(long, value_name = "PATH")]
    output: Option<PathBuf>,

    /// Allow existing output files to be replaced.
    #[arg(long)]
    overwrite: bool,

    /// Image width in pixels.
    #[arg(long, default_value_t = 1024, value_parser = clap::value_parser!(u32).range(1..))]
    width: u32,

    /// Image height in pixels.
    #[arg(long, default_value_t = 1024, value_parser = clap::value_parser!(u32).range(1..))]
    height: u32,

    /// Horizontal orbit in degrees, from +Z towards +X for positive angles.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    yaw: f32,

    /// Vertical orbit in degrees. Positive angles raise the camera towards +Y.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    pitch: f32,

    /// Camera roll in degrees, positive clockwise from the photographer's view.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    roll: f32,

    /// Optical magnification at fixed distance, including with --distance. Above 1 may crop.
    #[arg(long, default_value_t = 1.0)]
    zoom: f32,

    /// Vertical field of view in degrees before zoom (0 to 180, exclusive). Automatic distance adjusts to fit.
    #[arg(long, default_value_t = 45.0)]
    fov: f32,

    /// Set positive orbit distance in world units. Bypasses fitting and ignores --padding.
    #[arg(long)]
    distance: Option<f32>,

    /// Orbit centre in world units. Defaults to the pose centre. Distance still fits unless specified.
    #[arg(long, value_name = "X,Y,Z", value_parser = target, allow_hyphen_values = true)]
    target: Option<[f32; 3]>,

    /// Minimum automatic margin per side before zoom, in percent (0 to below 50).
    #[arg(long, default_value_t = 5.0)]
    padding: f32,
}

fn rotation_method(s: &str) -> Result<RotationMethod, &'static str> {
    match s {
        "shortest-arc" => Ok(RotationMethod::ShortestArc),
        "local-transport" => Ok(RotationMethod::LocalTransport),
        "corrected-slerp" => Ok(RotationMethod::CorrectedSlerp),
        _ => Err("choose shortest-arc, local-transport or corrected-slerp"),
    }
}

fn transport_range(s: &str) -> Result<TransportRange, String> {
    let error = "expected LOW,HIGH in degrees, for example 150,175";
    let (low, high) = s.split_once(',').ok_or(error)?;
    TransportRange::new(
        low.trim().parse().map_err(|_| error)?,
        high.trim().parse().map_err(|_| error)?,
    )
    .map_err(|error| error.to_string())
}

impl Cli {
    pub fn rotation_settings(&self) -> RotationSettings {
        RotationSettings {
            method: self.rotation,
            range: self.transport_range,
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "Clap requires --output for --render before conversion"
    )]
    pub fn into_request(self) -> PhotoRequest {
        let p = self.photo;
        PhotoRequest {
            skeleton: if p.sticks_only {
                SkeletonMode::Only
            } else if self.sticks {
                SkeletonMode::Overlay
            } else {
                SkeletonMode::Disabled
            },
            joint_markers: p.joint_markers,
            model: p.model,
            animation: p.animation,
            sampling: if p.sequence {
                Sampling::Sequence { fps: p.fps }
            } else {
                Sampling::Pose(p.time)
            },
            output: p.output.expect("--render requires --output"),
            overwrite: p.overwrite,
            width: p.width,
            height: p.height,
            yaw: p.yaw,
            pitch: p.pitch,
            roll: p.roll,
            zoom: p.zoom,
            fov: p.fov,
            distance: p.distance,
            target: p.target,
            padding: p.padding,
        }
    }

    pub fn parse_validated() -> Self {
        let args = Self::parse();
        if args.render
            && let Err(message) = args.photo.validate()
        {
            Self::command()
                .error(ErrorKind::ValueValidation, message)
                .exit();
        }
        args
    }
}

fn name(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("provide a non-empty name".into());
    }
    Ok(value.to_owned())
}

fn target(value: &str) -> Result<[f32; 3], String> {
    let mut coordinates = value.split(',');
    let mut result = [0.0_f32; 3];
    for axis in &mut result {
        *axis = coordinates
            .next()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .ok_or("expected three finite coordinates, for example --target 0,28,-5")?;
    }
    if coordinates.next().is_some() {
        return Err("expected exactly three coordinates".into());
    }
    Ok(result)
}

impl Photographrwr {
    fn validate(&self) -> Result<(), String> {
        for (flag, value) in [
            ("time", Some(self.time)),
            ("fps", self.fps),
            ("zoom", Some(self.zoom)),
            ("distance", self.distance),
            ("yaw", Some(self.yaw)),
            ("pitch", Some(self.pitch)),
            ("roll", Some(self.roll)),
        ] {
            if value.is_some_and(|v| !v.is_finite()) {
                return Err(format!("--{flag} must be finite"));
            }
        }
        if self.time < 0.0 {
            return Err("--time must be zero or greater".into());
        }
        if self.fps.is_some_and(|fps| fps <= 0.0) {
            return Err("--fps must be positive".into());
        }
        if self.zoom <= 0.0 || self.distance.is_some_and(|distance| distance <= 0.0) {
            return Err("--zoom and --distance must be positive".into());
        }
        if !(self.fov > 0.0 && self.fov < 180.0) {
            return Err("--fov must be greater than 0 and less than 180 degrees".into());
        }
        if !(0.0..50.0).contains(&self.padding) {
            return Err("--padding must be at least 0 and less than 50 percent".into());
        }
        let output = self.output.as_deref().ok_or("--render requires --output")?;
        self.validate_output(output)
    }

    fn validate_output(&self, path: &Path) -> Result<(), String> {
        if path.as_os_str().is_empty() {
            return Err("--output requires a path".into());
        }
        let directory = if self.sequence || self.all_models {
            path
        } else {
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                return Err("--output must be a .png filename for a single photograph".into());
            }
            if path.is_dir() {
                return Err(format!(
                    "--output '{}' is a directory, expected a PNG file",
                    path.display()
                ));
            }
            if path
                .try_exists()
                .map_err(|e| format!("cannot access --output: {e}"))?
                && !self.overwrite
            {
                return Err(format!(
                    "'{}' already exists. Choose another path or use --overwrite",
                    path.display()
                ));
            }
            path.parent().unwrap_or_else(|| Path::new("."))
        };
        // Allow new directories, but an existing ancestor must be a directory.
        for parent in directory.ancestors().filter(|p| !p.as_os_str().is_empty()) {
            if parent
                .try_exists()
                .map_err(|e| format!("cannot access '{}': {e}", parent.display()))?
            {
                if !parent.is_dir() {
                    return Err(format!(
                        "--output requires a directory at '{}'",
                        parent.display()
                    ));
                }
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_options() {
        let parse =
            |s: &str| Cli::try_parse_from(std::iter::once("animatrwr").chain(s.split_whitespace()));
        assert_eq!(
            parse("").unwrap().rotation_settings(),
            RotationSettings::default()
        );
        assert!(!parse("").unwrap().show_rot_cycle);
        assert!(parse("--show-rot-cycle").unwrap().show_rot_cycle);
        for mode in [
            "",
            "--benchmark",
            "--render --model agent --output shot.png",
        ] {
            let initial = parse(mode).unwrap();
            assert_eq!(initial.rotation, RotationMethod::LocalTransport);
            assert_eq!(initial.transport_range.degrees(), (150., 175.));
            let old = parse(&format!("{mode} --rotation shortest-arc")).unwrap();
            assert_eq!(old.rotation, RotationMethod::ShortestArc);
            assert!(!old.show_rot_cycle);
            if !mode.is_empty() {
                assert!(parse(&format!("{mode} --show-rot-cycle")).is_err());
            }
            let opts = parse(&format!(
                "{mode} --rotation local-transport --transport-range 145,171.5"
            ))
            .unwrap();
            assert_eq!(opts.rotation, RotationMethod::LocalTransport);
            assert_eq!(opts.transport_range.degrees(), (145., 171.5));
            assert_eq!(
                parse(&format!("{mode} --rotation corrected-slerp"))
                    .unwrap()
                    .rotation,
                RotationMethod::CorrectedSlerp
            );
        }
        for invalid in [
            "0,0", "0,181", "175,150", "-1,90", "90", "1,2,3", "NaN,175", "120,inf",
        ] {
            assert!(parse(&format!("--transport-range={invalid}")).is_err());
        }
        assert!(parse("--rotation unknown").is_err());
        assert!(parse("--list-packages --rotation shortest-arc").is_err());
    }

    #[test]
    fn skeleton_options_respect_render_and_benchmark_modes() {
        let parse = |args: &str| {
            Cli::try_parse_from(std::iter::once("animatrwr").chain(args.split_whitespace()))
        };
        let shot = "--render --model agent --output shot.png";
        for (options, expected) in [
            ("", SkeletonMode::Disabled),
            ("--sticks", SkeletonMode::Overlay),
            ("--sticks-only", SkeletonMode::Only),
        ] {
            let request = parse(&format!("{shot} {options}")).unwrap().into_request();
            assert_eq!(request.skeleton, expected);
            assert!(!request.joint_markers);
            if expected != SkeletonMode::Disabled {
                for subject in ["--all-models", "--model agent --sequence"] {
                    let request = parse(&format!(
                        "--render {subject} --output frames {options} --joint-markers"
                    ))
                    .unwrap()
                    .into_request();
                    assert_eq!(request.skeleton, expected);
                    assert!(request.joint_markers);
                }
            }
        }
        assert!(parse("--benchmark --sticks").unwrap().sticks);
        for options in [
            "--sticks",
            "--sticks-only",
            "--benchmark --sticks-only",
            "--benchmark --sticks --joint-markers",
            "--list-packages --sticks",
            &format!("{shot} --sticks --sticks-only"),
            &format!("{shot} --joint-markers"),
        ] {
            assert!(parse(options).is_err(), "{options}");
        }
    }

    #[test]
    fn language_is_for_interactive_and_timed_viewers_only() {
        let parse = |args: &str| {
            Cli::try_parse_from(std::iter::once("animatrwr").chain(args.split_whitespace()))
        };
        assert!(parse("").unwrap().language.is_none());
        assert!(parse("--language EN_gb").is_ok());
        assert!(parse("--benchmark --language en-US").is_ok());
        for mode in [
            "--render --model agent --output shot.png",
            "--list-packages",
            "--check-package --package game/vanilla",
            "--check-all-packages",
        ] {
            assert!(parse(&format!("--language en-GB {mode}")).is_err());
        }
        let error = parse("--language fr").err().unwrap().to_string();
        assert!(error.contains("available languages") && error.contains("en-GB"));
    }

    #[test]
    fn window_size_is_only_for_interactive_startup() {
        let parse = |options: &str| {
            Cli::try_parse_from(std::iter::once("animatrwr").chain(options.split_whitespace()))
        };
        assert!(parse("").unwrap().window_size.is_none());
        assert_eq!(
            parse("--window-size 800x600 --package game/vanilla")
                .unwrap()
                .window_size,
            Some((800, 600))
        );
        for size in [
            "",
            "0x720",
            "800x0",
            "1x4294967296",
            "800",
            "3x4x5",
            "x64",
            "ax2",
            "3x-1",
        ] {
            assert!(parse(&format!("--window-size {size}")).is_err(), "{size}");
        }
        for mode in [
            "--benchmark",
            "--render --model agent --output shot.png",
            "--list-packages",
            "--check-package --package game/vanilla",
            "--check-all-packages",
        ] {
            assert!(
                parse(&format!("--window-size 800x600 {mode}")).is_err(),
                "{mode}"
            );
        }
    }

    #[test]
    fn render_requires_one_subject_and_compatible_sampling_options() {
        for options in [
            "--benchmark --model agent",
            "--model agent --all-models",
            "--all-models --sequence",
            "--model agent --fps 30",
            "--model agent --sequence --time 0",
            "--model agent --width 0",
            "--model agent --target 0,NaN,0",
            "",
        ] {
            let args = ["animatrwr", "--render", "--output", "shot.png"];
            assert!(
                Cli::try_parse_from(args.into_iter().chain(options.split_whitespace())).is_err(),
                "{options}"
            );
        }
    }

    #[test]
    fn validate_render_defaults_ranges_and_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("shot.png");
        let parse = |extra: &str| {
            let args = [
                "animatrwr",
                "--render",
                "--model",
                "agent",
                "--output",
                output.to_str().unwrap(),
            ];
            Cli::try_parse_from(args.into_iter().chain(extra.split_whitespace()))
                .unwrap()
                .photo
        };
        let defaults = parse("");
        defaults.validate().unwrap();
        assert_eq!((defaults.width, defaults.height), (1024, 1024));
        assert_eq!(defaults.animation, "still");
        assert_eq!((defaults.time, defaults.fov, defaults.zoom), (0., 45., 1.));
        for options in [
            "--zoom 0",
            "--distance inf",
            "--time NaN",
            "--padding 50",
            "--fov 180",
            "--sequence --fps 0",
        ] {
            assert!(parse(options).validate().is_err(), "{options}");
        }
        std::fs::write(&output, b"existing").unwrap();
        assert!(defaults.validate().is_err());
        parse("--overwrite").validate().unwrap();
    }
}
