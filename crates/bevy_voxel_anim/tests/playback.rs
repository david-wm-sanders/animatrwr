use bevy::{prelude::*, render::storage::ShaderBuffer};
use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
use bevy_voxel_anim::{
    BillboardBuffers, BillboardDraw, BillboardError, SkinnedUniforms, SnapshotError,
    VoxelGeometryCache, components::SkinnedBillboard, prelude::*,
};

fn core_app(mut app: App) -> App {
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .add_plugins(bevy::mesh::MeshPlugin)
        .init_asset::<ShaderBuffer>()
        .add_plugins(VoxelAnimPlugin);
    app
}

fn host_with_rwr_assets() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy_rwr_assets::RwrAssetPlugin,
    ))
    .add_plugins(bevy::mesh::MeshPlugin)
    .init_asset::<ShaderBuffer>();
    app
}

#[test]
fn animation_plugin_reuses_explicit_asset_registration() {
    use bevy_rwr_assets::RwrAssetPlugin;
    let mut app = host_with_rwr_assets();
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
fn standalone_reader_sees_the_final_pose_once_in_the_spawn_update() {
    for execution in [
        VoxelPlaybackExecution::Serial,
        VoxelPlaybackExecution::Parallel,
    ] {
        check_standalone_spawn(execution);
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "The fixture has one known clip and each completion has a pose"
)]
fn check_standalone_spawn(execution: VoxelPlaybackExecution) {
    #[derive(Resource, Default)]
    struct Completions(Vec<Vec3>);

    let mut app = App::new();
    if execution == VoxelPlaybackExecution::Parallel {
        app.insert_resource(execution);
    }
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin))
        .init_resource::<Completions>();
    let (model, clips) = assets(app.world_mut());
    let end = {
        let mut animations = app
            .world_mut()
            .resource_mut::<Assets<VoxelAnimationAsset>>();
        let mut asset = animations.get_mut(&clips).unwrap();
        asset.clips[0].looped = false;
        asset.clips[0].end_time
    };

    app.add_systems(
        Update,
        (
            (move |mut commands: Commands| {
                spawn_voxel_character_with_playback(
                    &mut commands,
                    model.clone(),
                    clips.clone(),
                    Transform::IDENTITY,
                    AnimationPlayer {
                        clip_name: "swing".into(),
                        time: end,
                        playing: true,
                        speed: 1.0,
                    },
                );
            })
            .run_if(run_once)
            .in_set(VoxelSpawnSet::Configure),
            (|mut finished: MessageReader<AnimationFinished>,
              poses: Query<&SkeletonData>,
              mut seen: ResMut<Completions>| {
                for message in finished.read() {
                    let pose = poses.get(message.entity).unwrap();
                    seen.0.push(pose.particle_positions[2]);
                }
            })
            .after(VoxelAnimSet::Animate),
        ),
    );

    for _ in 0..2 {
        app.update();
        assert_eq!(
            app.world().resource::<Completions>().0,
            [Vec3::new(2., 2., 0.)]
        );
    }
    assert_eq!(
        app.world().resource::<VoxelPlaybackStatus>().requested,
        execution
    );
}

#[test]
fn configured_character_reaches_debug_draw_and_visibility_in_one_update() {
    for execution in [
        VoxelPlaybackExecution::Serial,
        VoxelPlaybackExecution::Parallel,
    ] {
        check_rendered_spawn(execution);
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "The fixture publishes exactly one character and draw"
)]
fn check_rendered_spawn(execution: VoxelPlaybackExecution) {
    use bevy::camera::visibility::VisibilitySystems;

    let mut app = host_with_rwr_assets();
    if execution == VoxelPlaybackExecution::Parallel {
        app.insert_resource(execution);
    }
    let (model, clips) = assets(app.world_mut());
    let rotation = RotationSettings {
        method: RotationMethod::ShortestArc,
        ..default()
    };
    app.insert_resource(rotation)
        .insert_resource(VoxelRenderSettings {
            bone_colors: true,
            ..default()
        })
        .add_plugins((TransformPlugin, VoxelAnimPlugin));

    app.add_systems(
        Update,
        (
            (move |mut commands: Commands| {
                spawn_voxel_character(
                    &mut commands,
                    model.clone(),
                    clips.clone(),
                    "swing",
                    Transform::from_scale(Vec3::splat(0.25)),
                );
            })
            .in_set(VoxelSpawnSet::Configure),
            // The viewer can select a pose between preparation and animation.
            (|mut players: Query<&mut AnimationPlayer>| {
                let mut player = players.single_mut().unwrap();
                player.playing = false;
                player.time = 0.5;
            })
            .after(VoxelSpawnSet::Prepare)
            .before(VoxelAnimSet::Animate),
            (|poses: Query<&SkeletonData>, draws: Query<&SkinnedUniforms>| {
                let pose = poses.single().unwrap();
                assert_eq!(pose.particle_positions[2], Vec3::new(1., 3., 0.));
                assert_eq!(draws.single().unwrap().bone_color_mode, 1);
            })
            .in_set(VoxelAnimSet::DebugDraw),
        ),
    )
    .add_systems(
        PostUpdate,
        assert_billboards_in_bounds.in_set(VisibilitySystems::CheckVisibility),
    );

    app.update();
    assert_eq!(*app.world().resource::<RotationSettings>(), rotation);
    assert_eq!(
        app.world().resource::<VoxelPlaybackStatus>().requested,
        execution
    );
}

#[test]
fn plugin_embeds_render_shaders_without_a_render_app() {
    use bevy::shader::ShaderLoader;
    use std::time::{Duration, Instant};

    let mut app = core_app(App::new());
    app.init_asset::<Shader>()
        .register_asset_loader(ShaderLoader);
    let server = app.world().resource::<AssetServer>();
    let shaders = [
        #[cfg(feature = "visibility-probe")]
        "embedded://bevy_animated_pointclouds/render/diagnostics/probe/owners.wesl",
        "embedded://bevy_animated_pointclouds/voxel_commands.wesl",
        "embedded://bevy_animated_pointclouds/voxel_visibility.wesl",
        "embedded://bevy_animated_pointclouds/surface_composite.wesl",
        "embedded://bevy_animated_pointclouds/shaders/formats/position_colour.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/project_static.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/selection.wesl",
        "embedded://bevy_animated_pointclouds/skinned_billboard.wesl",
        "embedded://bevy_animated_pointclouds/skin_centres.wesl",
        "embedded://bevy_animated_pointclouds/shaders/formats/voxel8.wesl",
        "embedded://bevy_animated_pointclouds/shaders/animation/skinning.wesl",
        "embedded://bevy_animated_pointclouds/shaders/common/colour.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/camera.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/distribute.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/contours.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/footprint.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/candidate.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/compact.wesl",
        "embedded://bevy_animated_pointclouds/shaders/raster/atlas.wesl",
    ]
    .map(|path| server.load::<Shader>(path));
    let start = Instant::now();
    loop {
        app.update();
        let loaded = app.world().resource::<Assets<Shader>>();
        if shaders.iter().all(|handle| loaded.contains(handle)) {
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
fn draw_pose(world: &World, entity: Entity) -> &Pose {
    let child = world.get::<BillboardBuffers>(entity).unwrap();
    let index = world.get::<bevy::mesh::MeshTag>(entity).unwrap().value as usize;
    &world
        .resource::<Assets<ShaderBuffer>>()
        .get(&child.poses)
        .unwrap()
        .cast_slice::<Pose>()
        .unwrap()[index]
}

fn rendered_host(execution: VoxelPlaybackExecution) -> App {
    let mut app = App::new();
    app.insert_resource(execution);
    core_app(app)
}

#[test]
fn shared_slots_survive_growth_and_recycle_without_aliasing() {
    for mode in [
        VoxelPlaybackExecution::Serial,
        VoxelPlaybackExecution::Parallel,
    ] {
        check_slot_reuse(rendered_host(mode));
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "Prepared roots must have live poses and tagged billboard children"
)]
fn check_slot_reuse(mut app: App) {
    use bevy::mesh::MeshTag;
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
        let expected = &world.get::<SkeletonData>(root).unwrap().skin_matrices;
        let children = world.get::<Children>(root).unwrap();
        assert_eq!(children.len(), 1);
        let child = children[0];
        assert_eq!(draw_pose(world, child), expected);
        assert_eq!(
            world.get::<GlobalTransform>(root),
            world.get::<GlobalTransform>(child)
        );
        (
            world.get::<MeshTag>(child).unwrap().value,
            world.get::<BillboardBuffers>(child).unwrap().poses.id(),
        )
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
fn poses_update_once_and_colour_changes_leave_buffers_untouched() {
    for mode in [
        VoxelPlaybackExecution::Serial,
        VoxelPlaybackExecution::Parallel,
    ] {
        check_pose_changes(rendered_host(mode));
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "The test fixture requires a resident clip, player and prepared draw"
)]
fn check_pose_changes(mut app: App) {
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
    let mut buffer_events = app
        .world()
        .resource::<Messages<AssetEvent<ShaderBuffer>>>()
        .get_cursor_current();
    // Compare change ticks independently of ShaderBuffer events. Toggling
    // the palette changes the draw without touching the pose table.
    let mut previous_palette = false;
    let mut check = |app: &mut App, pose_changed: bool| {
        let tick = |world: &World, child: Entity| {
            world
                .entity(child)
                .get_ref::<SkinnedUniforms>()
                .unwrap()
                .last_changed()
        };
        let child = app.world().get::<Children>(id).unwrap()[0];
        let previous = tick(app.world(), child);
        app.update();
        assert_billboards_in_bounds(app.world_mut());
        let world = app.world();
        let buffer_changes = buffer_events
            .read(world.resource::<Messages<AssetEvent<ShaderBuffer>>>())
            .filter(|event| matches!(event, AssetEvent::Modified { .. }))
            .count();
        assert_eq!(buffer_changes, usize::from(pose_changed));
        let settings = world.resource::<VoxelRenderSettings>();
        assert_eq!(
            tick(world, child) != previous,
            previous_palette != settings.bone_colors
        );
        let expected = if settings.bypass_skinning {
            [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES]
        } else {
            world.get::<SkeletonData>(id).unwrap().skin_matrices
        };
        assert_eq!(*draw_pose(world, child), expected);
        assert_eq!(
            world.get::<SkinnedUniforms>(child).unwrap().bone_color_mode,
            u32::from(settings.bone_colors)
        );
        previous_palette = settings.bone_colors;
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
    reason = "Every prepared billboard needs its model and pose"
)]
fn assert_billboards_in_bounds(world: &mut World) {
    use bevy::camera::{primitives::Aabb, visibility::NoFrustumCulling};
    let mut draws = world.query::<(
        Entity,
        &SkinnedBillboard,
        &GlobalTransform,
        &Aabb,
        Has<NoFrustumCulling>,
    )>();
    let models = world.resource::<Assets<VoxelModelAsset>>();
    assert_eq!(draws.iter(world).count(), 1);
    for (entity, instance, transform, bounds, disabled) in draws.iter(world) {
        assert!(!disabled);
        let u = world.get::<SkinnedUniforms>(entity).unwrap();
        let bones = draw_pose(world, entity);
        let size = u.point_size.max(u.point_size + 2. * u.outline_offset);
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
fn characters_share_a_pose_buffer_until_the_last_character_despawns() {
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
        let mut query = world.query::<(&bevy_voxel_anim::BillboardDraw, &BillboardBuffers)>();
        query
            .iter(world)
            .map(|(draw, buffers)| (draw.point_count, buffers.points.clone(), buffers.poses.id()))
            .collect::<Vec<_>>()
    };
    let draws = handles(world);
    assert_eq!(draws.len(), 2);
    let (point_count, buffer, poses) = &draws[0];
    assert!(draws.iter().all(|pass| pass == &draws[0]));
    world.despawn(first);
    app.update();
    assert_eq!(handles(app.world_mut()), draws[..1]);
    app.world_mut().despawn(second);
    app.update();
    app.update();
    assert!(
        !app.world()
            .resource::<Assets<ShaderBuffer>>()
            .contains(*poses)
    );
    spawn(app.world_mut());
    app.world_mut().flush();
    app.update();
    let draws = handles(app.world_mut());
    assert_eq!(draws.len(), 1);
    assert_ne!(draws[0].2, *poses);
    assert!(
        draws
            .iter()
            .all(|(n, b, _)| (n, b) == (point_count, buffer))
    );
    let cache = app.world().resource::<VoxelGeometryCache>();
    assert_eq!((cache.misses(), cache.hits()), (1, 2));
    assert_eq!(cache.point_count(), demo_model().points.len());
}

#[test]
fn local_appearance_overrides_follow_the_live_draw_and_snapshot_extent_is_frozen() {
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
            .snapshot(world.get::<Children>(root).unwrap())
            .unwrap()
    };
    let main = capture(world).entity();
    world.resource_mut::<VoxelRenderSettings>().bone_colors = true;
    world.entity_mut(main).insert(BoneColorOverride(false));
    let mut settings = world.get_mut::<SkinnedUniforms>(main).unwrap();
    settings.point_size = 3.;
    settings.outline_offset = 0.5;
    settings.outline_depth_offset = 4.;
    app.update();

    let world = app.world_mut();
    let mode = |world: &World, child| world.get::<SkinnedUniforms>(child).unwrap().bone_color_mode;
    assert_eq!(mode(world, main), 0);
    let saved = capture(world);
    world.entity_mut(main).remove::<BoneColorOverride>();
    let mut appearance = world.get_mut::<SkinnedUniforms>(main).unwrap();
    appearance.outline_depth_offset = 5.;
    appearance.point_size = 6.;
    appearance.outline_offset = -1.;
    app.update();
    assert_eq!(mode(app.world(), main), 1);
    assert_eq!(saved.billboard_extent().unwrap(), (2., 4.));
    assert_eq!(capture(app.world()).billboard_extent().unwrap(), (3., 5.));
    assert_billboards_in_bounds(app.world_mut());
}

#[test]
fn snapshots_reject_missing_or_ambiguous_draws_and_invalid_slots() {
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
        draws
            .get(world)
            .unwrap()
            .snapshot(world.get::<Children>(roots[0]).unwrap())
    };
    let saved = snapshot(world).unwrap();
    // A capture never guesses between two draws, even on the same page.
    world.entity_mut(other).insert(ChildOf(roots[0]));
    assert!(matches!(snapshot(world), Err(SnapshotError::DuplicateDraw)));
    world.entity_mut(other).insert(ChildOf(roots[1]));
    world.entity_mut(child).remove::<BillboardBuffers>();
    assert!(matches!(snapshot(world), Err(SnapshotError::MissingDraw)));
    world.entity_mut(child).insert(original.clone());
    assert_eq!(snapshot(world).unwrap().allocation(), saved.allocation());
    let count = saved.point_count();
    world.get_mut::<BillboardDraw>(child).unwrap().point_count = count + 1;
    assert!(
        matches!(snapshot(world), Err(SnapshotError::PointCountMismatch { draw, allocated })
        if draw == count + 1 && allocated == count)
    );
    world.get_mut::<BillboardDraw>(child).unwrap().point_count = count;
    let appearance = *world.get::<SkinnedUniforms>(child).unwrap();
    world.get_mut::<SkinnedUniforms>(child).unwrap().point_size = 0.;
    assert!(matches!(
        snapshot(world),
        Err(SnapshotError::Billboard(BillboardError::InvalidWidth(0.)))
    ));
    world.entity_mut(child).insert(appearance);
    let tag = world.get::<MeshTag>(child).unwrap().clone();
    world.entity_mut(child).insert(MeshTag::new(65_536));
    assert!(matches!(
        snapshot(world),
        Err(SnapshotError::MissingPose(65_536))
    ));
    let slot = tag.value;
    world.entity_mut(child).insert((
        tag,
        BillboardBuffers {
            poses: default(),
            ..original
        },
    ));
    assert!(matches!(snapshot(world), Err(SnapshotError::MissingPose(actual)) if actual == slot));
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
        .snapshot(app.world().get::<Children>(first).unwrap())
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
    // The live draw keeps the original range while the new spawn uses the reloaded model.
    for (entity, expected) in [(first, original), (replacement, original - 1)] {
        let children = app.world().get::<Children>(entity).unwrap();
        assert_eq!(children.len(), 1);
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
    check_frozen_after_eviction(&mut app, snapshot).expect("missing frozen draw");
}

fn check_frozen_after_eviction(
    app: &mut App,
    snapshot: bevy_voxel_anim::VoxelSnapshot,
) -> Option<()> {
    let original = snapshot.point_count();
    let offset = snapshot.allocation().point_offset();
    let page = snapshot.points();
    let frozen = snapshot.spawn_frozen(&mut app.world_mut().commands(), default());
    app.world_mut().flush();
    app.update();
    let bindings = app.world().get::<BillboardBuffers>(frozen)?;
    assert_eq!(bindings.points.id(), page);
    assert_eq!(bindings.points.point_offset(), offset);
    assert_eq!(bindings.points.point_count(), original);
    assert_eq!(
        app.world()
            .get::<bevy::mesh::MeshTag>(frozen)
            .map(|tag| tag.value),
        Some(0)
    );
    let pages = app.world().resource::<Assets<ShaderBuffer>>();
    assert!(pages.contains(page));
    assert_eq!(
        pages
            .get(&bindings.poses)
            .and_then(ShaderBuffer::cast_slice::<Mat4>)
            .map(<[Mat4]>::len),
        Some(bevy_rwr_assets::MAX_BONES)
    );
    app.world_mut().despawn(frozen);
    for _ in 0..5 {
        app.update();
    }
    assert!(app.world().resource::<Assets<ShaderBuffer>>().is_empty());
    Some(())
}

#[test]
fn reserved_assets_can_arrive_in_different_frames() {
    for model_first in [true, false] {
        let mut app = core_app(App::new());
        let world = app.world_mut();
        let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
        let animation = world
            .resource::<Assets<VoxelAnimationAsset>>()
            .reserve_handle();
        let id = spawn_voxel_character_with_playback(
            &mut world.commands(),
            model.clone(),
            animation.clone(),
            Transform::from_xyz(2., 3., 4.),
            AnimationPlayer {
                clip_name: "swing".into(),
                time: 0.5,
                speed: -0.75,
                playing: false,
            },
        );
        world.flush();
        world.entity_mut(id).insert(Name::new("host"));
        app.update();

        for insert_model in [model_first, !model_first] {
            let world = app.world_mut();
            assert!(world.get::<PendingVoxelCharacter>(id).is_some());
            assert!(world.get::<AnimationPlayer>(id).is_none());
            assert!(world.get::<VoxelSpawnFailed>(id).is_none());
            assert_eq!(count::<SkinnedBillboard>(world), 0);
            assert_eq!(world.resource::<VoxelGeometryCache>().misses(), 0);
            if insert_model {
                world
                    .resource_mut::<Assets<VoxelModelAsset>>()
                    .insert(model.id(), demo_model())
                    .unwrap();
            } else {
                world
                    .resource_mut::<Assets<VoxelAnimationAsset>>()
                    .insert(animation.id(), demo_animations())
                    .unwrap();
            }
            app.update();
        }

        // The second arrival must publish the complete character in this update.
        let world = app.world_mut();
        assert!(world.get::<PendingVoxelCharacter>(id).is_none());
        assert!(world.get::<VoxelSpawnFailed>(id).is_none());
        assert_eq!(world.get::<Name>(id).unwrap().as_str(), "host");
        assert_eq!(
            world.get::<Transform>(id).unwrap().translation,
            Vec3::new(2., 3., 4.)
        );
        let player = world.get::<AnimationPlayer>(id).unwrap();
        assert!(!player.playing);
        assert_eq!((player.time, player.speed), (0.5, -0.75));
        let pose = world.get::<SkeletonData>(id).unwrap();
        assert_eq!(pose.particle_positions[2], Vec3::new(1., 3., 0.));
        let child = world.get::<Children>(id).unwrap()[0];
        assert_eq!(world.get::<SkinnedBillboard>(child).unwrap().skeleton, id);
        assert_eq!(draw_pose(world, child), &pose.skin_matrices);
        assert_eq!(count::<SkinnedBillboard>(world), 1);
    }
}

#[test]
fn known_invalid_input_fails_while_the_other_handle_is_pending() {
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let pending_model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let pending_clips = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let mut empty = demo_model();
    empty.points.clear();
    empty.point_count = 0;
    let empty = world.resource_mut::<Assets<VoxelModelAsset>>().add(empty);
    let clips = world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(demo_animations());
    let invalid = spawn_voxel_character(
        &mut world.commands(),
        empty,
        pending_clips,
        "swing",
        Transform::IDENTITY,
    );
    let missing = spawn_voxel_character(
        &mut world.commands(),
        pending_model,
        clips,
        "missing",
        Transform::IDENTITY,
    );
    world.flush();
    app.update();
    let world = app.world_mut();
    assert!(matches!(
        world.get::<VoxelSpawnFailed>(invalid).unwrap().reason,
        VoxelSpawnError::EmptyModel
    ));
    assert!(
        matches!(&world.get::<VoxelSpawnFailed>(missing).unwrap().reason,
        VoxelSpawnError::ClipNotFound(name) if name == "missing")
    );
    assert_eq!(count::<PendingVoxelCharacter>(world), 0);
    assert_eq!(count::<AnimationPlayer>(world), 0);
    assert_eq!(count::<SkinnedBillboard>(world), 0);
    assert!(world.resource::<VoxelGeometryCache>().is_empty());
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
    let indices = [missing, 17, 32, u32::MAX];
    let entities = indices.map(|index| {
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
    for (entity, expected) in entities.into_iter().zip(indices) {
        let reason = &app.world().get::<VoxelSpawnFailed>(entity).unwrap().reason;
        assert!(
            matches!(reason, VoxelSpawnError::InvalidBone { index: 0, bone, supported }
            if *bone == expected && *supported == model.stick_particle_indices.len()),
            "{reason}"
        );
        assert!(app.world().get::<Children>(entity).is_none());
    }
    assert!(app.world().resource::<VoxelGeometryCache>().is_empty());
}

#[test]
fn invalid_character_data_fails_once_per_entity() {
    #[derive(Resource, Default)]
    struct Failures(usize);
    let mut app = core_app(App::new());
    app.init_resource::<Failures>().add_systems(
        Update,
        (|added: Query<Entity, Added<VoxelSpawnFailed>>, mut failures: ResMut<Failures>| {
            failures.0 += added.iter().count();
        })
        .after(VoxelAnimSet::Spawn),
    );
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
    for id in [invalid, missing] {
        world.entity_mut(id).insert(Name::new("host"));
    }
    app.update();
    let world = app.world_mut();
    assert!(matches!(
        world.get::<VoxelSpawnFailed>(invalid).unwrap().reason,
        VoxelSpawnError::EmptyModel
    ));
    assert!(
        matches!(&world.get::<VoxelSpawnFailed>(missing).unwrap().reason,
        VoxelSpawnError::ClipNotFound(name) if name == "missing clip")
    );
    assert_eq!(world.resource::<Failures>().0, 2);
    for id in [invalid, missing] {
        assert_eq!(world.get::<Name>(id).unwrap().as_str(), "host");
        assert!(world.get::<SkeletonData>(id).is_none());
        assert!(world.get::<Children>(id).is_none());
        assert!(world.get::<AnimationPlayer>(id).is_none());
    }
    assert_eq!(count::<PendingVoxelCharacter>(world), 0);
    assert_eq!(world.resource::<VoxelGeometryCache>().misses(), 0);
    assert_eq!(count::<SkinnedBillboard>(world), 0);
    world.entity_mut(invalid).remove::<VoxelSpawnFailed>();
    app.update();
    assert!(app.world().get::<VoxelSpawnFailed>(invalid).is_none());
    assert_eq!(app.world().resource::<Failures>().0, 2);
}

#[test]
fn failed_load_stops_polling_even_when_the_other_asset_is_pending() {
    use bevy::asset::{AssetLoadError, LoadState};
    use std::{error::Error, sync::Arc};
    let mut app = core_app(App::new());
    let world = app.world_mut();
    let model = world.resource::<Assets<VoxelModelAsset>>().reserve_handle();
    let animation = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .reserve_handle();
    let server = world.resource::<AssetServer>();
    let bad_model = server.load::<VoxelModelAsset>("missing/test.model");
    let bad_animation = server.load::<VoxelAnimationAsset>("missing/test.animations");
    let first = spawn_voxel_character(
        &mut world.commands(),
        bad_model.clone(),
        animation,
        "walking",
        Transform::IDENTITY,
    );
    let second = spawn_voxel_character(
        &mut world.commands(),
        model,
        bad_animation.clone(),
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
    let server = world.resource::<AssetServer>();
    for (entity, state) in [
        (first, server.load_state(bad_model.id())),
        (second, server.load_state(bad_animation.id())),
    ] {
        let LoadState::Failed(original) = state else {
            panic!("expected failed load");
        };
        let reason = &world.get::<VoxelSpawnFailed>(entity).unwrap().reason;
        let source = match reason {
            VoxelSpawnError::ModelLoad(error) if entity == first => error,
            VoxelSpawnError::AnimationLoad(error) if entity == second => error,
            _ => panic!("unexpected failure: {reason}"),
        };
        assert!(Arc::ptr_eq(source, &original));
        let cause = reason
            .source()
            .unwrap()
            .downcast_ref::<Arc<AssetLoadError>>()
            .unwrap();
        assert!(Arc::ptr_eq(cause, &original));
        assert!(world.get::<Children>(entity).is_none());
    }
    assert_eq!(count::<SkinnedBillboard>(world), 0);
}

#[test]
fn renderer_is_shared_and_playback_only_stays_independent() {
    use bevy_animated_pointclouds::{AnimatedPointCloudPlugin, Registry};
    use bevy_voxel_anim::{VoxelAnimPlugin, VoxelPlaybackPlugin};
    for first in [false, true] {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        if first {
            app.add_plugins(AnimatedPointCloudPlugin);
        }
        app.add_plugins(VoxelAnimPlugin);
        assert!(app.world().contains_resource::<Registry>());
        assert_eq!(app.get_added_plugins::<AnimatedPointCloudPlugin>().len(), 1);
    }
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
    assert!(!app.world().contains_resource::<Registry>());
}
