use super::*;
use bevy::{
    ecs::system::RunSystemOnce,
    render::{MainWorld, storage::ShaderBuffer},
};

#[test]
fn eligibility_keeps_offscreen_draws_but_respects_hierarchy_layers_and_camera_state() {
    let mut main = MainWorld::default();
    let mut render = World::new();
    render.init_resource::<Candidates>();
    render.init_resource::<VoxelBindGroups>();

    let mut pool = crate::point_pool::PointPool::default();
    let mut assets = Assets::<ShaderBuffer>::default();
    let points = pool
        .allocate(&[crate::point_pool::tests::point(1)], &mut assets)
        .unwrap();
    let pose = assets.add(ShaderBuffer::from(vec![
        [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
    ]));
    let mut spawn = |inherited, layer| {
        let entity = render.spawn_empty().id();
        let source = main
            .spawn((
                RenderEntity::from(entity),
                BillboardDraw { point_count: 1 },
                BillboardBuffers {
                    points: points.clone(),
                    poses: pose.clone(),
                },
                inherited,
                ViewVisibility::HIDDEN,
                RenderLayers::layer(layer),
                Aabb::from_min_max(Vec3::ZERO, Vec3::ONE),
            ))
            .id();
        (source, entity)
    };
    let (_, a) = spawn(InheritedVisibility::VISIBLE, 0);
    let (_, b) = spawn(InheritedVisibility::VISIBLE, 0);
    let (snapshot, frozen) = spawn(InheritedVisibility::VISIBLE, 1);
    let (_, hidden) = spawn(InheritedVisibility::HIDDEN, 0);
    let (_, excluded) = spawn(InheritedVisibility::VISIBLE, 2);

    let mut camera = |layer, is_active| {
        let id = render.spawn_empty().id();
        let source = main
            .spawn((
                Camera3d::default(),
                Camera {
                    is_active,
                    ..default()
                },
                RenderEntity::from(id),
                RenderLayers::layer(layer),
            ))
            .id();
        (source, id)
    };
    let (source, live) = camera(0, true);
    let (_, photo) = camera(1, true);
    camera(2, false);
    render.insert_resource(main);
    render.run_system_once(extract).unwrap();
    let frame = render.resource::<Candidates>();
    assert_eq!(frame.views.len(), 2);
    assert_eq!(frame.draws.len(), 3);
    assert!(!frame.draws.contains_key(&hidden));
    assert!(!frame.draws.contains_key(&excluded));
    let eligible = |view| {
        &frame
            .views
            .iter()
            .find(|v| v.camera == view)
            .unwrap()
            .eligible
    };
    assert_eq!(eligible(live).len(), 2);
    assert!(eligible(live).contains(&a) && eligible(live).contains(&b));
    assert_eq!(eligible(photo), &[frozen]);

    // A still-eligible entity can replace both its buffers and its bounds.
    let replacement = pool
        .allocate(&[crate::point_pool::tests::point(2)], &mut assets)
        .unwrap();
    render
        .resource_mut::<MainWorld>()
        .entity_mut(snapshot)
        .insert((
            BillboardBuffers {
                points: replacement.clone(),
                poses: pose,
            },
            GlobalTransform::from_translation(Vec3::X),
        ));

    render
        .resource_mut::<MainWorld>()
        .get_mut::<Camera>(source)
        .unwrap()
        .is_active = false;
    render.run_system_once(extract).unwrap();
    let frame = render.resource::<Candidates>();
    assert_eq!(frame.views.len(), 1);
    assert_eq!(frame.draws.len(), 1);
    assert_eq!(frame.draws[&frozen].buffers.points, replacement);
    assert!((frame.draws[&frozen].bounds.sphere.x - 1.5).abs() < f32::EPSILON);
}

#[test]
fn bounds_preserve_world_axes_and_uncullable_draws() {
    let world = GlobalTransform::from(Transform {
        scale: Vec3::new(-2., 3., 0.5),
        rotation: Quat::from_rotation_y(0.7),
        translation: Vec3::new(5., -3., 7.),
    });
    let aabb = Aabb::from_min_max(Vec3::ZERO, Vec3::new(2., 4., 8.));
    let b = Bounds::new(&world, Some(&aabb), None, false);
    assert_eq!(
        b.sphere.truncate(),
        world.transform_point(Vec3::new(1., 2., 4.))
    );
    assert!((b.sphere.w - world.radius_vec3a(aabb.half_extents)).abs() < 1e-5);
    for normal in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE.normalize()] {
        let radius: f32 = b
            .axes
            .iter()
            .map(|axis| normal.dot(axis.truncate()).abs())
            .sum();
        assert!(
            (radius - aabb.relative_radius(&normal.into(), &world.affine().matrix3)).abs() < 1e-5
        );
    }
    assert!(Bounds::new(&world, Some(&aabb), None, true).sphere.w < 0.);
    assert!(Bounds::new(&world, None, None, false).sphere.w < 0.);
}
