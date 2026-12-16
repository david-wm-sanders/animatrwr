use bevy::{asset::LoadState, prelude::*};
use bevy_rwr_assets::{RwrAssetPlugin, RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset};
use std::time::{Duration, Instant};

const MODEL: &str = r#"<model>
    <voxels><voxel x="1" y="0" z="0" r="1" g="0" b="0"/></voxels>
    <skeletonVoxelBindings><group constraintIndex="0"><voxel index="0"/></group></skeletonVoxelBindings>
    <skeleton><particle id="3" x="0" y="0" z="0"/><particle id="7" x="0" y="1" z="0"/>
    <stick a="3" b="7"/></skeleton>
</model>"#;
const ANIMATIONS: &str = r#"<animations><animation comment="still" loop="0" end="1">
    <frame time="0"><position x="0" y="0" z="0"/><position x="0" y="1" z="0"/></frame>
</animation></animations>"#;

#[test]
fn loads_typed_files_and_dispatches_xml_without_a_renderer() {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in [
        ("actor.model", MODEL),
        ("actor.xml", MODEL),
        ("poses.animations", ANIMATIONS),
        ("poses.xml", ANIMATIONS),
        ("wrong.model", ANIMATIONS),
        ("wrong.animations", MODEL),
        ("wrong.xml", "<other/>"),
        ("broken.xml", "<model>"),
    ] {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: dir.path().to_str().unwrap().to_owned(),
            ..default()
        },
        RwrAssetPlugin,
    ));
    let server = app.world().resource::<AssetServer>().clone();
    let model = server.load::<VoxelModelAsset>("actor.model");
    let poses = server.load::<VoxelAnimationAsset>("poses.animations");
    let xml_model = server.load::<RwrXmlAsset>("actor.xml");
    let xml_poses = server.load::<RwrXmlAsset>("poses.xml");
    let invalid = [
        server.load::<VoxelModelAsset>("wrong.model").untyped(),
        server
            .load::<VoxelAnimationAsset>("wrong.animations")
            .untyped(),
        server.load::<RwrXmlAsset>("wrong.xml").untyped(),
        server.load::<RwrXmlAsset>("broken.xml").untyped(),
        server.load::<RwrXmlAsset>("missing.xml").untyped(),
    ];
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.update();
        let world = app.world();
        let xml = world.resource::<Assets<RwrXmlAsset>>();
        if let (
            Some(actor),
            Some(clips),
            Some(RwrXmlAsset::Model(other)),
            Some(RwrXmlAsset::Animations(actions)),
        ) = (
            world.resource::<Assets<VoxelModelAsset>>().get(&model),
            world.resource::<Assets<VoxelAnimationAsset>>().get(&poses),
            xml.get(&xml_model),
            xml.get(&xml_poses),
        ) && invalid
            .iter()
            .all(|h| matches!(server.load_state(h.id()), LoadState::Failed(_)))
        {
            assert_eq!(actor.points[0].position.as_vec3(), Vec3::X);
            assert_eq!(other.stick_particle_indices, [(0, 1)]);
            assert_eq!(clips.name_to_index["still"], 0);
            assert_eq!(
                actions.clips[0].keyframes[0].positions,
                [Vec3::ZERO, Vec3::Y]
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "asset loads did not reach expected states"
        );
        std::thread::yield_now();
    }
}
