use super::*;
use crate::point_pool::{
    PointPool,
    tests::{new_device, point},
};
use bevy::{
    ecs::system::RunSystemOnce,
    render::{init_gpu_resource, storage::ShaderBuffer},
};

#[test]
fn limits_require_compute_storage_and_a_complete_centre() {
    let mut limits = WgpuLimits {
        max_storage_buffer_binding_size: 47,
        max_buffer_size: 80,
        ..default()
    };
    assert_eq!(CENTRE_BYTES, 16);
    assert_eq!(centre_limit(&limits, true), 2);
    assert_eq!(centre_limit(&limits, false), 0);
    limits.max_buffer_size = 15;
    assert_eq!(centre_limit(&limits, true), 0);
    limits.max_buffer_size = 31;
    assert_eq!(centre_limit(&limits, true), 1);
    limits.max_storage_buffers_per_shader_stage = 4;
    assert_eq!(centre_limit(&limits, true), 0);
    limits.max_storage_buffers_per_shader_stage = 5;
    limits.max_compute_invocations_per_workgroup = 0;
    assert_eq!(centre_limit(&limits, true), 0);
}

#[test]
fn ranges_follow_visible_slots_across_views_holes_and_reuse() {
    let mut ranges = vec![];
    let views = [(3, 2), (1, 5), (0, 0), (1, 5), (4, 3)];
    assert_eq!(map_ranges(&mut ranges, views.into_iter(), 10), Some(10));
    assert_eq!(ranges, [0..0, 0..5, 0..0, 5..7, 7..10]);
    assert_eq!(
        map_ranges(&mut ranges, views.into_iter().rev(), 10),
        Some(10)
    );
    assert_eq!(ranges, [0..0, 0..5, 0..0, 5..7, 7..10]);
    assert_eq!(map_ranges(&mut ranges, [(1, 2)].into_iter(), 10), Some(2));
    assert_eq!(ranges, [0..0, 0..2]);
    assert_eq!(map_ranges(&mut ranges, [(4, 0)].into_iter(), 10), Some(0));
    assert!(ranges.is_empty());
    assert_eq!(map_ranges(&mut ranges, views.into_iter(), 9), None);
    let overflow = [(0, u32::MAX as usize), (1, 1)];
    assert_eq!(
        map_ranges(&mut ranges, overflow.into_iter(), u32::MAX),
        None
    );
}

#[test]
#[ignore = "requires compute and a storage binding large enough for 562,443 centres"]
fn gpu_scratch_separates_shared_models_and_replaces_buffers() {
    let gpu = new_device();
    let device = &gpu.0;
    let mut world = World::new();
    world.insert_resource(device.clone());
    world.insert_resource(gpu.3.clone());
    init_gpu_resource::<SkinningScratch>(&mut world);
    let mut scratch = world.resource_mut::<SkinningScratch>();
    let limits = device.limits();
    eprintln!(
        "{:?} {:?} max_centres={} {limits:?}",
        gpu.2.name, gpu.2.backend, scratch.limit
    );
    assert!(scratch.limit >= 562_443);
    scratch.update(device, std::iter::empty());
    assert!(scratch.buffer.is_none());
    scratch.update(device, [(0, 562_442)].into_iter());
    let first = scratch.buffer.clone().unwrap();
    assert_eq!(first.size(), 562_442 * CENTRE_BYTES);
    assert!(first.usage().contains(BufferUsages::STORAGE));
    scratch.update(device, [(0, 42)].into_iter());
    assert_eq!(scratch.buffer.as_ref().unwrap().id(), first.id());

    // Force growth right up to a non-power-of-two device limit.
    scratch.limit = 562_443;
    scratch.update(device, [(0, 562_442), (1, 1)].into_iter());
    let grown = scratch.buffer.clone().unwrap();
    assert_ne!(grown.id(), first.id());
    assert_eq!(grown.size(), 562_443 * CENTRE_BYTES);
    scratch.update(device, [(0, 562_442), (1, 2)].into_iter());
    assert!(scratch.ranges.is_empty());
    assert_eq!(scratch.buffer.as_ref().unwrap().id(), grown.id());

    // Simulate render startup after device loss, then prepare the same
    // immutable allocation in two visible characters and one hidden row.
    init_gpu_resource::<SkinningScratch>(&mut world);
    assert!(world.resource::<SkinningScratch>().buffer.is_none());
    let mut assets = Assets::default();
    let points = PointPool::default()
        .allocate(&[point(0); 3], &mut assets)
        .unwrap();
    let mut table = characters::CharacterTable::default();
    for _ in 0..2 {
        let entity = world
            .spawn(BillboardBuffers {
                points: points.clone(),
                poses: assets.add(ShaderBuffer::from(vec![
                    [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
                ])),
            })
            .id();
        table.request(entity, default());
    }
    table.request(world.spawn_empty().id(), default());
    table.sync(3);
    world.insert_resource(table);
    world.run_system_once(prepare).unwrap();
    let scratch = world.resource::<SkinningScratch>();
    assert_eq!(scratch.buffer.as_ref().unwrap().size(), 6 * CENTRE_BYTES);
    let used: Vec<_> = scratch
        .ranges
        .iter()
        .filter(|r| r.start != r.end)
        .cloned()
        .collect();
    assert_eq!(used, [0..3, 3..6]);
}
