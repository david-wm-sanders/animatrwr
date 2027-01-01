use super::*;
use bevy::{
    math::{Affine3, Affine3Ext},
    mesh::MeshTag,
    render::MainWorld,
};

fn check_extraction(render: &mut World, entity: Entity, visible: bool, valid: bool) {
    use bevy::ecs::system::RunSystemOnce;
    render.run_system_once(extract_billboards).unwrap();
    assert_eq!(render.get::<BillboardBuffers>(entity).is_some(), visible);
    let mut table = render.resource_mut::<instances::CloudInstanceTable>();
    table.sync(1);
    assert_eq!(table.row(entity).is_some(), valid);
}

fn extracted_draw() -> (World, Entity, Entity) {
    let mut main = MainWorld::default();
    let mut render = World::new();
    render.init_resource::<VoxelBindGroups>();
    render.init_resource::<crate::VoxelOutlineSettings>();
    render.init_resource::<instances::CloudInstanceTable>();
    let mut pool = crate::point_pool::PointPool::default();
    let mut buffers = Assets::default();
    let model =
        bevy_rwr_assets::parse_voxel_model(include_str!("../../../examples/assets/arm.model"))
            .unwrap();
    let first = pool.allocate(&model.points, &mut buffers).unwrap();
    let points = pool.allocate(&model.points, &mut buffers).unwrap();
    let transform = GlobalTransform::from(Transform {
        translation: Vec3::new(-12., 2., 18.),
        rotation: Quat::from_rotation_y(0.4),
        scale: Vec3::new(1., 2., 0.75),
    });
    let bindings = BillboardBuffers {
        points: points.clone(),
        poses: buffers.add(ShaderBuffer::from(vec![
            [Mat4::IDENTITY;
                bevy_rwr_assets::MAX_BONES];
            8
        ])),
    };
    let entity = render.spawn_empty().id();
    let source = main
        .spawn((
            RenderEntity::from(entity),
            BillboardDraw {
                point_count: points.point_count(),
            },
            transform,
            MeshTag::new(7),
            SkinnedUniforms::default(),
            bindings.clone(),
            ViewVisibility::VISIBLE,
        ))
        .id();
    main.insert_resource(buffers);
    render.insert_resource(main);
    check_extraction(&mut render, entity, true, true);
    let (_, instance) = render
        .resource::<instances::CloudInstanceTable>()
        .row(entity)
        .unwrap();
    assert_eq!(
        Affine3::from_transpose(instance.world_from_local),
        Affine3::from(transform.affine())
    );
    assert_eq!(instance.packed_pose_palette_bias, 0x8200_0007);
    assert_eq!(instance.packed_widths, 0x4cc0_4b80); // 19 and 15 tenths
    assert_eq!(instance.point_offset as usize, first.point_count());
    assert_eq!(render.get::<BillboardBuffers>(entity), Some(&bindings));
    (render, entity, source)
}

#[test]
fn outline_settings_only_affect_live_draws() {
    let (mut render, entity, source) = extracted_draw();
    let outline = |world: &World| {
        world
            .resource::<instances::CloudInstanceTable>()
            .row(entity)
            .unwrap()
            .1
            .packed_outline_color
    };
    let frozen = outline(&render);
    render
        .resource_mut::<MainWorld>()
        .insert_resource(crate::VoxelOutlineSettings {
            enabled: false,
            ..default()
        });
    check_extraction(&mut render, entity, true, true);
    assert_ne!(frozen, 0);
    assert_eq!(outline(&render), frozen);
    render
        .resource_mut::<MainWorld>()
        .entity_mut(source)
        .insert(crate::components::SkinnedBillboard {
            skeleton: Entity::PLACEHOLDER,
            model: default(),
        });
    check_extraction(&mut render, entity, true, true);
    assert_eq!(outline(&render), 0);
}

#[test]
fn malformed_pages_clear_draw_and_row_until_repaired() {
    let (mut render, entity, source) = extracted_draw();
    let buffers = render.get::<BillboardBuffers>(entity).unwrap().clone();
    for id in [buffers.poses.id(), buffers.points.id()] {
        let resize = |render: &mut World, size| {
            let mut main = render.resource_mut::<MainWorld>();
            let mut pages = main.resource_mut::<Assets<ShaderBuffer>>();
            let mut page = pages.get_mut(id).unwrap();
            let previous = page.buffer_size();
            page.resize(size);
            previous
        };
        let original = resize(&mut render, 1);
        check_extraction(&mut render, entity, false, false);
        resize(&mut render, original);
        check_extraction(&mut render, entity, true, true);
    }
    render.resource_mut::<MainWorld>().despawn(source);
    // Render-world entity removal is handled separately by Bevy's sync system.
    render.despawn(entity);
    check_extraction(&mut render, entity, false, false);
}

#[test]
fn extraction_rejects_invalid_tags_and_clears_stale_draws() {
    let (mut render, entity, source) = extracted_draw();
    let bindings = render.get::<BillboardBuffers>(entity).unwrap().clone();
    let count = bindings.points.point_count();

    // Each failure starts with a valid extraction and must release the previous range.
    for slot in [8, 65_536] {
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert(MeshTag::new(slot));
        check_extraction(&mut render, entity, false, false);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert(MeshTag::new(7));
        check_extraction(&mut render, entity, true, true);
    }
    render
        .resource_mut::<MainWorld>()
        .entity_mut(source)
        .remove::<BillboardBuffers>();
    check_extraction(&mut render, entity, false, false);
    render
        .resource_mut::<MainWorld>()
        .entity_mut(source)
        .insert(bindings);
    check_extraction(&mut render, entity, true, true);

    for (visibility, point_count) in [
        (ViewVisibility::HIDDEN, count),
        (ViewVisibility::VISIBLE, count + 1),
    ] {
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert((visibility, BillboardDraw { point_count }));
        let valid = visibility == ViewVisibility::HIDDEN;
        check_extraction(&mut render, entity, false, valid);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert((
                ViewVisibility::VISIBLE,
                BillboardDraw { point_count: count },
            ));
        check_extraction(&mut render, entity, true, true);
    }

    // Losing a pose page must also invalidate a previously extracted draw.
    let mut main = render.resource_mut::<MainWorld>();
    let page = main.get::<BillboardBuffers>(source).unwrap().poses.id();
    main.resource_mut::<Assets<ShaderBuffer>>().remove(page);
    check_extraction(&mut render, entity, false, false);
}
