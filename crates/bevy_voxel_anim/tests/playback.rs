use bevy::{prelude::*, render::storage::ShaderBuffer};
use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
use bevy_voxel_anim::{
    BillboardBuffers, SkinnedBillboardMaterial, SkinnedUniforms, VoxelGeometryCache,
    components::SkinnedBillboard, prelude::*,
};

fn core_app(mut app: App) -> App {
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>()
        .add_plugins(VoxelAnimPlugin);
    app
}

#[test]
fn animation_plugin_reuses_explicit_asset_registration() {
    use bevy_rwr_assets::RwrAssetPlugin;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), RwrAssetPlugin))
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>();
    let handle = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(demo_model());
    app.add_plugins(VoxelAnimPlugin);
    assert!(
        app.world()
            .resource::<Assets<VoxelModelAsset>>()
            .contains(handle.id())
    );
    assert!(core_app(App::new()).is_plugin_added::<RwrAssetPlugin>());
}

#[test]
fn vertex_and_fragment_stages_load_the_same_bundled_shader() {
    use bevy::shader::{ShaderLoader, ShaderRef};
    use std::time::{Duration, Instant};

    let mut app = core_app(App::new());
    app.init_asset::<Shader>()
        .register_asset_loader(ShaderLoader);
    let server = app.world().resource::<AssetServer>();
    let shaders = [
        SkinnedBillboardMaterial::vertex_shader(),
        SkinnedBillboardMaterial::fragment_shader(),
    ]
    .map(|shader| {
        let ShaderRef::Path(path) = shader else {
            panic!("Expected embedded shader")
        };
        server.load::<Shader>(path)
    });
    assert_eq!(shaders[0], shaders[1]);
    let start = Instant::now();
    loop {
        app.update();
        if app
            .world()
            .resource::<Assets<Shader>>()
            .contains(&shaders[0])
        {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "Shader failed to load"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "A malformed bundled model must fail the test"
)]
fn demo_model() -> VoxelModelAsset {
    parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap()
}

#[expect(
    clippy::unwrap_used,
    reason = "Malformed bundled animations must fail the test"
)]
fn demo_animations() -> VoxelAnimationAsset {
    parse_animation_asset(include_str!("../examples/assets/arm.animations")).unwrap()
}

fn assets(world: &mut World) -> (Handle<VoxelModelAsset>, Handle<VoxelAnimationAsset>) {
    (
        world
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(demo_model()),
        world
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(demo_animations()),
    )
}

fn count<T: Component>(world: &mut World) -> usize {
    world.query::<&T>().iter(world).count()
}

type Pose = [Mat4; bevy_rwr_assets::MAX_BONES];

#[expect(
    clippy::unwrap_used,
    reason = "Prepared billboards must have a valid tag and pose buffer"
)]
fn draw_pose<'a>(
    world: &'a World,
    entity: Entity,
    material: &SkinnedBillboardMaterial,
) -> &'a Pose {
    let child = world.get::<BillboardBuffers>(entity).unwrap();
    assert_eq!(child.poses, material.poses);
    assert_eq!(child.points.id(), material.points.id());
    let index = world.get::<bevy::mesh::MeshTag>(entity).unwrap().value as usize;
    &world
        .resource::<Assets<ShaderBuffer>>()
        .get(&child.poses)
        .unwrap()
        .cast_slice::<Pose>()
        .unwrap()[index]
}

#[test]
fn shared_slots_survive_growth_and_recycle_without_aliasing() {
    use bevy::mesh::MeshTag;
    let mut app = core_app(App::new());
    app.add_plugins(TransformPlugin);
    let (model, animation) = assets(app.world_mut());
    let spawn = |app: &mut App, time: f32, x: f32| {
        let root = spawn_voxel_character_with_playback(
            &mut app.world_mut().commands(),
            model.clone(),
            animation.clone(),
            Transform::from_xyz(x, 0., 0.),
            AnimationPlayer {
                clip_name: "swing".into(),
                time,
                playing: false,
                speed: 1.,
            },
        );
        app.world_mut().flush();
        app.update();
        root
    };
    let check = |world: &World, root: Entity| {
        let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
        let expected = &world.get::<SkeletonData>(root).unwrap().skin_matrices;
        let mut pair = Vec::new();
        for child in world.get::<Children>(root).unwrap().iter() {
            let handle = world
                .get::<MeshMaterial3d<SkinnedBillboardMaterial>>(child)
                .unwrap();
            let material = materials.get(&handle.0).unwrap();
            let tag = world.get::<MeshTag>(child).unwrap().value;
            assert_eq!(draw_pose(world, child, material), expected);
            assert_eq!(
                world.get::<GlobalTransform>(root),
                world.get::<GlobalTransform>(child)
            );
            pair.push((
                tag,
                world.get::<BillboardBuffers>(child).unwrap().poses.id(),
            ));
        }
        assert_eq!(pair.len(), 2);
        assert_eq!(pair[0], pair[1]);
        pair[0]
    };
    let a = spawn(&mut app, 0., 0.);
    let first = check(app.world(), a);
    let b = spawn(&mut app, 0.5, 65.);
    let c = spawn(&mut app, 1., -65.);
    let second = check(app.world(), b);
    let third = check(app.world(), c);
    assert_eq!(check(app.world(), a), first);
    assert_eq!(first.1, second.1);
    assert_eq!(first.1, third.1);
    assert_ne!(first.0, second.0);
    assert_ne!(third.0, second.0);
    assert_ne!(
        app.world().get::<SkeletonData>(a).unwrap().skin_matrices,
        app.world().get::<SkeletonData>(c).unwrap().skin_matrices
    );
    app.world_mut().despawn(b);
    let d = spawn(&mut app, 0.75, 120.);
    assert_eq!(check(app.world(), d), second);
    assert_eq!(check(app.world(), c), third);
    assert_eq!(check(app.world(), a), first);

    for root in [a, c, d] {
        app.world_mut().despawn(root);
    }
    let replacement = spawn(&mut app, 0.25, 0.);
    let (tag, buffer) = check(app.world(), replacement);
    assert_eq!(tag, 0);
    assert_ne!(buffer, first.1);
}

#[test]
fn poses_update_once_and_colour_changes_leave_materials_untouched() {
    type Event = AssetEvent<SkinnedBillboardMaterial>;
    let mut app = core_app(App::new());
    app.add_plugins(TransformPlugin);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(50),
    ));
    let world = app.world_mut();
    let (model, animation) = assets(world);
    world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .get_mut(&animation)
        .unwrap()
        .name_to_index
        .insert("restart".into(), 0);
    let id = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "swing",
        Transform::from_xyz(65., 0., -65.)
            .with_rotation(Quat::from_rotation_y(0.75))
            .with_scale(Vec3::new(0.25, 1.5, -0.5)),
    );
    world.flush();
    world.get_mut::<PendingVoxelCharacter>(id).unwrap().playing = false;
    app.update();
    let mut reader = app
        .world()
        .resource::<Messages<Event>>()
        .get_cursor_current();
    let mut buffer_events = app
        .world()
        .resource::<Messages<AssetEvent<ShaderBuffer>>>()
        .get_cursor_current();
    let mut check = |app: &mut App, pose_changed: bool| {
        app.update();
        assert_billboards_in_bounds(app.world_mut());
        let world = app.world();
        let writes = reader
            .read(world.resource::<Messages<Event>>())
            .filter(|event| matches!(event, Event::Modified { .. }))
            .count();
        assert_eq!(writes, 0);
        let uploads = buffer_events
            .read(world.resource::<Messages<AssetEvent<ShaderBuffer>>>())
            .filter(|event| matches!(event, AssetEvent::Modified { .. }))
            .count();
        assert_eq!(uploads, usize::from(pose_changed));
        let settings = world.resource::<VoxelRenderSettings>();
        let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
        assert_eq!(materials.len(), 1);
        for child in world.get::<Children>(id).unwrap().iter() {
            let handle = world
                .get::<MeshMaterial3d<SkinnedBillboardMaterial>>(child)
                .unwrap();
            let material = materials.get(&handle.0).unwrap();
            let expected = if settings.bypass_skinning {
                [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES]
            } else {
                world.get::<SkeletonData>(id).unwrap().skin_matrices
            };
            assert_eq!(*draw_pose(world, child, material), expected);
            assert_eq!(
                world.get::<SkinnedUniforms>(child).unwrap().bone_color_mode,
                u32::from(settings.bone_colors)
            );
        }
    };
    check(&mut app, false);
    app.world_mut().get_mut::<AnimationPlayer>(id).unwrap().time += 1. / 30.;
    check(&mut app, true);
    check(&mut app, false);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = true;
    check(&mut app, false);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bypass_skinning = true;
    check(&mut app, true);
    app.world_mut().get_mut::<AnimationPlayer>(id).unwrap().time = 0.7;
    check(&mut app, false);
    *app.world_mut().resource_mut::<VoxelRenderSettings>() = default();
    check(&mut app, true);
    let world = app.world_mut();
    let (mut player, mut transition) = world
        .query::<(&mut AnimationPlayer, &mut ClipTransition)>()
        .get_mut(world, id)
        .unwrap();
    player.play_clip(&mut transition, "restart", 0.2);
    player.playing = false;
    for _ in 0..4 {
        check(&mut app, true);
    }
    check(&mut app, false);
}

// Check actual shader inputs, including the half-diagonal of each world-space
// square, on the initial pose, frame steps, bind pose and each cross-fade frame.
#[expect(
    clippy::unwrap_used,
    reason = "Every prepared render pass must have both assets"
)]
fn assert_billboards_in_bounds(world: &mut World) {
    use bevy::camera::{primitives::Aabb, visibility::NoFrustumCulling};
    let mut passes = world.query::<(
        Entity,
        &SkinnedBillboard,
        &MeshMaterial3d<SkinnedBillboardMaterial>,
        &GlobalTransform,
        &Aabb,
        Has<NoFrustumCulling>,
    )>();
    let models = world.resource::<Assets<VoxelModelAsset>>();
    let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
    assert_eq!(passes.iter(world).count(), 2);
    for (entity, instance, handle, transform, bounds, disabled) in passes.iter(world) {
        assert!(!disabled);
        let material = materials.get(&handle.0).unwrap();
        let u = world.get::<SkinnedUniforms>(entity).unwrap();
        let bones = draw_pose(world, entity, material);
        let size = if u.outline_mode != 0 {
            u.point_size + 2. * u.outline_offset
        } else {
            u.point_size
        };
        let size = half::f16::from_f32(size * 10.).to_f32() * 0.1;
        let scale = transform.compute_transform().scale.abs();
        let margin = Vec3::splat(size * std::f32::consts::FRAC_1_SQRT_2) / scale;
        for point in &models.get(&instance.model).unwrap().points {
            let p = bones[point.bone_index as usize].transform_point3(point.position.as_vec3());
            let offset = (p - Vec3::from(bounds.center)).abs();
            assert!((offset + margin).cmple(bounds.half_extents.into()).all());
        }
    }
}

#[test]
fn characters_share_one_material_until_the_last_pair_despawns() {
    let mut app = core_app(App::new());
    let (model, animation) = assets(app.world_mut());
    let spawn = |world: &mut World| {
        spawn_voxel_character(
            &mut world.commands(),
            model.clone(),
            animation.clone(),
            "swing",
            Transform::IDENTITY,
        )
    };
    let first = spawn(app.world_mut());
    let second = spawn(app.world_mut());
    app.world_mut().flush();
    app.update();
    let world = app.world_mut();
    world.get_mut::<AnimationPlayer>(first).unwrap().playing = false;
    assert!(world.get::<AnimationPlayer>(second).unwrap().playing);
    let handles = |world: &mut World| {
        let mut query = world.query::<(
            &bevy_voxel_anim::BillboardDraw,
            &BillboardBuffers,
            &MeshMaterial3d<SkinnedBillboardMaterial>,
        )>();
        let materials = world.resource::<Assets<SkinnedBillboardMaterial>>();
        query
            .iter(world)
            .map(|(draw, buffers, handle)| {
                let material = materials.get(&handle.0).unwrap();
                assert_eq!(buffers.points.id(), material.points.id());
                assert_eq!(buffers.poses, material.poses);
                (draw.point_count, buffers.points.clone(), handle.0.id())
            })
            .collect::<Vec<_>>()
    };
    let passes = handles(world);
    assert_eq!(passes.len(), 4);
    let (point_count, buffer, material) = &passes[0];
    assert!(passes.iter().all(|pass| pass == &passes[0]));
    world.despawn(first);
    app.update();
    assert_eq!(handles(app.world_mut()), passes[..2]);
    app.world_mut().despawn(second);
    app.update();
    app.update();
    assert!(
        app.world()
            .resource::<Assets<SkinnedBillboardMaterial>>()
            .is_empty()
    );
    spawn(app.world_mut());
    app.world_mut().flush();
    app.update();
    let passes = handles(app.world_mut());
    assert_eq!(passes.len(), 2);
    assert_ne!(passes[0].2, *material);
    assert_eq!(passes[0], passes[1]);
    assert!(
        passes
            .iter()
            .all(|(n, b, _)| (n, b) == (point_count, buffer))
    );
    let cache = app.world().resource::<VoxelGeometryCache>();
    assert_eq!((cache.misses(), cache.hits()), (1, 2));
    assert_eq!(cache.point_count(), demo_model().points.len());
}

#[test]
fn local_appearance_overrides_follow_the_live_pass_and_snapshot_extent_is_frozen() {
    use bevy_voxel_anim::BoneColorOverride;
    let mut app = core_app(App::new());
    let (model, animation) = assets(app.world_mut());
    let root = spawn_voxel_character(
        &mut app.world_mut().commands(),
        model,
        animation,
        "swing",
        Transform::IDENTITY,
    );
    app.world_mut().flush();
    app.update();
    let world = app.world_mut();
    let mut draws = bevy::ecs::system::SystemState::<bevy_voxel_anim::VoxelDraws>::new(world);
    let mut capture = |world: &World| {
        draws
            .get(world)
            .unwrap()
            .snapshot(
                world.get::<Children>(root).unwrap(),
                world.resource::<Assets<SkinnedBillboardMaterial>>(),
            )
            .unwrap()
    };
    let [main, outline] = capture(world).entities();
    world.resource_mut::<VoxelRenderSettings>().bone_colors = true;
    world.entity_mut(main).insert(BoneColorOverride(false));
    let mut settings = world.get_mut::<SkinnedUniforms>(outline).unwrap();
    settings.point_size = 3.;
    settings.outline_offset = 0.5;
    settings.outline_depth_offset = 4.;
    app.update();

    let world = app.world_mut();
    let mode = |world: &World, child| world.get::<SkinnedUniforms>(child).unwrap().bone_color_mode;
    assert_eq!(mode(world, main), 0);
    assert_eq!(mode(world, outline), 1);
    let saved = capture(world);
    world.entity_mut(main).remove::<BoneColorOverride>();
    world
        .get_mut::<SkinnedUniforms>(outline)
        .unwrap()
        .outline_depth_offset = 5.;
    world.get_mut::<SkinnedUniforms>(main).unwrap().point_size = 6.;
    app.update();
    assert_eq!(mode(app.world(), main), 1);
    assert_eq!(saved.billboard_extent().unwrap(), (2., 4.));
    assert_eq!(capture(app.world()).billboard_extent().unwrap(), (3., 5.));
}

#[test]
fn snapshots_reject_mixed_draw_sources_even_on_the_same_page() {
    use bevy::mesh::MeshTag;
    let mut app = core_app(App::new());
    let (first, animation) = assets(app.world_mut());
    let (second, _) = assets(app.world_mut());
    let roots = [first, second].map(|model| {
        spawn_voxel_character(
            &mut app.world_mut().commands(),
            model,
            animation.clone(),
            "swing",
            Transform::IDENTITY,
        )
    });
    app.world_mut().flush();
    app.update();
    let world = app.world_mut();
    let [child, other] = roots.map(|root| world.get::<Children>(root).unwrap()[0]);
    let original = world.get::<BillboardBuffers>(child).unwrap().clone();
    let neighbour = world.get::<BillboardBuffers>(other).unwrap().clone();
    assert_eq!(original.points.id(), neighbour.points.id());
    assert_eq!(
        original.points.point_count(),
        neighbour.points.point_count()
    );
    assert_ne!(original.points, neighbour.points);

    let mut draws = bevy::ecs::system::SystemState::<bevy_voxel_anim::VoxelDraws>::new(world);
    let mut snapshot = |world: &World| {
        draws.get(world).unwrap().snapshot(
            world.get::<Children>(roots[0]).unwrap(),
            world.resource::<Assets<SkinnedBillboardMaterial>>(),
        )
    };
    let saved = snapshot(world).unwrap();
    world.entity_mut(child).insert(neighbour);
    assert!(snapshot(world).is_err());
    world.entity_mut(child).insert(original.clone());
    assert_eq!(snapshot(world).unwrap().allocation(), saved.allocation());
    let tag = world.get::<MeshTag>(child).unwrap().clone();
    world.entity_mut(child).insert(MeshTag::new(tag.value + 1));
    assert!(snapshot(world).is_err());
    world.entity_mut(child).insert((
        tag,
        BillboardBuffers {
            poses: default(),
            ..original
        },
    ));
    assert!(snapshot(world).is_err());
}

#[test]
fn model_events_evict_only_the_affected_geometry() {
    let mut app = core_app(App::new());
    let (model, animation) = assets(app.world_mut());
    let other = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(demo_model());
    let spawn = |app: &mut App, handle: &Handle<VoxelModelAsset>| {
        let id = spawn_voxel_character(
            &mut app.world_mut().commands(),
            handle.clone(),
            animation.clone(),
            "swing",
            Transform::IDENTITY,
        );
        app.world_mut().flush();
        app.update();
        id
    };
    let first = spawn(&mut app, &model);
    let second = spawn(&mut app, &other);
    let mut draws =
        bevy::ecs::system::SystemState::<bevy_voxel_anim::VoxelDraws>::new(app.world_mut());
    let snapshot = draws
        .get(app.world())
        .unwrap()
        .snapshot(
            app.world().get::<Children>(first).unwrap(),
            app.world().resource::<Assets<SkinnedBillboardMaterial>>(),
        )
        .unwrap();
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 2);
    assert!(app.world().resource::<Assets<Mesh>>().is_empty());
    // One point page and one shared pose table.
    assert_eq!(app.world().resource::<Assets<ShaderBuffer>>().len(), 2);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .get_mut(&model)
        .unwrap()
        .points
        .pop();
    // Bevy publishes asset events in PostUpdate.
    app.update();
    app.update();
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 1);
    let replacement = spawn(&mut app, &model);
    let cache = app.world().resource::<VoxelGeometryCache>();
    assert_eq!((cache.len(), cache.misses()), (2, 3));
    let original = demo_model().points.len();
    assert_eq!(cache.point_count(), 2 * original - 1);
    // The live character keeps both draws while the new spawn uses the reloaded model.
    for (entity, expected) in [(first, original), (replacement, original - 1)] {
        let children = app.world().get::<Children>(entity).unwrap();
        assert_eq!(children.len(), 2);
        for child in children.iter() {
            let world = app.world();
            let draw = world.get::<bevy_voxel_anim::BillboardDraw>(child).unwrap();
            assert_eq!(draw.point_count, expected);
            let points = &world.get::<BillboardBuffers>(child).unwrap().points;
            assert_eq!(points.id(), snapshot.points());
            assert_eq!(points == snapshot.allocation(), entity == first);
            if entity == replacement {
                assert_eq!(points.point_offset() as usize, 2 * original);
            }
        }
    }
    assert!(app.world().resource::<Assets<Mesh>>().is_empty());
    assert_eq!(app.world().resource::<Assets<ShaderBuffer>>().len(), 2);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .remove(model.id());
    app.update();
    app.update();
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 1);
    for id in [first, replacement, second] {
        app.world_mut().despawn(id);
    }
    drop(other);
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(app.world().resource::<VoxelGeometryCache>().len(), 0);
    assert!(app.world().resource::<Assets<Mesh>>().is_empty());
    // A pending capture is now the only owner of the original model's points.
    assert_eq!(snapshot.point_count(), original);
    assert!(
        app.world()
            .resource::<Assets<ShaderBuffer>>()
            .contains(snapshot.points())
    );
    drop(snapshot);
    for _ in 0..5 {
        app.update();
    }
    assert!(app.world().resource::<Assets<ShaderBuffer>>().is_empty());
}

#[test]
fn reserved_assets_can_arrive_in_different_frames() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let animation = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let id = spawn_voxel_character(
        &mut world.commands(),
        model.clone(),
        animation.clone(),
        "swing",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    assert!(app.world().get::<PendingVoxelCharacter>(id).is_some());
    app.world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .insert(animation.id(), demo_animations())
        .unwrap();
    app.update();
    assert!(app.world().get::<PendingVoxelCharacter>(id).is_some());
    assert_eq!(count::<SkinnedBillboard>(app.world_mut()), 0);
    assert_eq!(app.world().resource::<VoxelGeometryCache>().misses(), 0);
    app.world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .insert(model.id(), demo_model())
        .unwrap();
    app.update();
    let world = app.world_mut();
    assert!(world.get::<PendingVoxelCharacter>(id).is_none());
    assert!(world.get::<VoxelSpawnFailed>(id).is_none());
    assert!(world.get::<SkeletonData>(id).is_some());
    assert_eq!(count::<SkinnedBillboard>(world), 2);
}

#[test]
fn invalid_binding_fails_before_creating_geometry() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let (_, animation) = assets(world);
    let model = demo_model();
    // The first missing stick still fits the packed field.
    let missing = u32::try_from(model.stick_particle_indices.len()).unwrap();
    assert!(missing < 17);
    let entities = [missing, 17, 32, u32::MAX].map(|index| {
        let mut model = demo_model();
        model.points[0].bone_index = index;
        let handle = world.resource_mut::<Assets<VoxelModelAsset>>().add(model);
        spawn_voxel_character(
            &mut world.commands(),
            handle,
            animation.clone(),
            "swing",
            Transform::IDENTITY,
        )
    });
    world.flush();
    app.update();
    for entity in entities {
        let reason = &app.world().get::<VoxelSpawnFailed>(entity).unwrap().reason;
        assert!(reason.contains("Voxel 0 references bone"), "{reason}");
    }
    assert!(app.world().resource::<VoxelGeometryCache>().is_empty());
}

#[test]
fn invalid_character_data_fails_once_per_entity() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let (model, animation) = assets(world);
    let mut empty = demo_model();
    empty.points.clear();
    empty.point_count = 0;
    let empty = world.resource_mut::<Assets<VoxelModelAsset>>().add(empty);
    let invalid = spawn_voxel_character(
        &mut world.commands(),
        empty,
        animation.clone(),
        "swing",
        Transform::IDENTITY,
    );
    let missing = spawn_voxel_character(
        &mut world.commands(),
        model,
        animation,
        "missing clip",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    let world = app.world_mut();
    assert!(
        world
            .get::<VoxelSpawnFailed>(invalid)
            .unwrap()
            .reason
            .contains("no renderable voxels")
    );
    assert!(
        world
            .get::<VoxelSpawnFailed>(missing)
            .unwrap()
            .reason
            .contains("missing clip")
    );
    assert_eq!(count::<PendingVoxelCharacter>(world), 0);
    assert_eq!(world.resource::<VoxelGeometryCache>().misses(), 0);
    assert_eq!(count::<SkinnedBillboard>(world), 0);
    world.entity_mut(invalid).remove::<VoxelSpawnFailed>();
    app.update();
    assert!(app.world().get::<VoxelSpawnFailed>(invalid).is_none());
}

#[test]
fn failed_load_stops_polling_even_when_the_other_asset_is_pending() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let animation = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let server = world.resource::<AssetServer>();
    let bad_model = server.load("missing/test.model");
    let bad_animation = server.load("missing/test.animations");
    let first = spawn_voxel_character(
        &mut world.commands(),
        bad_model,
        animation,
        "walking",
        Transform::IDENTITY,
    );
    let second = spawn_voxel_character(
        &mut world.commands(),
        model,
        bad_animation,
        "walking",
        Transform::IDENTITY,
    );
    world.flush();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while count::<PendingVoxelCharacter>(app.world_mut()) > 0 {
        app.update();
        assert!(
            std::time::Instant::now() < deadline,
            "failed loads still pending"
        );
        std::thread::yield_now();
    }
    let world = app.world_mut();
    assert!(
        world
            .get::<VoxelSpawnFailed>(first)
            .unwrap()
            .reason
            .contains("Model load failed")
    );
    assert!(
        world
            .get::<VoxelSpawnFailed>(second)
            .unwrap()
            .reason
            .contains("Animation load failed")
    );
    assert_eq!(count::<SkinnedBillboard>(world), 0);
}
