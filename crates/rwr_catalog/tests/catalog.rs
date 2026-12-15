use rwr_catalog::{Catalog, clip_key};
use std::{
    fs,
    path::{Path, PathBuf},
};

const CLIPS: &str = r#"<animations><animation comment="running" end="1" loop="1">
    <frame time="0"><position x="0" y="0" z="0"/><position x="0" y="1" z="0"/></frame>
</animation></animations>"#;

#[cfg(feature = "bevy")]
#[test]
fn publishes_compatible_models_once_after_partial_failures() {
    use bevy::prelude::*;
    use bevy_rwr_assets::{RwrAssetPlugin, RwrXmlAsset, VoxelModelAsset};
    use rwr_catalog::integration::*;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("media/packages/vanilla/models");
    fs::create_dir_all(&folder).unwrap();
    let model = r#"<model>
        <voxels><voxel x="0" y="0" z="0" r="1" g="0" b="0"/></voxels>
        <skeletonVoxelBindings><group constraintIndex="0"><voxel index="0"/></group></skeletonVoxelBindings>
        <skeleton>
            <particle id="0" x="0" y="0" z="0"/>
            <particle id="1" x="0" y="1" z="0"/>
            <stick a="0" b="1"/>
        </skeleton>
    </model>"#;
    for file in ["agent.xml", "broken.xml", "wrong.xml", "extra.xml"] {
        fs::write(folder.join(file), model).unwrap();
    }
    let extra = model.replace("<stick", r#"<particle id="2" x="0" y="2" z="0"/><stick"#);
    fs::write(folder.join("extra.xml"), extra).unwrap();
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
            failed: 1,
            wrong_type: 1,
            incompatible: 1
        }
    );
    assert_eq!(world.resource::<Assets<VoxelModelAsset>>().len(), 1);
    assert!(world.resource::<Assets<RwrXmlAsset>>().is_empty());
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
