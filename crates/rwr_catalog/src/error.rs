//! Catalogue failures shared by standalone tools and the optional Bevy integration.
use crate::PackageKey;
use std::{
    io,
    path::{PathBuf, StripPrefixError},
};
use thiserror::Error;

fn paths(candidates: &[PathBuf]) -> String {
    candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Failure to locate or safely traverse a physical root or package.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum DiscoveryError {
    #[error("RWR installation not found. Pass --rwr-dir <path> to set it manually")]
    InstallationNotFound,
    #[error("Invalid {option} '{}': {source}", path.display())]
    InvalidRoot {
        option: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    #[error("Invalid --rwr-dir '{}': cannot access media/packages: {source}", path.display())]
    PackagesDirectory { path: PathBuf, source: io::Error },
    #[error("Invalid or duplicate --asset-root alias '{0}'")]
    InvalidAlias(String),
    #[error("Aliases '{first}' and '{second}' refer to the same root {}", path.display())]
    DuplicateRoot {
        first: String,
        second: String,
        path: PathBuf,
    },
    #[error("Cannot enumerate packages: {0}")]
    Enumerate(#[from] io::Error),
    #[error("Could not scan RWR models under '{}': {source}", root.display())]
    ScanModels { root: PathBuf, source: io::Error },
    #[error("Could not scan RWR animations under '{}': {source}", root.display())]
    ScanAnimations { root: PathBuf, source: io::Error },
    #[error("Missing soldier_animations.xml under '{}'", .0.display())]
    MissingAnimations(PathBuf),
    #[error("Ambiguous soldier_animations.xml: {}", paths(.candidates))]
    AmbiguousAnimations { candidates: Vec<PathBuf> },
    #[error("Cannot access package '{package}': {source}")]
    PackageAccess {
        package: PackageKey,
        source: io::Error,
    },
    #[error("Cannot scan models in '{package}': {source}")]
    PackageScan {
        package: PackageKey,
        source: io::Error,
    },
    #[error("Asset '{}' is outside root '{}'", path.display(), root.display())]
    OutsideRoot {
        path: PathBuf,
        root: PathBuf,
        source: StripPrefixError,
    },
}

/// One physical match, with its primary key first and any aliases in discovery order.
#[derive(Debug, PartialEq, Eq)]
pub struct PackageCandidate {
    pub keys: Vec<PackageKey>,
    pub path: PathBuf,
}

fn choices(candidates: &[PackageCandidate]) -> String {
    candidates
        .iter()
        .map(|candidate| {
            let keys = candidate
                .keys
                .iter()
                .map(PackageKey::as_str)
                .collect::<Vec<_>>()
                .join(" or ");
            format!("{keys} ({})", candidate.path.display())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Failure to resolve a requested package, animation library, model or clip.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SelectionError {
    #[error("{0}")]
    Discovery(#[from] DiscoveryError),
    #[error("No discovered package matches '{0}'")]
    PackageNotFound(String),
    #[error("--animations-from requires --package")]
    PackageRequired,
    #[error("Unregistered asset root '{}'", .0.display())]
    UnregisteredRoot(PathBuf),
    #[error("Ambiguous package '{selector}': {}. Use a qualified key, narrow --workshop-dir or assign a named --asset-root.", choices(.candidates))]
    AmbiguousPackage {
        selector: String,
        candidates: Vec<PackageCandidate>,
    },
    #[error(
        "Package '{0}' has no local soldier_animations.xml. Choose a library with --animations-from <package>."
    )]
    MissingLibrary(PackageKey),
    #[error("No character candidates in '{0}'")]
    NoCharacters(PackageKey),
    #[error("No discovered model matches '{0}'")]
    ModelNotFound(String),
    #[error("Ambiguous model '{name}': {}", paths(.candidates))]
    AmbiguousModel {
        name: String,
        candidates: Vec<PathBuf>,
    },
    #[error("Animation '{0}' was not found")]
    ClipNotFound(String),
    #[error("Ambiguous animation '{name}': {}", .candidates.join(", "))]
    AmbiguousClip {
        name: String,
        candidates: Vec<String>,
    },
}

/// Failure to read or validate a selected pair or check an entire package.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CompatibilityError {
    #[error("{0}")]
    Selection(#[from] SelectionError),
    #[error("{0}")]
    Discovery(#[from] DiscoveryError),
    #[error("{package}: {count} unreadable XML files in models directory")]
    UnreadableModels { package: PackageKey, count: usize },
    #[error("Cannot read '{}' in '{package}': {source}", path.display())]
    Read {
        package: PackageKey,
        path: PathBuf,
        source: io::Error,
    },
    #[error("Invalid animations in '{package}' ({}): {source}", path.display())]
    InvalidAnimations {
        package: PackageKey,
        path: PathBuf,
        source: rwr_data::Error,
    },
    #[error("Invalid model in '{package}' ({}): {source}", path.display())]
    InvalidModel {
        package: PackageKey,
        path: PathBuf,
        source: rwr_data::Error,
    },
    #[error(
        "Incompatible model '{name}' in '{package}': {actual} particles, '{library}' requires {required}"
    )]
    Incompatible {
        name: String,
        package: PackageKey,
        library: PackageKey,
        actual: usize,
        required: usize,
    },
}
