use bevy::{
    asset::{AssetLoadError, LoadState, io::AssetReaderError},
    prelude::*,
};
use bevy_rwr_assets::{
    RwrAssetError, RwrAssetPlugin, RwrXmlAsset, VoxelAnimationAsset, VoxelModelAsset,
    VoxelModelError, VoxelPositionError,
};
use std::error::Error as _;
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

fn asset_app(dir: &tempfile::TempDir) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: dir.path().display().to_string(),
            ..default()
        },
        RwrAssetPlugin,
    ));
    app
}

#[test]
fn loads_typed_files_and_dispatches_xml_without_a_renderer() {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in [
        ("actor.model", MODEL),
        ("actor.xml", MODEL),
        ("poses.animations", ANIMATIONS),
        ("poses.xml", ANIMATIONS),
    ] {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let mut app = asset_app(&dir);
    let server = app.world().resource::<AssetServer>().clone();
    let model = server.load::<VoxelModelAsset>("actor.model");
    let poses = server.load::<VoxelAnimationAsset>("poses.animations");
    let xml_model = server.load::<RwrXmlAsset>("actor.xml");
    let xml_poses = server.load::<RwrXmlAsset>("poses.xml");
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
        ) {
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

#[test]
fn asset_server_keeps_the_path_and_typed_loader_failure() {
    let dir = tempfile::tempdir().unwrap();
    let outside = MODEL.replace(r#"<voxel x="1""#, r#"<voxel x="256""#);
    for (path, text) in [
        ("wrong.model", ANIMATIONS),
        ("wrong.animations", MODEL),
        ("wrong.xml", "<other/>"),
        ("broken.xml", "<model>"),
        ("outside.xml", &outside),
    ] {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    std::fs::write(dir.path().join("bytes.xml"), b"<\xff").unwrap();
    let mut app = asset_app(&dir);
    let server = app.world().resource::<AssetServer>().clone();
    let mut failure = |handle: UntypedHandle| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            app.update();
            match server.load_state(handle.id()) {
                LoadState::Failed(error) => break error,
                LoadState::Loaded => panic!("unexpected success for {handle:?}"),
                _ => assert!(Instant::now() < deadline, "timed out loading {handle:?}"),
            }
            std::thread::yield_now();
        }
    };
    let missing = failure(server.load::<RwrXmlAsset>("missing.xml").untyped());
    assert!(matches!(
        missing.as_ref(),
        AssetLoadError::AssetReaderError(AssetReaderError::NotFound(_))
    ));

    for handle in [
        server.load::<VoxelModelAsset>("wrong.model").untyped(),
        server
            .load::<VoxelAnimationAsset>("wrong.animations")
            .untyped(),
        server.load::<RwrXmlAsset>("wrong.xml").untyped(),
        server.load::<RwrXmlAsset>("broken.xml").untyped(),
        server.load::<RwrXmlAsset>("outside.xml").untyped(),
        server.load::<RwrXmlAsset>("bytes.xml").untyped(),
    ] {
        let path = handle.path().unwrap().clone();
        let error = failure(handle);
        let AssetLoadError::AssetLoaderError(loader) = error.as_ref() else {
            panic!("unexpected asset error: {error}");
        };
        assert_eq!(loader.path(), &path);
        let cause = loader.error().downcast_ref::<RwrAssetError>().unwrap();
        match (path.path().to_str().unwrap(), cause) {
            (
                "wrong.model",
                RwrAssetError::Model(VoxelModelError::Data(rwr_data::Error::Root { .. })),
            )
            | ("wrong.animations", RwrAssetError::Animation(rwr_data::Error::Root { .. }))
            | (
                "broken.xml",
                RwrAssetError::Model(VoxelModelError::Data(rwr_data::Error::Xml(_))),
            ) => {}
            ("wrong.xml", RwrAssetError::UnsupportedRoot(root)) => {
                assert_eq!(root.as_deref(), Some("other"));
            }
            ("bytes.xml", RwrAssetError::Utf8(source)) => assert_eq!(source.valid_up_to(), 1),
            (
                "outside.xml",
                RwrAssetError::Model(VoxelModelError::InvalidPosition { index: 0, .. }),
            ) => {
                let model = cause.source().unwrap();
                assert_eq!(
                    model.source().unwrap().downcast_ref::<VoxelPositionError>(),
                    Some(&VoxelPositionError {
                        axis: 'x',
                        value: 256
                    })
                );
                assert_eq!(error.to_string().matches("outside.xml").count(), 1);
            }
            _ => panic!("unexpected cause for {path}: {cause:?}"),
        }
    }
}
