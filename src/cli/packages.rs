use super::common::name;
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub(crate) enum Packages {
    /// List packages and local animation availability.
    List,
    /// Validate one package and its animation library.
    #[command(
        after_help = "Find a key with 'animatrwr packages list'.\n  animatrwr packages check game/vanilla\n  animatrwr packages check game/vanilla.winter --animations-from game/vanilla"
    )]
    Check {
        /// Qualified package key or unique folder name.
        #[arg(value_parser = name)]
        key: String,

        /// Override local animations or supply a missing library.
        #[arg(long, value_name = "KEY", value_parser = name)]
        animations_from: Option<String>,
    },
    /// Check every local pairing. Missing libraries and empty packages are counted separately.
    CheckAll,
}
