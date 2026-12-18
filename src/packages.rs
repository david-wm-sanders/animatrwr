//! Package commands return before window, renderer or asset server setup.
use crate::cli::PackageArgs;
use rwr_catalog::{
    DiscoveredPackage, PackageIndex,
    discovery::{DiscoveryOptions, PackageOrigin},
    integration::{PackageCheck, check_package},
};
use std::path::PathBuf;

pub fn run(args: PackageArgs, rwr_dir: Option<PathBuf>) -> Result<(), String> {
    let roots = DiscoveryOptions {
        rwr_dir,
        workshop_dirs: args.workshop_dir,
        asset_roots: args.asset_root,
    }
    .discover()
    .map_err(|error| error.to_string())?;
    let index = PackageIndex::new(&roots).map_err(|error| error.to_string())?;
    if index.packages().is_empty() {
        return Err("No packages found. Supply --rwr-dir, --workshop-dir or --asset-root.".into());
    }
    if args.list_packages {
        list(&index);
        return Ok(());
    }
    if let Some(key) = args.package {
        let package = index.package(&key).map_err(|error| error.to_string())?;
        let library = args
            .animations_from
            .as_deref()
            .map(|key| index.package(key))
            .transpose()
            .map_err(|error| error.to_string())?;
        return match report(package, library)? {
            Status::Compatible => Ok(()),
            Status::LibraryRequired => Err(format!(
                "Package '{}' requires --animations-from <package>.",
                package.key
            )),
            Status::NoCharacters => Err(format!("No character candidates in '{}'.", package.key)),
            _ => Err(format!("Package '{}' has rejected models.", package.key)),
        };
    }
    batch(&index)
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
) -> Result<Status, String> {
    let key = &package.key;
    match check_package(package, library).map_err(|error| error.to_string())? {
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
fn batch(index: &PackageIndex) -> Result<(), String> {
    let (mut compatible, mut partial, mut failed, mut missing, mut empty) = (0, 0, 0, 0, 0);
    for package in index.packages() {
        match index
            .package(package.key.as_str())
            .map_err(|error| error.to_string())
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
        Err("Some package checks failed or rejected models.".into())
    } else {
        Ok(())
    }
}
