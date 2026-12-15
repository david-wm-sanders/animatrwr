use rwr_catalog::{Catalog, clip_key};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod fixtures;
mod packages;
mod roots;
#[cfg(feature = "bevy")]
mod sources;
use fixtures::PackageTree;

const CLIPS: &str = r#"<animations><animation comment="running" end="1" loop="1">
    <frame time="0"><position x="0" y="0" z="0"/><position x="0" y="1" z="0"/></frame>
</animation></animations>"#;

#[cfg(feature = "bevy")]
#[test]
fn publishes_compatible_models_once_after_partial_failures() {
    use bevy::prelude::*;
    use bevy_rwr_assets::{RwrAssetPlugin, RwrXmlAsset, VoxelModelAsset};
    use fixtures::MODEL;
    use rwr_catalog::integration::*;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("media/packages/vanilla/models");
    fs::create_dir_all(&folder).unwrap();
    for file in ["agent.xml", "broken.xml", "wrong.xml", "extra.xml"] {
        fs::write(folder.join(file), MODEL).unwrap();
    }
    let extra = MODEL.replace("<stick", r#"<particle id="2" x="0" y="2" z="0"/><stick"#);
    fs::write(folder.join("extra.xml"), extra).unwrap();
    let unbound = MODEL.replace("constraintIndex=\"0\"", "constraintIndex=\"99\"");
    fs::write(folder.join("unbound.xml"), unbound).unwrap();
    fs::write(folder.join("soldier_animations.xml"), CLIPS).unwrap();
    let mut app = App::new();
    try_configure_rwr_source(&mut app, Some(dir.path())).unwrap();
    // The files can change between discovery and asynchronous reads.
    fs::write(folder.join("wrong.xml"), CLIPS).unwrap();
    fs::write(folder.join("broken.xml"), "<model>").unwrap();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin))
        .init_resource::<CatalogLoading>()
        .add_systems(Startup, load_external_catalog)
        .add_systems(
            Update,
            |mut loading: ResMut<CatalogLoading>,
             mut assets: CatalogAssets,
             mut commands: Commands| {
                if let Some(loaded) = loading.poll(&mut assets).unwrap() {
                    assert!(loading.poll(&mut assets).unwrap().is_none());
                    commands.insert_resource(loaded);
                }
            },
        );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !app.world().contains_resource::<LoadedCatalog>() {
        app.update();
        assert!(Instant::now() < deadline, "catalogue did not finish");
        std::thread::yield_now();
    }
    let world = app.world();
    let catalog = world.resource::<LoadedCatalog>();
    assert_eq!(catalog.models.len(), 1);
    assert_eq!(catalog.models[0].0, "agent");
    assert!(catalog.animations.is_some());
    assert_eq!(
        world.resource::<CatalogLoading>().rejected,
        Rejections {
            failed: 2,
            wrong_type: 1,
            incompatible: 1
        }
    );
    assert_eq!(world.resource::<Assets<VoxelModelAsset>>().len(), 1);
    assert!(world.resource::<Assets<RwrXmlAsset>>().is_empty());
}

#[test]
fn vanilla_discovery_stays_local_in_a_multi_root_installation() {
    let tree = PackageTree::new();
    let (_, files) = Catalog::discover(Some(&tree.install)).unwrap();
    let vanilla = Path::new("media/packages/vanilla/models");
    assert_eq!(
        files.models(),
        [vanilla.join("agent.xml"), vanilla.join("nested/scout.xml")]
    );
    assert_eq!(
        files.model_path("agent").unwrap(),
        vanilla.join("agent.xml")
    );
    assert_eq!(
        files.animations().unwrap(),
        vanilla.join("soldier_animations.xml")
    );
    let text = fs::read_to_string(tree.install.join(files.animations().unwrap())).unwrap();
    let clips = rwr_data::AnimationSet::from_xml(&text).unwrap();
    assert_eq!(clips.name_to_index["running"], clips.name_to_index["0"]);
    for path in files.models() {
        let text = fs::read_to_string(tree.install.join(path)).unwrap();
        let model = rwr_data::Model::from_xml(&text).unwrap();
        assert!(clips.compatible_with(&model).unwrap());
    }
}

#[test]
fn fixture_keeps_duplicate_stems_and_distinct_libraries() {
    let tree = PackageTree::new();
    let item = tree.workshop.join("101/media/packages/expedition/models");
    let xml = fs::read_to_string(item.join("soldier_animations.xml")).unwrap();
    let clips = rwr_data::AnimationSet::from_xml(&xml).unwrap();
    assert_eq!(clips.name_to_index["march"], 0);
    assert!(!clips.name_to_index.contains_key("running"));

    let paths = ["a/agent.xml", "b/Agent.xml"].map(PathBuf::from);
    for path in &paths {
        let text = fs::read_to_string(tree.manual.join("scratch/models").join(path)).unwrap();
        let model = rwr_data::Model::from_xml(&text).unwrap();
        assert!(clips.compatible_with(&model).unwrap());
    }
    let catalog = Catalog::new(paths.into(), None);
    assert!(
        catalog
            .model_path("agent")
            .unwrap_err()
            .contains("Ambiguous")
    );
}

#[test]
fn model_matches_only_a_unique_complete_stem() {
    let paths = vec![PathBuf::from("a/Agent.xml"), PathBuf::from("b/agent.xml")];
    let files = Catalog::new(paths, None);
    assert!(files.model_path("age").is_err());
    let err = files.model_path("Agent").unwrap_err();
    assert!(err.contains("a/Agent.xml") && err.contains("b/agent.xml"));
}

#[test]
fn exact_clip_and_numeric_alias_take_priority_over_case_matching() {
    let mut clips = rwr_data::AnimationSet::from_xml(CLIPS).unwrap();
    clips.name_to_index.insert("Running".into(), 0);
    assert_eq!(
        clip_key(&clips.name_to_index, "RUNNING").unwrap(),
        "Running"
    );
    clips.name_to_index.insert("Running".into(), 1);
    assert_eq!(
        clip_key(&clips.name_to_index, "running").unwrap(),
        "running"
    );
    assert_eq!(clip_key(&clips.name_to_index, "0").unwrap(), "0");
    let err = clip_key(&clips.name_to_index, "RUNNING").unwrap_err();
    assert!(err.contains("Running") && err.contains("running"));
    assert!(clip_key(&clips.name_to_index, "missing").is_err());
}

#[test]
fn scans_in_path_order_and_skips_non_character_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("media/packages/vanilla/models");
    fs::create_dir_all(folder.join("nested")).unwrap();
    let xml = "<?xml version='1.0'?><!--comment--><model><skeleton><stick/></skeleton></model>";
    for file in ["z.xml", "nested/Agent.xml", "a.xml", "skip.mesh"] {
        fs::write(folder.join(file), xml).unwrap();
    }
    fs::write(folder.join("empty.xml"), "<model><skeleton/></model>").unwrap();
    fs::write(
        folder.join("other.xml"),
        "<other><skeleton><stick/></skeleton></other>",
    )
    .unwrap();
    fs::write(folder.join("unreadable.xml"), [0xff]).unwrap();
    fs::write(folder.join("soldier_animations.xml"), CLIPS).unwrap();
    let (install, catalog) = Catalog::discover(Some(root)).unwrap();
    let base = Path::new("media/packages/vanilla/models");
    assert_eq!(
        catalog.models(),
        ["a.xml", "nested/Agent.xml", "z.xml"].map(|name| base.join(name))
    );
    assert_eq!(
        catalog.model_path("AGENT").unwrap(),
        base.join("nested/Agent.xml")
    );
    let path = install.join(catalog.animations().unwrap());
    assert_eq!(fs::read_to_string(path).unwrap(), CLIPS);
}

#[test]
fn distinguishes_missing_installation_scan_failure_and_missing_animation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let error = |path: &Path| Catalog::discover(Some(path)).unwrap_err();
    assert!(error(&root.join("absent")).contains("--rwr-dir"));
    assert!(error(root).contains("Could not scan RWR models"));
    fs::create_dir_all(root.join("media/packages/vanilla/models")).unwrap();
    assert!(error(root).contains("Missing soldier_animations.xml"));
}

#[test]
#[ignore = "requires an installed RWR catalogue"]
#[expect(
    clippy::print_stdout,
    reason = "Report the installed catalogue under --nocapture"
)]
fn installed_catalog_without_renderer() {
    let path = std::env::var_os("RWR_DIR").map(PathBuf::from);
    let (root, files) = Catalog::discover(path.as_deref()).unwrap();
    let text = fs::read_to_string(root.join(files.animations().unwrap())).unwrap();
    let clips = rwr_data::AnimationSet::from_xml(&text).unwrap();
    assert!(!files.models().is_empty());
    assert!(files.models().is_sorted());
    let mut points = 0;
    for path in files.models() {
        let text = fs::read_to_string(root.join(path)).unwrap();
        let model = rwr_data::Model::from_xml(&text).unwrap();
        assert!(clips.compatible_with(&model).unwrap(), "{}", path.display());
        points += model.voxels.len() - model.diagnostics.unbound_voxels;
    }
    println!(
        "{} models, {} clips, {points} bound voxels",
        files.models().len(),
        clips.clips.len()
    );
}
