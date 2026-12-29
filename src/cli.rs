//! Parse the requested task before starting discovery or Bevy.
mod benchmark;
mod common;
mod graphics;
mod packages;
mod render;
#[cfg(test)]
mod tests;
mod view;

use animatrwr::plugins::photographrwr::PhotoRequest;
use bevy_voxel_anim::RotationSettings;
use clap::{
    Args, CommandFactory, FromArgMatches, Parser, Subcommand,
    error::{ContextKind, ContextValue, ErrorKind},
    parser::ValueSource,
};
pub(crate) use packages::Packages;
use rwr_catalog::{discovery::DiscoveryOptions, integration::PackageRequest};

/// Ready for dispatch without touching an installation or initialising Bevy.
#[derive(Debug)]
pub(crate) enum Request {
    Viewer(crate::ViewerRequest),
    Packages(DiscoveryOptions, Packages),
    Render {
        ultra: bool,
        package: PackageRequest,
        photo: PhotoRequest,
        rotation: RotationSettings,
        preferences: bevy_voxel_anim::VoxelRenderPreferences,
    },
}

#[cfg(test)]
pub(crate) fn parse_from(
    args: impl IntoIterator<Item = impl Into<std::ffi::OsString> + Clone>,
) -> clap::error::Result<Request> {
    parse_with_root(args, || None)
}

pub(crate) fn parse_with_root(
    args: impl IntoIterator<Item = impl Into<std::ffi::OsString> + Clone>,
    preferences_dir: impl FnOnce() -> Option<std::path::PathBuf>,
) -> clap::error::Result<Request> {
    let (discovery, command) = CommandLine::parse_args(args)?;
    match command {
        Command::View { model, options } => options
            .into_request(discovery, model, preferences_dir)
            .map(Request::Viewer),
        Command::Benchmark(benchmark) => benchmark.into_request(discovery).map(Request::Viewer),
        Command::Packages(task) => Ok(Request::Packages(discovery, task)),
        Command::Render(task) => task.into_request(discovery),
    }
}

#[derive(Debug, Parser)]
#[command(
    version,
    about = "View, benchmark and export animated RWR characters",
    after_help = "Without a command, viewer options work directly. See 'animatrwr view --help'.\n  animatrwr --window-size 1280x720\n  animatrwr render --help"
)]
struct CommandLine {
    #[command(flatten)]
    viewer: view::ViewArgs,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Open the interactive viewer (default).
    #[command(
        after_help = "Examples:\n  animatrwr view costume_panda -a running --paused -t 0.35\n  animatrwr view --window-size 1280x720\n  animatrwr view -p game/vanilla.winter --animations-from game/vanilla"
    )]
    View {
        /// Model stem or exact XML path relative to models/.
        #[arg(value_parser = common::name)]
        model: Option<String>,
        #[command(flatten)]
        options: view::ViewArgs,
    },
    /// Measure LAB BENCH playback and transitions.
    #[command(visible_aliases = ["bench", "lab"],
        after_help = "Requires a looping running clip. Defaults to an 800x600 window.\n  animatrwr bench --preset standard --grid partial\n  animatrwr lab --headless --skeleton overlay")]
    Benchmark(benchmark::BenchmarkArgs),
    /// List packages or check compatibility.
    #[command(subcommand)]
    Packages(Packages),
    /// Export transparent PNGs with Photographrwr.
    #[command(subcommand)]
    Render(render::Render),
}

impl CommandLine {
    fn tree() -> clap::Command {
        // Clap propagates the deepest occurrence of a global argument, even
        // for Append. Collect discovery options at each level in order.
        fn with_roots(command: clap::Command) -> clap::Command {
            common::Roots::augment_args(command).mut_subcommands(with_roots)
        }
        // The root's own options are viewer shorthand. Document them on view.
        with_roots(Self::command().mut_args(|arg| arg.hide(true)))
    }

    fn parse_args(
        args: impl IntoIterator<Item = impl Into<std::ffi::OsString> + Clone>,
    ) -> clap::error::Result<(DiscoveryOptions, Command)> {
        let mut tree = Self::tree();
        let mut matches = tree.try_get_matches_from_mut(args).map_err(command_hint)?;
        // Remove discovery first. Any remaining explicit option belongs to
        // bare viewing, even if its value happens to equal the default.
        let roots = common::Roots::from_arg_matches_mut(&mut matches)?;
        let shorthand = tree.get_arguments().find(|arg| {
            matches.value_source(arg.get_id().as_str()) == Some(ValueSource::CommandLine)
        });
        if let (Some(command), Some(arg)) = (matches.subcommand_name(), shorthand) {
            let message = format!(
                "'{arg}' cannot precede '{command}'. Use 'animatrwr view {arg}' or see 'animatrwr {command} --help'."
            );
            return Err(tree.error(ErrorKind::ArgumentConflict, message));
        }
        let mut discovery = DiscoveryOptions {
            rwr_dir: roots.rwr_dir,
            workshop_dirs: roots.workshop_dir,
            asset_roots: roots.asset_root,
        };
        let mut level = &matches;
        while let Some((_, child)) = level.subcommand() {
            let roots = common::Roots::from_arg_matches(child)?;
            if let Some(dir) = roots.rwr_dir
                && discovery.rwr_dir.replace(dir).is_some()
            {
                return Err(tree.error(
                    ErrorKind::ArgumentConflict,
                    "--rwr-dir cannot be used multiple times",
                ));
            }
            discovery.workshop_dirs.extend(roots.workshop_dir);
            discovery.asset_roots.extend(roots.asset_root);
            level = child;
        }
        let cli = Self::from_arg_matches_mut(&mut matches)?;
        Ok((
            discovery,
            cli.command.unwrap_or(Command::View {
                model: None,
                options: cli.viewer,
            }),
        ))
    }
}

fn command_hint(error: clap::Error) -> clap::Error {
    let hint = match (error.kind(), error.get(ContextKind::InvalidArg)) {
        (ErrorKind::UnknownArgument, Some(ContextValue::String(flag)))
            if matches!(flag.as_str(), "--window-size" | "--show-rot-cycle") =>
        {
            format!("For the interactive viewer, use 'animatrwr view {flag}'")
        }
        (ErrorKind::UnknownArgument, Some(ContextValue::String(flag))) => {
            let replacement = match flag.as_str() {
                "--benchmark" => "benchmark",
                "--standard" => "benchmark --preset standard",
                "--partial-grid" => "benchmark --grid partial",
                "--list-packages" => "packages list",
                "--check-package" => "packages check <KEY>",
                "--check-all-packages" => "packages check-all",
                "--render" => "render --help",
                "--model" => "render shot <MODEL>",
                "--sequence" => "render sequence <MODEL>",
                "--all-models" => "render catalogue",
                "--width" | "--height" => {
                    return suggest(error, "Use '--size WIDTHxHEIGHT', for example '-s 800x600'");
                }
                "--sticks" => return suggest(error, "Use '--skeleton overlay'"),
                "--sticks-only" => return suggest(error, "Use '--skeleton only'"),
                "--time" | "-t" => "render shot <MODEL> --time <SECONDS>",
                _ => return error,
            };
            format!("Use 'animatrwr {replacement}'")
        }
        (ErrorKind::MissingRequiredArgument, Some(ContextValue::Strings(missing)))
            if missing.iter().any(|arg| arg == "<KEY>") =>
        {
            "Find a package key with 'animatrwr packages list'".to_owned()
        }
        _ => return error,
    };
    suggest(error, &hint)
}

fn suggest(mut error: clap::Error, hint: &str) -> clap::Error {
    // Clap can build the usage line around its guessed flag, e.g. --help
    // for --check-all-packages. Prefer the known replacement in that case.
    if error.remove(ContextKind::SuggestedArg).is_some() {
        error.remove(ContextKind::Usage);
    }
    error.insert(
        ContextKind::Suggested,
        ContextValue::StyledStrs(vec![hint.to_owned().into()]),
    );
    error
}
