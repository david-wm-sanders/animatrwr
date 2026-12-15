use super::*;
use bevy::asset::io::{AssetSourceBuilder, memory::MemoryAssetReader};
use bevy::ecs::system::SystemState;
use bevy_rwr_assets::RwrXmlLoader;
use std::path::Path;
use std::time::{Duration, Instant};

const MODEL: &str = r#"<model>
    <voxels><voxel x="0" y="0" z="0" r="1" g="0" b="0"/></voxels>
    <skeletonVoxelBindings>
        <group constraintIndex="0"><voxel index="0"/></group>
    </skeletonVoxelBindings>
    <skeleton>
        <particle id="0" x="0" y="0" z="0"/>
        <particle id="1" x="0" y="1" z="0"/>
        <stick a="0" b="1"/>
    </skeleton>
</model>"#;

const CLIPS: &str = r#"<animations><animation comment="running" end="1" loop="1">
    <frame time="0"><position x="0" y="0" z="0"/><position x="0" y="1" z="0"/></frame>
</animation></animations>"#;

fn load(model: Option<&str>, xml: &str, clips: &str) -> Result<Selection, String> {
    let reader = MemoryAssetReader::default();
    reader.root.insert_asset_text(Path::new("agent.xml"), xml);
    reader.root.insert_asset_text(Path::new("clips.xml"), clips);
    let mut app = App::new();
    app.register_asset_source(
        "rwr",
        AssetSourceBuilder::new(move || Box::new(reader.clone())),
    )
    .add_plugins((MinimalPlugins, AssetPlugin::default()))
    .init_asset::<RwrXmlAsset>()
    .init_asset_loader::<RwrXmlLoader>()
    .init_asset::<VoxelAnimationAsset>()
    .init_asset::<VoxelModelAsset>()
    .insert_resource(DiscoveredRwrFiles::new(
        vec!["zebra.xml".into(), "agent.xml".into()],
        Some("clips.xml".into()),
    ));
    let mut state = SystemState::<SelectionLoader>::new(app.world_mut());
    let pending = state
        .get_mut(app.world_mut())
        .unwrap()
        .request(model, "RUNNING")?;
    let server = app.world().resource::<AssetServer>();
    assert!(server.get_path_ids("rwr://zebra.xml").is_empty());
    assert_eq!(
        server.get_path_ids("rwr://agent.xml").len(),
        usize::from(model.is_some())
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.update();
        let mut loader = state.get_mut(app.world_mut()).unwrap();
        if loader.ready(&pending)? {
            return loader.resolve(pending);
        }
        assert!(Instant::now() < deadline, "asset load timed out");
        std::thread::yield_now();
    }
}

#[test]
fn individual_request_loads_only_the_selected_model_and_shared_clip() {
    let selection = load(Some("AGENT"), MODEL, CLIPS).unwrap();
    assert!(matches!(selection.subject, Subject::Model(_)));
    assert_eq!(selection.clip, "running");
}

#[test]
fn catalogue_preserves_order_without_requesting_any_model() {
    let selection = load(None, MODEL, CLIPS).unwrap();
    let mut world = World::new();
    runtime::prepare_subject(&mut world.commands(), &selection, 0.);
    world.flush();
    assert!(matches!(
        world.resource::<PreparedPhoto>(),
        PreparedPhoto::Catalogue
    ));
    let mut queued = world.query::<&bevy_voxel_anim::components::PendingVoxelCharacter>();
    assert_eq!(queued.iter(&world).count(), 0);
    let Subject::Catalogue(paths) = selection.subject else {
        panic!("expected catalogue")
    };
    assert_eq!(
        paths,
        [PathBuf::from("zebra.xml"), PathBuf::from("agent.xml")]
    );
    assert_eq!(selection.clip, "running");
}

#[test]
fn rejects_incompatible_empty_and_invalid_assets() {
    let one_particle = CLIPS.replace(r#"<position x="0" y="1" z="0"/>"#, "");
    let err = load(Some("agent"), MODEL, &one_particle).unwrap_err();
    assert!(
        err.contains("2 particles") && err.contains("require 1"),
        "{err}"
    );
    // The parser skips bindings beyond the supported bone limit.
    let unbound = MODEL.replace(r#"constraintIndex="0""#, r#"constraintIndex="99""#);
    let err = load(Some("agent"), &unbound, CLIPS).unwrap_err();
    assert!(err.contains("no renderable voxels"), "{err}");
    let err = load(None, MODEL, "<animations>").unwrap_err();
    assert!(err.contains("clips.xml"), "{err}");
}
