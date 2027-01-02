use super::*;
use crate::point_pool::tests::{new_device, read_buffer};
use crate::render::uniform_tests::sample;
use bevy::render::render_resource::{BindingType, BufferBindingType, encase};

fn record(offset: u32) -> GpuCloudInstance {
    GpuCloudInstance {
        point_offset: offset,
        packed_pose_palette_bias: 0,
        ..sample()
    }
}

#[test]
fn planned_writes_cover_each_dirty_run_once() {
    use std::iter::once;

    fn check(len: usize, edits: &[usize], expected: impl IntoIterator<Item = Range<usize>>) {
        let mut dirty = vec![false; len];
        for &slot in edits {
            dirty[slot] = true;
        }
        assert!(
            planned_writes(&dirty).eq(expected),
            "edits {edits:?} in {len} rows"
        );
    }

    check(0, &[], []);
    check(8, &[], []);
    check(8, &[2], once(2..3));
    check(8, &[3, 1, 2], once(1..4));
    check(8, &[7, 3, 4, 3], [3..5, 7..8]);
    check(8, &[0, 2, 4, 6], [0..1, 2..3, 4..5, 6..7]);
    check(1, &[0], once(0..1));
    check(4, &[2, 1, 0, 3], once(0..4));
}

fn planned_cost(dirty: &[bool]) -> (usize, usize) {
    planned_writes(dirty).fold((0, 0), |(calls, bytes), range| {
        (
            calls + 1,
            bytes + range.len() * size_of::<GpuCloudInstance>(),
        )
    })
}

#[test]
fn planned_writes_trade_calls_for_bytes_on_the_full_grid() {
    let mut dirty = [false; 266];
    let full_bytes = dirty.len() * size_of::<GpuCloudInstance>();
    assert_eq!(full_bytes, 17_024);
    assert_eq!(planned_cost(&dirty), (0, 0));
    for slot in [7, 3, 4, 3] {
        dirty[slot] = true;
    }
    assert_eq!(planned_cost(&dirty), (2, 192));
    for (slot, flag) in dirty.iter_mut().enumerate() {
        *flag = slot % 2 == 0;
    }
    assert_eq!(planned_cost(&dirty), (133, full_bytes / 2));
    dirty.fill(true);
    assert_eq!(planned_cost(&dirty), (1, full_bytes));
}

#[test]
fn budgeted_writes_merge_short_gaps_then_keep_the_largest_in_slot_order() {
    use std::iter::once;

    assert!(budgeted_writes::<8>(&[], 1).next().is_none());
    assert!(budgeted_writes::<8>(&[false; 8], 1).next().is_none());
    assert!(budgeted_writes::<8>(&[false, true, false], 1).eq(once(1..2)));
    assert!(budgeted_writes::<8>(&[true; 8], 1).eq(once(0..8)));

    let alternating: [bool; 266] = std::array::from_fn(|slot| slot % 2 == 0);
    assert!(budgeted_writes::<8>(&alternating, 1).eq(once(0..265)));
    assert!(budgeted_writes::<1>(&alternating, 0).eq(once(0..265)));
    // Eight runs fit exactly. With a ninth, bridge the last of eight equal gaps.
    let first_eight = (0..8).map(|i| 2 * i..2 * i + 1);
    assert!(budgeted_writes::<8>(&alternating[..16], 0).eq(first_eight.clone()));
    assert!(
        budgeted_writes::<8>(&alternating[..18], 0).eq(first_eight.take(7).chain(once(14..17)))
    );

    // Gaps of 5, 6 and 15. A three-write budget costs five extra rows.
    let mut dirty = [false; 35];
    for slot in [1, 2, 8, 15, 31, 32] {
        dirty[slot] = true;
    }
    assert!(budgeted_writes::<3>(&dirty, 1).eq([1..9, 15..16, 31..33]));
    assert!(budgeted_writes::<3>(&dirty, 6).eq([1..16, 31..33]));
    assert!(budgeted_writes::<1>(&dirty, 1).eq(once(1..33)));
}

// Try every legal split between dirty slots, independently of the run planner.
fn minimum_rows(slots: &[usize], max_gap: usize, budget: usize) -> usize {
    let Some((&first, &last)) = slots.first().zip(slots.last()) else {
        return 0;
    };
    let mut best = last - first + 1;
    if budget > 1 {
        for i in 1..slots.len() {
            if slots[i] - slots[i - 1] - 1 > max_gap {
                let left = slots[i - 1] - first + 1;
                best = best.min(left + minimum_rows(&slots[i..], max_gap, budget - 1));
            }
        }
    }
    best
}

#[test]
fn budgeted_writes_minimise_rows_across_all_small_partitions() {
    fn check<const B: usize>(dirty: &[bool], slots: &[usize], max_gap: usize) {
        let writes: Vec<_> = budgeted_writes::<B>(dirty, max_gap).collect();
        assert!(writes.len() <= B);
        assert!(
            writes
                .iter()
                .all(|r| !r.is_empty() && dirty[r.start] && dirty[r.end - 1])
        );
        assert!(writes.windows(2).all(|w| w[0].end + max_gap < w[1].start));
        assert!(
            slots
                .iter()
                .all(|slot| writes.iter().any(|r| r.contains(slot)))
        );
        assert_eq!(
            writes.iter().map(ExactSizeIterator::len).sum::<usize>(),
            minimum_rows(slots, max_gap, B),
            "slots {slots:?}, gap {max_gap}, budget {B}, writes {writes:?}"
        );
    }

    for mask in 0..(1 << 10) {
        let dirty: [bool; 10] = std::array::from_fn(|slot| mask & (1 << slot) != 0);
        let slots: Vec<_> = (0..dirty.len()).filter(|&i| dirty[i]).collect();
        for gap in [0, 8, 4, 2, 6, 1, 3, 5, 7] {
            check::<1>(&dirty, &slots, gap);
            check::<2>(&dirty, &slots, gap);
            check::<3>(&dirty, &slots, gap);
            check::<4>(&dirty, &slots, gap);
            check::<8>(&dirty, &slots, gap);
        }
    }
}

#[test]
fn shared_clouds_preserve_instance_uploads_across_pause_and_motion() {
    use crate::{
        point_pool::{PointPool, tests::point},
        render::input::{CloudDeformation, CloudInput, RetainedCloud},
    };
    use bevy::render::storage::ShaderBuffer;

    let mut pages = Assets::default();
    let points = PointPool::default()
        .allocate(&[point(0), point(1)], &mut pages)
        .unwrap();
    let page = pages.add(ShaderBuffer::from(vec![
        [Mat4::IDENTITY;
            bevy_rwr_assets::MAX_BONES];
        2
    ]));
    let mut world = World::new();
    let actors = [world.spawn_empty().id(), world.spawn_empty().id()];
    let appearance = crate::SkinnedUniforms::default();
    let mut table = CloudInstanceTable::default();
    let mut frame = |positions: [Vec3; 2]| {
        for ((actor, slot), position) in actors.into_iter().zip(0_u16..).zip(positions) {
            let transform = GlobalTransform::from_translation(position);
            let input = CloudInput {
                context: bevy_animated_pointclouds::draw::DrawContext::new(actor, None, None, None),
                points: &points,
                deformation: CloudDeformation::Matrix17 { page: &page, slot },
                world_from_local: &transform,
                appearance: &appearance,
            };
            let RetainedCloud::Matrix17(draw) = input.retain() else {
                panic!("expected animated draw");
            };
            assert_eq!(draw.points, points);
            assert_eq!(draw.poses, page);
            let row = input.gpu_row(&pages).unwrap();
            // The original RWR extraction packed the tag and offset directly.
            let direct = GpuCloudInstance::new(
                &transform,
                u32::from(slot),
                points.point_offset(),
                &appearance,
            )
            .unwrap();
            assert_eq!(bytemuck::bytes_of(&row), bytemuck::bytes_of(&direct));
            table.request(actor, row);
        }
        table.sync(2);
        let cost = budgeted_writes::<WRITE_BUDGET>(&table.dirty, MAX_GAP_ROWS).fold(
            (0, 0),
            |(calls, bytes), range| {
                (
                    calls + 1,
                    bytes + range.len() * size_of::<GpuCloudInstance>(),
                )
            },
        );
        table.dirty.fill(false);
        cost
    };
    assert_eq!(frame([Vec3::ZERO, Vec3::X]), (1, 128));
    assert_eq!(frame([Vec3::ZERO, Vec3::X]), (0, 0));
    assert_eq!(frame([Vec3::ZERO, Vec3::Y]), (1, 64));
    assert_eq!(frame([Vec3::X, Vec3::Z]), (1, 128));
}

#[test]
fn dirty_rows_follow_the_packed_instance_bytes() {
    use crate::SkinnedUniforms;

    let mut table = CloudInstanceTable::default();
    let entity = World::new().spawn_empty().id();
    let pack =
        |appearance| GpuCloudInstance::new(&GlobalTransform::IDENTITY, 0, 0, &appearance).unwrap();
    let base = pack(SkinnedUniforms::default());
    let mut changed = |record| {
        table.request(entity, record);
        table.sync(1);
        // Simulate consumption between independent edits.
        std::mem::take(&mut table.dirty[0])
    };
    assert!(changed(base));
    assert!(!changed(base));

    // Exercise every word in the 64-byte record independently.
    for word in 0..16 {
        let mut edited = base;
        bytemuck::bytes_of_mut(&mut edited)[word * 4] ^= 1;
        assert!(changed(edited), "word {word}");
        assert!(changed(base));
    }
    for appearance in [
        SkinnedUniforms {
            outline_color: Vec4::new(0.001, 0., 0., 1.),
            ..default()
        },
        SkinnedUniforms {
            point_size: 1.500_01,
            ..default()
        },
    ] {
        assert!(!changed(pack(appearance)));
    }
    for edited in [
        GpuCloudInstance::new(&GlobalTransform::IDENTITY, 1, 0, &default()).unwrap(),
        GpuCloudInstance::new(&GlobalTransform::IDENTITY, 0, 1, &default()).unwrap(),
        pack(SkinnedUniforms {
            bone_color_mode: 1,
            ..default()
        }),
        pack(SkinnedUniforms {
            outline_depth_offset: 3.,
            ..default()
        }),
        pack(SkinnedUniforms {
            outline_offset: 0.4,
            ..default()
        }),
    ] {
        assert!(changed(edited));
        assert!(changed(base));
    }
}

#[test]
fn instance_slots_follow_render_entities_across_views_and_captures() {
    let mut world = World::new();
    let live = world.spawn_empty().id();
    let photo = world.spawn_empty().id();
    let other_photo = world.spawn_empty().id();
    let mut table = CloudInstanceTable::default();
    table.request(live, record(1));
    table.request(live, record(1));
    table.sync(3);
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.dirty, [true]);
    table.dirty.fill(false);
    for (entity, offset) in [(live, 1), (photo, 2), (other_photo, 3)] {
        table.request(entity, record(offset));
    }
    table.sync(3);
    assert_eq!(table.slots[&live], 0);
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.dirty, [false, true, true]);
    // Retire the interior row while the other photograph remains live.
    let (retired, kept) = if table.slots[&photo] == 1 {
        (photo, other_photo)
    } else {
        (other_photo, photo)
    };
    world.despawn(retired);
    table.request(kept, record(4));
    table.request(live, record(1));
    table.sync(3);
    assert_eq!(table.slots[&kept], 2);
    assert_eq!(table.rows.values()[1].point_offset, 0);
    assert_eq!(table.dirty, [false, false, true]);
    table.dirty.fill(false);
    // Simulate immediate reuse without depending on Bevy's allocation order.
    let next =
        Entity::from_index_and_generation(retired.index(), retired.generation().after_versions(1));
    for (entity, offset) in [(next, 5), (kept, 4), (live, 1)] {
        table.request(entity, record(offset));
    }
    table.sync(3);
    assert!(!table.slots.contains_key(&retired));
    assert_eq!(table.slots[&next], 1);
    assert_eq!(table.rows.values()[1].point_offset, 5);
    assert_eq!(table.dirty, [false, true, false]);
    table.dirty.fill(false);
    // The new owner needs an initial write even with identical packed bytes.
    let replacement =
        Entity::from_index_and_generation(next.index(), next.generation().after_versions(1));
    table.request(live, record(1));
    table.request(replacement, record(5));
    table.sync(3);
    assert!(!table.slots.contains_key(&next));
    assert_eq!(table.slots[&replacement], 1);
    assert_eq!(table.rows.values()[1].point_offset, 5);
    assert_eq!(table.dirty, [false, true]);
    table.request(live, record(1));
    table.sync(3);
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.dirty, [false]);
    table.sync(3);
    assert_eq!(table.dirty, Vec::<bool>::new());
    assert!(table.slots.is_empty() && table.rows.is_empty() && table.free.is_empty());
}

#[test]
fn visibility_and_draw_metadata_do_not_dirty_the_instance() {
    use crate::{
        BillboardBuffers, BillboardDraw, VoxelBindGroups,
        point_pool::{PointPool, tests::point},
        render::extract::extract_billboards,
    };
    use bevy::{
        ecs::system::RunSystemOnce,
        mesh::MeshTag,
        render::{MainWorld, storage::ShaderBuffer, sync_world::RenderEntity},
    };

    let mut render = World::new();
    render.init_resource::<CloudInstanceTable>();
    render.init_resource::<VoxelBindGroups>();
    render.init_resource::<crate::VoxelOutlineSettings>();
    let entity = render.spawn_empty().id();
    let mut main = MainWorld::default();
    let source = main
        .spawn((
            RenderEntity::from(entity),
            MeshTag::new(0),
            crate::SkinnedUniforms::default(),
            GlobalTransform::IDENTITY,
        ))
        .id();

    // Force separate pages at offset zero, including a different point count.
    let mut pool = PointPool::default();
    pool.configure_renderer(16, 16);
    let mut buffers = Assets::default();
    let one = pool.allocate(&[point(0)], &mut buffers).unwrap();
    let two = pool.allocate(&[point(1); 2], &mut buffers).unwrap();
    let other = pool.allocate(&[point(2); 2], &mut buffers).unwrap();
    assert_ne!(two.id(), other.id());
    let mut poses = |matrix| {
        buffers.add(ShaderBuffer::from(vec![
            [matrix; bevy_rwr_assets::MAX_BONES],
        ]))
    };
    let live = poses(Mat4::IDENTITY);
    let frozen = poses(Mat4::from_translation(Vec3::X));
    main.insert_resource(buffers);
    render.insert_resource(main);

    let mut extract = |points: &crate::PointAllocation,
                       poses: &Handle<ShaderBuffer>,
                       visibility: ViewVisibility| {
        assert_eq!(points.point_offset(), 0);
        let draw = BillboardBuffers {
            points: points.clone(),
            poses: poses.clone(),
        };
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert((
                BillboardDraw {
                    point_count: points.point_count(),
                },
                draw.clone(),
                visibility,
            ));
        render.run_system_once(extract_billboards).unwrap();
        assert_eq!(
            render.get::<BillboardBuffers>(entity),
            visibility.get().then_some(&draw)
        );
        let mut table = render.resource_mut::<CloudInstanceTable>();
        table.sync(1);
        assert_eq!(table.row(entity).unwrap().0, 0);
        std::mem::take(&mut table.dirty[0])
    };
    assert!(extract(&one, &live, ViewVisibility::VISIBLE));
    assert!(!extract(&one, &live, ViewVisibility::HIDDEN));
    assert!(!extract(&one, &live, ViewVisibility::VISIBLE));
    assert!(!extract(&two, &live, ViewVisibility::VISIBLE));
    assert!(!extract(&other, &live, ViewVisibility::VISIBLE));
    assert!(!extract(&other, &frozen, ViewVisibility::VISIBLE));
}

#[test]
fn instance_ranges_and_storage_limits_are_checked() {
    assert_eq!(draw_instances(3), Some(6..8));
    let last = u32::MAX / 2 - 1;
    assert_eq!(draw_instances(last), Some(u32::MAX - 3..u32::MAX - 1));
    assert!(draw_instances(last + 1).is_none());
    assert!(draw_instances(u32::MAX).is_none());
    assert_eq!(row_limit(128, 512, 2), 0);
    assert_eq!(row_limit(128, 512, 3), 2);
    assert_eq!(row_limit(512, 191, 4), 2);
    assert_eq!(row_limit(63, 512, 8), 0);
    let mut world = World::new();
    let old = world.spawn_empty().id();
    let new = world.spawn_empty().id();
    let mut table = CloudInstanceTable::default();
    table.request(old, record(1));
    table.sync(1);
    table.request(old, record(2));
    table.request(new, record(3));
    table.sync(1);
    assert!(!table.slots.contains_key(&new));
    assert_eq!(table.rows.values()[0].point_offset, 2);
    table.request(new, record(3));
    table.sync(1);
    assert_eq!(table.slots[&new], 0);
    assert_eq!(table.rows.values()[0].point_offset, 3);
}

#[test]
fn storage_layout_matches_both_instance_records() {
    let records = [sample(), record(27)];
    let mut encoded = encase::StorageBuffer::new(Vec::<u8>::new());
    encoded.write(&records).unwrap();
    assert_eq!(size_of::<GpuCloudInstance>(), 64);
    assert_eq!(
        encoded.into_inner(),
        bytemuck::cast_slice::<_, u8>(&records)
    );
    let shader = include_str!("../../../../bevy_animated_pointclouds/src/skinned_billboard.wesl");
    let fields = shader
        .split_once("struct GpuCloudInstance {")
        .unwrap()
        .1
        .split_once('}')
        .unwrap()
        .0;
    assert_eq!(
        fields.split_whitespace().collect::<String>(),
        "world_from_local:mat3x4<f32>,packed_outline_color:u32,packed_pose_palette_bias:u32,point_offset:u32,packed_widths:u32,"
    );
    let layout = layout();
    let entry = &layout.entries[0];
    assert_eq!(entry.binding, 0);
    assert_eq!(entry.visibility, ShaderStages::VERTEX);
    assert!(matches!(entry.ty, BindingType::Buffer {
        ty: BufferBindingType::Storage {read_only:true},has_dynamic_offset:false,
        min_binding_size:Some(size)
    } if size.get()==64));
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_instance_table_draws_use_current_slots_in_any_order() {
    let gpu = new_device();
    let layout = gpu
        .0
        .create_bind_group_layout("test cloud instances", &layout().entries);
    let mut world = World::new();
    let mut table = CloudInstanceTable::default();
    for _ in 0..4 {
        table.request(world.spawn_empty().id(), record(0));
    }
    table.sync(4);
    let owner = |index| {
        *table
            .slots
            .iter()
            .find(|(_, slot)| **slot == index)
            .unwrap()
            .0
    };
    let first = owner(1);
    let last = owner(3);
    let retired = owner(2);
    table.upload(&gpu.0, &gpu.1, &layout, 4);
    assert!(table.draw(retired).is_some());

    // Leave holes in rows 0 and 2. The retained binding must not expose last frame's rows.
    table.request(first, record(5));
    table.request(last, sample());
    assert!(table.draw(first).is_none());
    table.sync(4);
    assert!(table.draw(last).is_none());
    table.upload(&gpu.0, &gpu.1, &layout, 4);
    assert!(table.draw(retired).is_none());
    let group = table.binding.as_ref().unwrap().1.id();
    for (entity, range, pose) in [
        (last, 6..8, 7),
        (first, 2..4, 0),
        (first, 2..4, 0),
        (last, 6..8, 7),
    ] {
        let draw = table.draw(entity).unwrap();
        assert_eq!(draw.group.id(), group);
        assert_eq!(draw.instances, range);
        assert_eq!(draw.pose_slot, pose);
    }

    let replacement =
        Entity::from_index_and_generation(last.index(), last.generation().after_versions(1));
    table.request(replacement, record(0));
    table.sync(4);
    assert!(table.draw(replacement).is_none());
    table.upload(&gpu.0, &gpu.1, &layout, 4);
    assert!(table.draw(last).is_none());
    assert_eq!(table.draw(replacement).unwrap().instances, 0..2);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_instance_table_merges_across_live_and_retired_rows_before_reuse() {
    let gpu = new_device();
    let layout = gpu
        .0
        .create_bind_group_layout("test cloud instances", &layout().entries);
    let mut world = World::new();
    let mut table = CloudInstanceTable::default();
    let mut owners: [_; 6] = std::array::from_fn(|_| world.spawn_empty().id());
    for owner in owners {
        table.request(owner, record(1));
    }
    table.sync(6);
    table.upload(&gpu.0, &gpu.1, &layout, 6);
    owners.sort_unstable_by_key(|owner| table.slots[owner]);
    let group = table.draw(owners[0]).unwrap().group.id();
    let check = |table: &CloudInstanceTable, expected: &[GpuCloudInstance; 6]| {
        assert_eq!(table.binding.as_ref().unwrap().1.id(), group);
        assert_eq!(
            read_buffer(&gpu, table.rows.buffer().unwrap()),
            bytemuck::cast_slice::<_, u8>(expected)
        );
    };

    // Write 0..2 and 4..5. Row 2 is retired, so its old GPU bytes distinguish
    // sparse writes from an accidental full write of the cleared CPU row.
    let mut expected = [record(1); 6];
    expected[0] = record(2);
    expected[1] = record(3);
    expected[4] = record(4);
    let retired = owners[2];
    for &slot in &[5, 4, 3, 1, 0] {
        table.request(owners[slot], expected[slot]);
    }
    table.sync(6);
    assert_eq!(planned_cost(&table.dirty), (2, 192));
    table.upload(&gpu.0, &gpu.1, &layout, 6);
    check(&table, &expected);
    assert!(table.draw(retired).is_none());

    // A clean frame restores readiness without rewriting the hole.
    for &slot in &[0, 1, 3, 4, 5] {
        table.request(owners[slot], expected[slot]);
    }
    table.sync(6);
    assert_eq!(planned_cost(&table.dirty), (0, 0));
    assert!(table.draw(owners[1]).is_none());
    table.upload(&gpu.0, &gpu.1, &layout, 6);
    assert!(table.draw(owners[1]).is_some());
    check(&table, &expected);

    // Now merge 1..6 across both the retired slot and an unchanged live row.
    // The cleared hole must reach the GPU without making its old owner drawable.
    expected[1] = record(6);
    expected[2] = GpuCloudInstance::default();
    expected[3] = record(7);
    expected[5] = record(8);
    for &slot in &[0, 1, 3, 4, 5] {
        table.request(owners[slot], expected[slot]);
    }
    table.sync(6);
    assert_eq!(planned_cost(&table.dirty), (3, 192));
    assert!(budgeted_writes::<WRITE_BUDGET>(&table.dirty, MAX_GAP_ROWS).eq(std::iter::once(1..6)));
    table.upload(&gpu.0, &gpu.1, &layout, 6);
    check(&table, &expected);
    assert!(table.draw(retired).is_none());
    assert_eq!(table.draw(owners[4]).unwrap().instances, 8..10);

    owners[2] = world.spawn_empty().id();
    expected[2] = record(5);
    for (owner, row) in owners.into_iter().zip(expected) {
        table.request(owner, row);
    }
    table.sync(6);
    assert!(table.draw(owners[2]).is_none());
    table.upload(&gpu.0, &gpu.1, &layout, 6);
    assert_eq!(table.draw(owners[2]).unwrap().instances, 4..6);
    assert!(table.draw(retired).is_none());
    check(&table, &expected);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_instance_table_budget_bridges_only_the_last_equal_gap() {
    // One more run than the budget, with gaps too wide for automatic merging.
    const STRIDE: usize = MAX_GAP_ROWS + 2;
    const LEN: usize = WRITE_BUDGET * STRIDE + 1;
    let gpu = new_device();
    let layout = gpu
        .0
        .create_bind_group_layout("test cloud instances", &layout().entries);
    let mut world = World::new();
    let mut table = CloudInstanceTable::default();
    let mut owners: [_; LEN] = std::array::from_fn(|_| world.spawn_empty().id());
    for owner in owners {
        table.request(owner, record(1));
    }
    table.sync(LEN);
    table.upload(&gpu.0, &gpu.1, &layout, LEN);
    let group = table.binding.as_ref().unwrap().1.id();
    owners.sort_unstable_by_key(|owner| table.slots[owner]);

    // Retire a slot in each gap. Only the last hole should be overwritten.
    let mut expected = [record(1); LEN];
    for (slot, owner) in owners.into_iter().enumerate() {
        match slot % STRIDE {
            0 => expected[slot] = record(2),
            1 => continue,
            _ => {}
        }
        table.request(owner, expected[slot]);
    }
    table.sync(LEN);
    assert_eq!(planned_writes(&table.dirty).count(), WRITE_BUDGET + 1);
    table.upload(&gpu.0, &gpu.1, &layout, LEN);
    expected[LEN - STRIDE] = GpuCloudInstance::default();
    assert_eq!(
        read_buffer(&gpu, table.rows.buffer().unwrap()),
        bytemuck::cast_slice::<_, u8>(&expected)
    );
    assert_eq!(table.binding.as_ref().unwrap().1.id(), group);
    for (slot, owner) in owners.into_iter().enumerate() {
        assert_eq!(table.draw(owner).is_some(), slot % STRIDE != 1);
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_instance_table_invalid_range_restores_the_populated_span() {
    let gpu = new_device();
    let layout = gpu
        .0
        .create_bind_group_layout("test cloud instances", &layout().entries);
    let mut world = World::new();
    let mut table = CloudInstanceTable::default();
    for _ in 0..5 {
        table.request(world.spawn_empty().id(), record(1));
    }
    table.sync(8);
    table.upload(&gpu.0, &gpu.1, &layout, 8);
    let owners: Vec<_> = table.slots.keys().copied().collect();
    for owner in owners {
        match table.slots[&owner] {
            0 | 2 => table.request(owner, record(2)),
            4 => table.request(owner, record(1)),
            _ => {}
        }
    }
    table.sync(8);
    // After the merged 0..3 write, force an invalid range inside GPU capacity.
    // Only full recovery can clear the retired row at slot 3.
    table.dirty.push(true);
    assert!(budgeted_writes::<WRITE_BUDGET>(&table.dirty, MAX_GAP_ROWS).eq([0..3, 5..6]));
    table.upload(&gpu.0, &gpu.1, &layout, 8);
    let bytes = read_buffer(&gpu, table.rows.buffer().unwrap());
    let hole = GpuCloudInstance::default();
    assert_eq!(
        &bytes[..5 * size_of::<GpuCloudInstance>()],
        bytemuck::cast_slice::<_, u8>(&[record(2), hole, record(2), hole, record(1)])
    );
    assert!(table.ready);
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_instance_table_upload_growth_and_recovery() {
    let mut world = World::new();
    let live = world.spawn_empty().id();
    let frozen = world.spawn_empty().id();
    // Reinitialise the GPU resource and re-extract the same entities on each device.
    for _ in 0..2 {
        let gpu = new_device();
        let mut table = CloudInstanceTable::default();
        let layout = gpu
            .0
            .create_bind_group_layout("test cloud instances", &layout().entries);
        let upload = |table: &mut CloudInstanceTable, expected: &[bool]| {
            table.sync(3);
            assert_eq!(table.dirty, expected);
            table.upload(&gpu.0, &gpu.1, &layout, 3);
            assert!(table.dirty.iter().all(|dirty| !dirty));
        };
        table.request(live, sample());
        upload(&mut table, &[true]);
        let (old_buffer, old_group) = table.binding.clone().unwrap();
        table.request(live, sample());
        upload(&mut table, &[false]);
        assert_eq!(table.draw(live).unwrap().group.id(), old_group.id());
        table.request(live, record(7));
        upload(&mut table, &[true]);
        assert_eq!(old_group.id(), table.binding.as_ref().unwrap().1.id());
        let first = table.rows.buffer().unwrap().clone();
        // Growth must copy the unchanged live row to the new buffer too.
        table.request(live, record(7));
        table.request(frozen, record(9));
        upload(&mut table, &[false, true]);
        let (id, group) = table.binding.as_ref().unwrap();
        assert_ne!(*id, old_buffer);
        assert_ne!(group.id(), old_group.id());
        assert_eq!(read_buffer(&gpu, &first), bytemuck::bytes_of(&record(7)));
        let buffer = table.rows.buffer().unwrap();
        assert_eq!(*id, buffer.id());
        assert_eq!(
            read_buffer(&gpu, buffer),
            bytemuck::cast_slice::<_, u8>(&[record(7), record(9)])
        );
        table.request(live, record(7));
        table.request(frozen, record(10));
        upload(&mut table, &[false, true]);
        assert_eq!(
            read_buffer(&gpu, table.rows.buffer().unwrap()),
            bytemuck::cast_slice::<_, u8>(&[record(7), record(10)])
        );
        // Shrink the populated span without shrinking the retained GPU buffer.
        table.request(live, record(11));
        table.sync(3);
        assert!(table.rows.capacity() > table.rows.len());
        let full_bytes = table.rows.len() * size_of::<GpuCloudInstance>();
        assert_eq!(planned_cost(&table.dirty), (1, full_bytes));
        table.upload(&gpu.0, &gpu.1, &layout, 3);
        upload(&mut table, &[]);
        assert!(table.binding.is_none());
        assert!(table.draw(live).is_none());
        assert!(table.draw(frozen).is_none());
    }
}
