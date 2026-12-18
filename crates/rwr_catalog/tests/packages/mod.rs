use super::{
    CLIPS,
    fixtures::{MODEL, PackageTree},
};
use rwr_catalog::{
    AnimationOrigin, CompatibilityError, DiscoveryError, PackageIndex, SelectionError,
    discovery::DiscoveryOptions,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn options(tree: &PackageTree) -> DiscoveryOptions {
    DiscoveryOptions {
        rwr_dir: Some(tree.install.clone()),
        workshop_dirs: vec![tree.workshop.clone()],
        asset_roots: vec![("Lab".into(), tree.manual.clone())],
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "These fixtures require a valid package index"
)]
fn index(options: DiscoveryOptions) -> PackageIndex {
    PackageIndex::new(&options.discover_from_steam(None).unwrap()).unwrap()
}

#[expect(
    clippy::unwrap_used,
    reason = "Fixture write failures must fail the calling test"
)]
fn write(root: &Path, relative: &str, xml: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, xml).unwrap();
}

#[test]
fn stable_inventory_and_qualified_choices() {
    let tree = PackageTree::new();
    fs::create_dir_all(tree.manual.join("Vanilla")).unwrap();
    fs::create_dir_all(tree.workshop.join("9/media/packages/scenery")).unwrap();
    let index = index(options(&tree));
    let keys: Vec<_> = index.packages().iter().map(|p| p.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "game/vanilla",
            "game/vanilla.winter",
            "workshop/9/scenery",
            "workshop/101/expedition",
            "workshop/101/terrain",
            "Lab/scratch",
            "Lab/Vanilla"
        ]
    );
    let error = index.package("vanilla").unwrap_err().to_string();
    assert!(error.contains("game/vanilla") && error.contains("Lab/Vanilla"));
    assert_eq!(
        index.package("LAB/vanilla").unwrap().key.as_str(),
        "Lab/Vanilla"
    );
    assert!(matches!(
        index.package("game/../vanilla"),
        Err(SelectionError::PackageNotFound(_))
    ));
}

#[test]
fn duplicate_workshop_keys_require_a_narrower_root_or_an_alias() {
    let tree = PackageTree::new();
    let other = tree.manual.join("other library");
    let packages = other.join("101/media/packages");
    fs::create_dir_all(packages.join("expedition")).unwrap();
    let mut opts = options(&tree);
    opts.asset_roots = vec![("copy".into(), packages.clone())];
    opts.workshop_dirs.push(other);
    let first = index(opts.clone());
    opts.workshop_dirs.reverse();
    let second = index(opts);
    let key = "workshop/101/expedition";
    let error = first.package(key).unwrap_err();
    let SelectionError::AmbiguousPackage {
        selector,
        candidates,
    } = &error
    else {
        panic!("{error}");
    };
    assert_eq!(selector, key);
    assert_eq!(candidates.len(), 2);
    assert_ne!(candidates[0].path, candidates[1].path);
    assert!(
        candidates
            .iter()
            .any(|c| c.keys.iter().any(|k| k.as_str() == "copy/expedition"))
    );
    let error = error.to_string();
    assert_eq!(error, second.package(key).unwrap_err().to_string());
    assert!(error.contains("Second Library") && error.contains("other library"));
    assert!(error.contains("--workshop-dir") && error.contains("copy/expedition"));
    assert_eq!(
        first.package("copy/expedition").unwrap().directory.path,
        packages.join("expedition").canonicalize().unwrap()
    );
    assert_eq!(
        first
            .packages()
            .iter()
            .filter(|p| p.key.name() == "expedition")
            .count(),
        2
    );
}

#[test]
fn paths_are_exact_indexed_choices_under_models() {
    let tree = PackageTree::new();
    let index = index(options(&tree));
    let package = index.resolve("scratch", None).unwrap();
    let error = package
        .model("agent")
        .unwrap_err()
        .to_string()
        .replace('\\', "/");
    assert!(error.contains("a/agent.xml") && error.contains("b/Agent.xml"));
    let a = package.model("a/agent.xml").unwrap();
    assert_ne!(a, package.model(r"b\Agent.xml").unwrap());
    for name in [
        "b/agent.xml",
        "../a/agent.xml",
        "./a/agent.xml",
        "a//agent.xml",
        "soldier_animations.xml",
        &a.root().join(a.relative()).to_string_lossy(),
    ] {
        assert!(package.model(name).is_err(), "{name}");
    }
}

#[test]
fn only_explicit_pairing_crosses_roots() {
    let tree = PackageTree::new();
    let index = index(options(&tree));
    let error = index.resolve("vanilla.winter", None).unwrap_err();
    assert!(matches!(error, SelectionError::MissingLibrary(_)));
    let error = error.to_string();
    assert!(error.contains("game/vanilla.winter") && error.contains("--animations-from"));
    let winter = index.resolve("vanilla.winter", Some("expedition")).unwrap();
    assert_eq!(winter.origin, AnimationOrigin::Explicit);
    assert_eq!(winter.models(), [PathBuf::from("agent.xml")]);
    assert_ne!(
        winter.model("AGENT").unwrap().root(),
        winter.animations.root()
    );
    let (_, clips) = winter.load_pair("agent").unwrap();
    assert_eq!(clips.name_to_index["march"], 0);
    let vanilla = index.resolve("vanilla", None).unwrap();
    assert_eq!(vanilla.origin, AnimationOrigin::Local);
    assert_ne!(
        winter.model("agent").unwrap(),
        vanilla.model("agent").unwrap()
    );
    assert!(
        matches!(index.resolve("vanilla", Some("terrain")), Err(SelectionError::MissingLibrary(key)) if key.name() == "terrain")
    );
    assert!(matches!(
        index.resolve("terrain", Some("vanilla")),
        Err(SelectionError::NoCharacters(_))
    ));
}

#[test]
fn selected_model_errors_retain_the_package_path_and_cause() {
    let tree = PackageTree::new();
    let index = index(options(&tree));
    let selected = index.resolve("vanilla", None).unwrap();
    let location = selected.model("agent").unwrap();
    let file = location.root().join(location.relative());
    fs::write(&file, MODEL.replace("index=\"0\"", "index=\"42\"")).unwrap();
    assert!(matches!(
        selected.load_pair("agent"),
        Err(CompatibilityError::InvalidModel {
            package, path, source: rwr_data::Error::MissingVoxel { voxel: 42, .. }
        }) if package == selected.package.key && path == location.relative()
    ));
    fs::rename(&file, file.with_extension("moved")).unwrap();
    assert!(matches!(
        selected.load_pair("agent"),
        Err(CompatibilityError::Read { package, path, source })
            if package == selected.package.key && path == location.relative()
                && source.kind() == std::io::ErrorKind::NotFound
    ));
}

#[cfg(feature = "bevy")]
#[test]
fn partial_report_keeps_parser_and_position_errors_by_path() {
    use bevy_rwr_assets::{VoxelModelError, VoxelPositionError};
    use rwr_catalog::integration::{ModelError, PackageCheck, check_package};
    use std::error::Error;

    let tree = PackageTree::new();
    let folder = tree.install.join("media/packages/vanilla/models");
    write(
        &folder,
        "broken.xml",
        &MODEL.replace("</model>", "</wrong>"),
    );
    write(
        &folder,
        "outside.xml",
        &MODEL.replace("<voxel x=\"0\"", "<voxel x=\"256\""),
    );
    let index = index(options(&tree));
    let package = index.package("game/vanilla").unwrap();
    let PackageCheck::Checked(report) = check_package(package, None).unwrap() else {
        panic!("expected a partial report");
    };
    assert_eq!(report.package, package.key);
    assert_eq!(report.candidates, 4);
    let [(broken, malformed), (outside, position)] = report.rejected.as_slice() else {
        panic!("unexpected rejections: {:?}", report.rejected);
    };
    assert_eq!(broken, Path::new("broken.xml"));
    assert!(matches!(
        malformed,
        ModelError::Invalid(VoxelModelError::Data(rwr_data::Error::Xml(_)))
    ));
    let model = malformed.source().unwrap();
    let data = model.source().unwrap();
    let xml = data.source().unwrap();
    assert!(model.is::<VoxelModelError>());
    assert!(data.is::<rwr_data::Error>());
    assert!(xml.is::<quick_xml::DeError>());
    assert_eq!(malformed.to_string(), xml.to_string());
    assert_eq!(outside, Path::new("outside.xml"));
    assert!(matches!(
        position,
        ModelError::Invalid(VoxelModelError::InvalidPosition { index: 0, .. })
    ));
    assert_eq!(
        position
            .source()
            .unwrap()
            .source()
            .unwrap()
            .downcast_ref::<VoxelPositionError>(),
        Some(&VoxelPositionError {
            axis: 'x',
            value: 256
        })
    );
}

#[test]
fn invisible_placeholder_is_excluded_only_at_the_vanilla_models_root() {
    let tree = PackageTree::new();
    let vanilla = tree.install.join("media/packages/vanilla/models");
    write(&vanilla, "Soldier_Invisible.XML", MODEL);
    write(&vanilla, "nested/soldier_invisible.xml", MODEL);
    write(&vanilla, "soldier_invisible_alt.xml", MODEL);
    write(&tree.manual, "vanilla/models/soldier_invisible.xml", MODEL);
    write(
        &tree.workshop,
        "101/media/packages/vanilla/models/soldier_invisible.xml",
        MODEL,
    );
    let index = index(options(&tree));
    let resolved = index.resolve("game/vanilla", None).unwrap();
    assert_eq!(resolved.counts.placeholders, 1);
    assert_eq!(resolved.counts.xml, 6);
    assert_eq!(resolved.models().len(), 4);
    assert!(resolved.model("Soldier_Invisible.XML").is_err());
    assert!(resolved.model("nested/soldier_invisible.xml").is_ok());
    assert!(resolved.model("soldier_invisible_alt").is_ok());

    let direct = rwr_catalog::discovery::discover_vanilla_models(&tree.install).unwrap();
    let expected: Vec<_> = resolved.models().iter().map(|p| vanilla.join(p)).collect();
    assert_eq!(direct, expected);
    for key in ["Lab/vanilla", "workshop/101/vanilla"] {
        let (catalog, counts) = index.package(key).unwrap().scan_models().unwrap();
        assert_eq!(counts.placeholders, 0);
        assert!(catalog.model_path("soldier_invisible").is_ok());
    }
}

#[test]
fn local_lookup_prefers_models_excludes_nested_packages_and_reports_ties() {
    let tree = PackageTree::new();
    let dir = tree.install.join("media/packages/vanilla.winter");
    write(&dir, "packages/other/models/soldier_animations.xml", CLIPS);
    write(&dir, "models/packages/hidden/model.xml", MODEL);
    write(&dir, "models/no_sticks.xml", "<model><skeleton/></model>");
    write(&dir, "models/other.xml", "<other/>");
    write(&dir, "models/skip.mesh", "");
    let index = index(options(&tree));
    let package = index.package("vanilla.winter").unwrap();
    assert!(package.local_animations().unwrap().is_none());
    write(&dir, "first/soldier_animations.xml", CLIPS);
    let resolved = index.resolve("vanilla.winter", None).unwrap();
    assert_eq!(resolved.models().len(), 1);
    assert_eq!(resolved.counts.xml, 3);
    assert_eq!(resolved.counts.without_sticks, 1);
    assert_eq!(resolved.counts.other_roots, 1);
    assert_eq!(resolved.counts.meshes, 1);
    write(&dir, "second/SOLDIER_ANIMATIONS.XML", CLIPS);
    let error = package.local_animations().unwrap_err();
    assert!(
        matches!(error, DiscoveryError::AmbiguousAnimations {candidates} if candidates.len() == 2 && candidates[0].ends_with("first/soldier_animations.xml") && candidates[1].ends_with("second/SOLDIER_ANIMATIONS.XML"))
    );
    write(&dir, "models/soldier_animations.xml", "<broken/>");
    let broken = index.resolve("vanilla.winter", None).unwrap();
    assert!(
        matches!(broken.load_animations(), Err(CompatibilityError::InvalidAnimations { package, source: rwr_data::Error::Root {..}, .. }) if package.as_str() == "game/vanilla.winter")
    );
    assert!(
        index
            .resolve("vanilla.winter", Some("vanilla"))
            .unwrap()
            .load_pair("agent")
            .is_ok()
    );
}

#[test]
fn incompatible_override_never_falls_back_to_working_local_clips() {
    let tree = PackageTree::new();
    write(
        &tree.manual,
        "clips/soldier_animations.xml",
        &CLIPS.replace(r#"<position x="0" y="1" z="0"/>"#, ""),
    );
    let index = index(options(&tree));
    let selected = index.resolve("vanilla", Some("clips")).unwrap();
    let error = selected.load_pair("agent").unwrap_err();
    assert!(
        matches!(error, CompatibilityError::Incompatible {library, actual:2, required:1,..} if library.as_str() == "Lab/clips")
    );
}

#[test]
#[ignore = "requires vanilla and vanilla.winter, WW2 and Workshop optional"]
#[expect(
    clippy::print_stdout,
    reason = "Report installed pairings and optional skips under --nocapture"
)]
fn installed_package_pairings() {
    let roots = DiscoveryOptions {
        rwr_dir: std::env::var_os("RWR_DIR").map(PathBuf::from),
        ..Default::default()
    }
    .discover()
    .unwrap();
    let index = PackageIndex::new(&roots).unwrap();
    let missing = index.resolve("game/vanilla.winter", None).unwrap_err();
    println!("{missing}");
    assert!(missing.to_string().contains("--animations-from"));
    let mut paths = Vec::new();
    for (key, model, library) in [
        ("game/vanilla", "soldier_a1", None),
        ("game/vanilla.winter", "soldier_a1", Some("game/vanilla")),
        ("game/ww2_base", "soldier_fsj_1", None),
        (
            "workshop/2263465540/running_from_exterminatus",
            "am_commissar",
            None,
        ),
    ] {
        if paths.len() >= 2 && !index.packages().iter().any(|p| p.key.as_str() == key) {
            println!("Skipping absent optional package {key}");
            continue;
        }
        let selected = index.resolve(key, library).unwrap();
        let (_, clips) = selected.load_pair(model).unwrap();
        let location = selected.model(model).unwrap();
        println!(
            "{}: {} candidates, {} via {} ({:?}, {} clips)",
            key,
            selected.models().len(),
            location.relative().display(),
            selected.library.key,
            selected.origin,
            clips.clips.len()
        );
        assert_eq!(selected.library.key.as_str(), library.unwrap_or(key));
        assert!(!clips.clips.is_empty());
        paths.push(location);
    }
    assert_ne!(paths[0], paths[1]);
}
