#[test]
fn coverage_is_per_camera_and_drops_disabled_or_capture_views() {
    use bevy::{ecs::system::RunSystemOnce, render::MainWorld};

    let mut model = crate::plugin_tests::arm();
    model.rest_particle_positions = vec![Vec3::ZERO];
    model.points[0].position = bevy_rwr_assets::VoxelPosition::new(0, 0, 22).unwrap();
    let bounds = crate::BoneBounds::new(&model.points);
    let mut main = MainWorld::default();
    let mut render = World::new();
    let draw = render.spawn_empty().id();
    main.spawn((
        RenderEntity::from(draw),
        BillboardDraw { point_count: 1 },
        crate::proximity::from_model(&model, &bounds),
        GlobalTransform::IDENTITY,
    ));
    let mut camera = |z| {
        let view = render.spawn_empty().id();
        let entity = main
            .spawn((
                Camera3d::default(),
                RenderEntity::from(view),
                VoxelCameraFade,
                GlobalTransform::from_translation(Vec3::Z * z),
            ))
            .id();
        (entity, view)
    };
    let (a, hidden) = camera(12.);
    let (b, partial) = camera(12.);
    // At 30 the automatic 20–40 fade is halfway, while explicit 15–30 is opaque.
    let (_, automatic) = camera(30.);
    let (c, opaque) = camera(30.);
    main.entity_mut(c).insert(VoxelCameraFadeRange::default());
    main.entity_mut(b)
        .insert(VoxelCameraFadeRange::new(4., 20.).unwrap());
    render.init_resource::<Views>();
    render.insert_resource(main);
    render.run_system_once(extract).unwrap();
    let views = render.resource::<Views>();
    assert_eq!(views.cameras[&hidden].nearby, [(draw, 0.)]);
    assert_eq!(views.cameras[&partial].nearby, [(draw, 0.5)]);
    assert_eq!(views.cameras[&automatic].nearby, [(draw, 0.5)]);
    assert_eq!(views.cameras[&opaque].nearby, []);
    let mut main = render.resource_mut::<MainWorld>();
    main.entity_mut(a).remove::<VoxelCameraFade>();
    main.entity_mut(b).insert(BillboardCapture::new(draw));
    render.run_system_once(extract).unwrap();
    let views = render.resource::<Views>();
    assert!(views.get(hidden).is_none());
    assert!(views.get(partial).is_none());
}
