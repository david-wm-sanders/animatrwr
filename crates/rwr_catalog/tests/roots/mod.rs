use super::fixtures::PackageTree;
use rwr_catalog::DiscoveryError;
use rwr_catalog::discovery::{DiscoveryOptions, PackageOrigin};
use std::{fs, path::PathBuf};

#[test]
fn packages_span_libraries_without_requiring_an_app_manifest_for_mods() {
    let tree = PackageTree::new();
    fs::create_dir_all(tree.install.join("media/packages/vanilla/packages/nested")).unwrap();
    fs::create_dir_all(tree.workshop.join("not-an-id/media/packages/ignored")).unwrap();
    fs::create_dir_all(tree.workshop.join("102/no-packages")).unwrap();
    let roots = DiscoveryOptions::default()
        .discover_from_steam(Some(&tree.primary))
        .unwrap();
    assert_eq!(roots.install, Some(tree.install.canonicalize().unwrap()));
    assert_eq!(roots.workshop_dirs, [tree.workshop.canonicalize().unwrap()]);
    let packages = roots.packages().unwrap();
    let names: Vec<_> = packages
        .iter()
        .map(|p| p.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["vanilla", "vanilla.winter", "expedition", "terrain"]
    );
    assert_eq!(packages[1].origin, PackageOrigin::Game);
    assert!(packages[1].has_models);
    assert_eq!(
        packages[2].origin,
        PackageOrigin::Workshop {
            item_id: "101".into()
        }
    );
    assert_eq!(packages[2].origin, packages[3].origin);
    assert!(packages[3].has_maps && !packages[3].has_models);
}

#[test]
fn explicit_game_limits_automatic_workshop_and_explicit_workshop_replaces_it() {
    let tree = PackageTree::new();
    let local = tree.primary.join("steamapps/workshop/content/270150");
    fs::create_dir_all(&local).unwrap();
    let mut options = DiscoveryOptions {
        rwr_dir: Some(tree.install),
        ..Default::default()
    };
    let roots = options.discover_from_steam(Some(&tree.primary)).unwrap();
    assert_eq!(roots.workshop_dirs, [local.canonicalize().unwrap()]);
    options.workshop_dirs = vec![tree.workshop.clone(), tree.workshop.join(".")];
    let roots = options.discover_from_steam(None).unwrap();
    assert_eq!(roots.workshop_dirs, [tree.workshop.canonicalize().unwrap()]);
}

#[test]
fn standalone_roots_and_bad_overrides_are_distinct_from_absent_steam() {
    let tree = PackageTree::new();
    let mut options = DiscoveryOptions::default();
    assert!(
        options
            .discover_from_steam(None)
            .unwrap()
            .packages()
            .unwrap()
            .is_empty()
    );
    options
        .asset_roots
        .push(("lab".into(), tree.manual.clone()));
    let roots = options.discover_from_steam(None).unwrap();
    assert!(roots.install.is_none());
    let packages = roots.packages().unwrap();
    assert_eq!(packages.len(), 1);
    assert_eq!(
        packages[0].origin,
        PackageOrigin::Named {
            alias: "lab".into()
        }
    );
    assert!(packages[0].has_models);
    for alias in ["LAB", "Game", "workSHOP", "../other", "a\\b", ""] {
        options
            .asset_roots
            .push((alias.into(), tree.workshop.clone()));
        assert!(
            matches!(options.discover_from_steam(None), Err(DiscoveryError::InvalidAlias(value)) if value == alias)
        );
        options.asset_roots.pop();
    }
    options.workshop_dirs.push(tree.manual.join("missing"));
    assert!(matches!(
        options.discover_from_steam(None),
        Err(DiscoveryError::InvalidRoot {
            option: "--workshop-dir",
            ..
        })
    ));
    options.workshop_dirs.clear();
    options.rwr_dir = Some(tree.manual);
    assert!(matches!(
        options.discover_from_steam(None),
        Err(DiscoveryError::PackagesDirectory { .. })
    ));
}

#[test]
fn unsafe_manifest_cannot_redirect_game_lookup_or_hide_workshop() {
    let tree = PackageTree::new();
    let manifest = tree.primary.join("steamapps/appmanifest_270150.acf");
    for dir in [
        "../common/RunningWithRifles",
        r"..\\common\\RunningWithRifles",
        &tree.install.to_string_lossy().replace('\\', "/"),
    ] {
        fs::write(
            &manifest,
            format!(r#""AppState" {{ "installdir" "{dir}" }}"#),
        )
        .unwrap();
        let roots = DiscoveryOptions::default()
            .discover_from_steam(Some(&tree.primary))
            .unwrap();
        assert!(roots.install.is_none());
        assert_eq!(roots.packages().unwrap().len(), 2);
    }
}

#[test]
fn primary_library_survives_missing_and_malformed_library_lists() {
    let tree = PackageTree::new();
    let vdf = tree.primary.join("steamapps/libraryfolders.vdf");
    fs::remove_file(&vdf).unwrap();
    let options = DiscoveryOptions::default();
    for _ in 0..2 {
        let roots = options.discover_from_steam(Some(&tree.primary)).unwrap();
        assert_eq!(roots.install, Some(tree.install.canonicalize().unwrap()));
        assert!(roots.workshop_dirs.is_empty());
        fs::write(&vdf, r#""libraryfolders" {"#).unwrap();
    }
}

#[cfg(any(unix, windows))]
#[test]
fn links_cannot_add_packages_or_escape_vanilla_scans() {
    let tree = PackageTree::new();
    let packages = tree.install.join("media/packages");
    #[cfg(unix)]
    for name in ["escaped", "vanilla/models/other"] {
        std::os::unix::fs::symlink(&tree.manual, packages.join(name)).unwrap();
    }
    // Windows junctions require no developer mode or symlink privileges.
    #[cfg(windows)]
    assert!(std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "New-Item -ItemType Junction -Path escaped,vanilla/models/other -Target $env:FIXTURE_TARGET -ErrorAction Stop | Out-Null"])
        .current_dir(&packages)
        .env("FIXTURE_TARGET", &tree.manual)
        .status().unwrap().success());
    assert!(packages.join("escaped/scratch").is_dir());
    assert!(packages.join("vanilla/models/other/scratch").is_dir());
    let roots = DiscoveryOptions {
        rwr_dir: Some(tree.install.clone()),
        ..Default::default()
    }
    .discover_from_steam(None)
    .unwrap();
    assert_eq!(roots.packages().unwrap().len(), 2);
    let (_, files) = rwr_catalog::Catalog::discover(Some(&tree.install)).unwrap();
    assert_eq!(files.models().len(), 2);
}

#[test]
#[ignore = "requires an installed RWR catalogue, Workshop subscriptions optional"]
#[expect(
    clippy::print_stdout,
    reason = "Report installed package directories under --nocapture"
)]
fn installed_package_directories() {
    let roots = DiscoveryOptions {
        rwr_dir: std::env::var_os("RWR_DIR").map(PathBuf::from),
        ..Default::default()
    }
    .discover()
    .unwrap();
    let packages = roots.packages().unwrap();
    for package in &packages {
        println!(
            "{:?} {} models={} maps={}",
            package.origin,
            package.path.display(),
            package.has_models,
            package.has_maps
        );
    }
    assert!(
        packages.iter().any(|p| p.origin == PackageOrigin::Game
            && p.path.ends_with("vanilla")
            && p.has_models)
    );
}
