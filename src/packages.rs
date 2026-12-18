//! Package commands return before window, renderer or asset server setup.
use crate::cli::Packages;
use rwr_catalog::{
    CompatibilityError, DiscoveredPackage, DiscoveryError, PackageIndex, PackageKey,
    SelectionError,
    discovery::{DiscoveryOptions, PackageOrigin},
    integration::{PackageCheck, check_package},
};

#[derive(Debug, thiserror::Error)]
pub(crate) enum PackageError {
    #[error("{0}")]
    Discovery(#[from] DiscoveryError),
    #[error("{0}")]
    Selection(#[from] SelectionError),
    #[error("{0}")]
    Compatibility(#[from] CompatibilityError),
    #[error("No packages found. Supply --rwr-dir, --workshop-dir or --asset-root.")]
    EmptyInventory,
    #[error("Package '{0}' requires --animations-from <package>.")]
    LibraryRequired(PackageKey),
    #[error("No character candidates in '{0}'.")]
    NoCharacters(PackageKey),
    #[error("Package '{0}' has rejected models.")]
    Rejected(PackageKey),
    #[error("Some package checks failed or rejected models.")]
    BatchFailed,
}

pub(crate) fn run(discovery: &DiscoveryOptions, command: Packages) -> Result<(), PackageError> {
    let index = PackageIndex::new(&discovery.discover()?)?;
    if index.packages().is_empty() {
        return Err(PackageError::EmptyInventory);
    }
    match command {
        Packages::List => {
            list(&index);
            Ok(())
        }
        Packages::Check {
            key,
            animations_from,
        } => {
            let package = index.package(&key)?;
            let library = animations_from
                .as_deref()
                .map(|key| index.package(key))
                .transpose()?;
            match report(package, library)? {
                Status::Compatible => Ok(()),
                Status::LibraryRequired => Err(PackageError::LibraryRequired(package.key.clone())),
                Status::NoCharacters => Err(PackageError::NoCharacters(package.key.clone())),
                Status::Partial | Status::Failed => {
                    Err(PackageError::Rejected(package.key.clone()))
                }
            }
        }
        Packages::CheckAll => batch(&index),
    }
}

#[expect(clippy::print_stdout, reason = "Package reports are CLI output")]
fn list(index: &PackageIndex) {
    println!("Key\tOrigin\tDisplay name\tModels directory\tLocal animations");
    for package in index.packages() {
        let origin = match &package.directory.origin {
            PackageOrigin::Game => "Game".to_owned(),
            PackageOrigin::Workshop { item_id } => format!("Workshop {item_id}"),
            PackageOrigin::Named { alias } => format!("Named ({alias})"),
        };
        let label = package
            .display_name()
            .unwrap_or_else(|| package.key.name().to_owned());
        let models = if package.directory.has_models {
            "yes"
        } else {
            "no"
        };
        let library = match package.local_animations() {
            Ok(Some(_)) => "yes",
            Ok(None) => "no",
            Err(reason) => {
                eprintln!("warning: {reason}");
                "unresolved"
            }
        };
        println!("{}\t{origin}\t{label}\t{models}\t{library}", package.key);
    }
}

#[derive(Clone, Copy)]
enum Status {
    Compatible,
    Partial,
    Failed,
    LibraryRequired,
    NoCharacters,
}

#[expect(clippy::print_stdout, reason = "Package reports are CLI output")]
fn report(
    package: &DiscoveredPackage,
    library: Option<&DiscoveredPackage>,
) -> Result<Status, CompatibilityError> {
    let key = &package.key;
    match check_package(package, library)? {
        PackageCheck::NoCharacters => {
            println!("{key}  No character models");
            Ok(Status::NoCharacters)
        }
        PackageCheck::LibraryRequired => {
            println!("{key}  Library required");
            Ok(Status::LibraryRequired)
        }
        PackageCheck::Checked(report) => {
            let rejected = report.rejected.len();
            let accepted = report.candidates - rejected;
            let (status, label) = if rejected == 0 {
                (Status::Compatible, "Compatible")
            } else if accepted == 0 {
                (Status::Failed, "Failed")
            } else {
                (Status::Partial, "Partially compatible")
            };
            let origin = if library.is_some() {
                "explicit"
            } else {
                "local"
            };
            println!(
                "{key}  {label}  |  {} ({origin}), {} clips, {} particles  |  {} candidates, {accepted} accepted, {rejected} rejected",
                library.unwrap_or(package).key,
                report.clips,
                report.particles,
                report.candidates
            );
            for (path, reason) in report.rejected {
                eprintln!("{key}: rejected {}: {reason}", path.display());
            }
            Ok(status)
        }
    }
}

#[expect(clippy::print_stdout, reason = "Package reports are CLI output")]
fn batch(index: &PackageIndex) -> Result<(), PackageError> {
    let (mut compatible, mut partial, mut failed, mut missing, mut empty) = (0, 0, 0, 0, 0);
    for package in index.packages() {
        match index
            .package(package.key.as_str())
            .map_err(CompatibilityError::from)
            .and_then(|p| report(p, None))
        {
            Ok(Status::Compatible) => compatible += 1,
            Ok(Status::Partial) => partial += 1,
            Ok(Status::Failed) => failed += 1,
            Ok(Status::LibraryRequired) => missing += 1,
            Ok(Status::NoCharacters) => empty += 1,
            Err(error) => {
                println!("{}  Failed", package.key);
                eprintln!("{error}");
                failed += 1;
            }
        }
    }
    println!(
        "{} packages: {compatible} compatible, {partial} partially compatible, {failed} failed, {missing} library required, {empty} no character models",
        index.packages().len()
    );
    if failed + partial > 0 {
        Err(PackageError::BatchFailed)
    } else {
        Ok(())
    }
}
