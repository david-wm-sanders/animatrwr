//! Headless plugin checks exercise the real schedules without a window or GPU.
use super::{
    AnimationViewer, DemoCharacter,
    catalog::{ModelCatalog, ViewerSelection},
};
use crate::{
    AnimationFinished, AnimationPlayer, ViewerPlugin, VoxelAnimPlugin,
    assets::{VoxelAnimationAsset, VoxelModelAsset},
    components::{PendingVoxelCharacter, SkeletonData, SkinnedMeshInstance},
    parsing::{parse_animation_asset, parse_voxel_model},
    spawn_voxel_character,
};
use bevy::{prelude::*, render::storage::ShaderBuffer};

fn core_app(mut app: App) -> App {
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>()
        .add_plugins(VoxelAnimPlugin);
    app
}

fn assets(world: &mut World) -> (Handle<VoxelModelAsset>, Handle<VoxelAnimationAsset>) {
    let model =
        parse_voxel_model(include_str!("../../assets/soldier_agent_female_xmas.model")).unwrap();
    let animation = parse_animation_asset(include_str!("../../assets/soldier.animations")).unwrap();
    (
        world.resource_mut::<Assets<VoxelModelAsset>>().add(model),
        world
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(animation),
    )
}

fn count<T: Component>(world: &mut World) -> usize {
    world.query::<&T>().iter(world).count()
}

#[test]
fn core_spawns_two_passes_and_reports_completion_once_without_viewer() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    assert!(!world.contains_resource::<AnimationViewer>());
    let (model, animation) = assets(world);
    world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .get_mut(&animation)
        .unwrap()
        .clips[0]
        .looped = false;
    let id = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "dancing, flossing",
        Transform::IDENTITY,
    );
    world.flush();
    world.get_mut::<PendingVoxelCharacter>(id).unwrap().time = 3.0;
    app.update();
    let world = app.world_mut();
    assert!(world.get::<PendingVoxelCharacter>(id).is_none());
    assert!(world.get::<SkeletonData>(id).is_some());
    assert_eq!(count::<SkinnedMeshInstance>(world), 2);
    assert!(!world.get::<AnimationPlayer>(id).unwrap().playing);
    let mut reader = world.resource::<Messages<AnimationFinished>>().get_cursor();
    let finished: Vec<_> = reader
        .read(world.resource::<Messages<AnimationFinished>>())
        .collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].entity, id);
    app.update();
    assert_eq!(
        reader
            .read(app.world().resource::<Messages<AnimationFinished>>())
            .count(),
        0
    );
}

#[test]
fn viewer_loads_fallback_and_round_trips_the_grid() {
    let mut app = core_app(App::new());
    app.add_message::<bevy::window::RequestRedraw>()
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::gizmos::GizmoPlugin,
            ViewerPlugin,
        ));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        app.update();
        if count::<SkeletonData>(app.world_mut()) == 1 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "embedded demo failed to load"
        );
        std::thread::yield_now();
    }
    let world = app.world_mut();
    let id = world
        .query_filtered::<Entity, With<DemoCharacter>>()
        .single(world)
        .unwrap();
    let (model, animations) = assets(world);
    *world.resource_mut::<ModelCatalog>() = ModelCatalog {
        models: vec![("first".into(), model.clone()), ("second".into(), model)],
        animations: Some(animations),
    };
    *world.resource_mut::<ViewerSelection>() = ViewerSelection {
        active: 1,
        character: Some(id),
    };
    let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
    player.playing = false;
    player.time = 0.75;
    player.speed = -0.5;
    for expected in [2, 1, 2, 1] {
        // Inject the shortcut after Bevy's input clearing in PreUpdate.
        let world = app.world_mut();
        let mut input = world.resource_mut::<ButtonInput<KeyCode>>();
        input.reset(KeyCode::KeyX);
        input.press(KeyCode::KeyX);
        world.run_schedule(Update);
        assert_eq!(count::<SkeletonData>(world), expected);
        assert_eq!(count::<SkinnedMeshInstance>(world), expected * 2);
        assert_eq!(world.resource::<ViewerSelection>().active, 1);
        assert_eq!(
            count::<bevy::camera_controller::free_camera::FreeCamera>(world),
            usize::from(expected == 2)
        );
        assert_eq!(
            count::<bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera>(world),
            usize::from(expected == 1)
        );
        for player in world.query::<&AnimationPlayer>().iter(world) {
            assert_eq!(player.clip_name, "dancing, flossing");
            assert_eq!(
                (player.playing, player.time, player.speed),
                (false, 0.75, -0.5)
            );
        }
    }
}

#[test]
#[ignore = "requires an installed copy of RWR, optionally specified with RWR_DIR"]
fn installed_catalog_and_grid() {
    let mut app = App::new();
    let path = std::env::var_os("RWR_DIR").map(std::path::PathBuf::from);
    super::configure_rwr_source(&mut app, path.as_deref());
    let mut app = core_app(app);
    app.add_message::<bevy::window::RequestRedraw>()
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::gizmos::GizmoPlugin,
            ViewerPlugin,
        ));
    let candidates = app
        .world()
        .resource::<super::DiscoveredRwrFiles>()
        .models
        .len();
    assert!(candidates > 0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app
        .world()
        .resource::<ViewerSelection>()
        .character
        .is_none()
    {
        app.update();
        assert!(
            std::time::Instant::now() < deadline,
            "no external character"
        );
        std::thread::yield_now();
    }
    let world = app.world_mut();
    assert_eq!(count::<DemoCharacter>(world), 0);
    let catalog = world.resource::<ModelCatalog>();
    let count_models = catalog.models.len();
    let index = world.resource::<ViewerSelection>().active;
    let animations = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .get(catalog.animations.as_ref().unwrap())
        .unwrap();
    println!(
        "Loaded {count_models}/{candidates} models and {} clips, selected {}",
        animations.clips.len(),
        catalog.models[index].0
    );
    assert!(!animations.clips.is_empty());
    assert!(count_models > 0);
    for expected in [count_models, 1] {
        let mut input = world.resource_mut::<ButtonInput<KeyCode>>();
        input.reset(KeyCode::KeyX);
        input.press(KeyCode::KeyX);
        world.run_schedule(Update);
        assert_eq!(count::<SkeletonData>(world), expected);
        assert_eq!(count::<SkinnedMeshInstance>(world), expected * 2);
    }
}
