use super::*;

#[test]
fn multi_draw_requires_execution_and_enabled_first_instance_but_not_gpu_counts() {
    use MultiDrawSupport::{DirectOnly, MayEmulate, Native};

    let execution = DownlevelFlags::INDIRECT_EXECUTION;
    let first = WgpuFeatures::INDIRECT_FIRST_INSTANCE;
    let count = WgpuFeatures::MULTI_DRAW_INDIRECT_COUNT;
    let detect = MultiDrawSupport::detect;
    assert_eq!(detect(DownlevelFlags::empty(), first | count), DirectOnly);
    assert_eq!(detect(execution, count), DirectOnly);
    assert_eq!(detect(execution, first), MayEmulate);
    assert_eq!(detect(execution, first | count), Native);
    for support in [DirectOnly, MayEmulate, Native] {
        assert_eq!(support.for_view(false), support);
        assert_eq!(support.for_view(true), DirectOnly);
    }
}

fn ranges(groups: &DrawGroups) -> Vec<(DrawKey, Range<usize>)> {
    groups
        .runs
        .iter()
        .map(|run| (run.key, run.range.clone()))
        .collect()
}

fn key() -> DrawKey {
    DrawKey {
        view: Entity::from_bits(1),
        pipeline: RenderPipelineId::new(),
        indices: BufferId::new(),
        format: IndexFormat::Uint16,
        instance_group: BindGroupId::new(),
        posed: BindGroupId::new(),
    }
}

fn member(slot: u32) -> Member {
    Member {
        main: Entity::from_bits(100 + u64::from(slot)).into(),
        slot,
        index_count: 6 * (slot + 1),
    }
}

#[test]
fn sparse_slots_and_repeated_views_address_the_same_character_rows() {
    let mut groups = DrawGroups::new(MultiDrawSupport::Native);
    let a = key();
    let b = DrawKey {
        view: Entity::from_bits(2),
        ..a
    };
    groups.append_bin([Some((a, member(9))), Some((a, member(2)))].into_iter());
    groups.append_bin(std::iter::once(Some((b, member(9)))));
    assert_eq!(groups.encode(60), Some(60));
    // Read the five words as the backend sees them, including the second
    // camera's first command at byte 40. Slot 9 must select instances 18,19.
    let words: &[u32] = bytemuck::cast_slice(groups.arguments.values());
    assert_eq!(words, &[60, 2, 0, 0, 18, 18, 2, 0, 0, 4, 60, 2, 0, 0, 18]);
}

#[test]
fn duplicate_draw_in_one_view_cannot_suppress_a_direct_draw() {
    let mut groups = DrawGroups::new(MultiDrawSupport::Native);
    let a = key();
    groups.append_bin([Some((a, member(9))), None, Some((a, member(9)))].into_iter());
    assert_eq!(groups.encode(40), None);
}

#[test]
#[ignore = "requires an indirect-capable graphics adapter"]
fn submission_covers_followers_and_the_requested_capture_only_in_its_view_and_frame() {
    let gpu = crate::point_pool::tests::new_device();
    let mut groups = DrawGroups::new(MultiDrawSupport::Native);
    let a = key();
    let b = DrawKey {
        view: Entity::from_bits(2),
        ..a
    };
    let leader = member(9).main;
    let follower = member(2).main;
    let capture = BillboardCapture::new(follower.id());
    groups.append_bin([Some((a, member(9))), Some((a, member(2)))].into_iter());
    groups.append_bin(std::iter::once(Some((b, member(9)))));
    groups.upload(&gpu.0, &gpu.1);

    groups
        .lookup(b.view, leader)
        .unwrap()
        .record_submission(Some(&capture));
    assert!(!capture.submitted(follower.id()));
    assert!(!groups.lookup(a.view, follower).unwrap().covered());
    groups
        .lookup(a.view, leader)
        .unwrap()
        .record_submission(Some(&capture));
    assert!(capture.submitted(follower.id()));
    assert!(groups.lookup(a.view, follower).unwrap().covered());

    groups.upload(&gpu.0, &gpu.1);
    assert!(!groups.lookup(a.view, follower).unwrap().covered());
}

#[test]
fn argument_limits_reject_oversize_frames_bad_runs_and_slot_overflow() {
    let mut groups = DrawGroups::new(MultiDrawSupport::Native);
    let a = key();
    groups.append_bin((0..266).map(|slot| Some((a, member(slot)))));
    assert_eq!(groups.encode(5_320), Some(5_320));
    assert_eq!(groups.encode(5_319), None);
    for invalid in [0..0, 1..266, 0..265, 0..267] {
        groups.runs[0].range = invalid;
        assert_eq!(groups.encode(5_320), None);
    }
    let mut last = member(0);
    last.slot = u32::MAX / 2 - 1;
    assert_eq!(last.argument().unwrap().first_instance, u32::MAX - 3);
    last.slot += 1;
    assert!(last.argument().is_none());
    last.slot = u32::MAX;
    assert!(last.argument().is_none());
}

#[test]
#[ignore = "requires an indirect-capable graphics adapter"]
fn gpu_arguments_preserve_order_across_growth_and_clear_invalid_frames() {
    use crate::point_pool::tests::{new_device, read_buffer};

    let gpu = new_device();
    let mut groups = DrawGroups::new(MultiDrawSupport::Native);
    let a = key();
    groups.upload(&gpu.0, &gpu.1);
    assert!(groups.arguments.buffer().is_none());
    groups.append_bin(std::iter::once(Some((a, member(3)))));
    groups.upload(&gpu.0, &gpu.1);
    let first = groups.arguments.buffer().unwrap().id();
    groups.append_bin([Some((a, member(7))), Some((a, member(1)))].into_iter());
    groups.upload(&gpu.0, &gpu.1);
    let buffer = groups.arguments.buffer().unwrap();
    assert_ne!(first, buffer.id());
    assert!(buffer.usage().contains(BufferUsages::INDIRECT));
    let expected: [u32; 15] = [24, 2, 0, 0, 6, 48, 2, 0, 0, 14, 12, 2, 0, 0, 2];
    assert_eq!(read_buffer(&gpu, buffer), bytemuck::bytes_of(&expected));

    // Only the live prefix can be submitted after shrinking.
    let allocation = buffer.id();
    groups.members.truncate(1);
    groups.runs.truncate(1);
    groups.members[0] = member(2);
    groups.upload(&gpu.0, &gpu.1);
    let buffer = groups.arguments.buffer().unwrap();
    assert_eq!(allocation, buffer.id());
    assert_eq!(groups.arguments.len(), 1);
    assert_eq!(
        &read_buffer(&gpu, buffer)[..20],
        bytemuck::bytes_of(&[18u32, 2, 0, 0, 4])
    );

    groups.append_bin(std::iter::once(Some((a, member(1)))));
    groups.members[1].slot = u32::MAX;
    groups.upload(&gpu.0, &gpu.1);
    assert!(groups.arguments.is_empty());
    assert!(groups.runs.is_empty());
    assert_eq!(groups.members, []);
}

#[test]
fn groups_preserve_phase_order_holes_and_direct_draw_boundaries() {
    let mut groups = DrawGroups::new(MultiDrawSupport::Native);
    let a = key();
    let b = DrawKey {
        posed: BindGroupId::new(),
        ..a
    };
    groups.append_bin(
        [
            Some((a, member(9))),
            Some((a, member(2))),
            Some((b, member(5))),
            Some((a, member(3))),
            None,
            Some((a, member(8))),
        ]
        .into_iter(),
    );
    // An intervening non-voxel bin cannot be folded into either run.
    groups.append_bin(std::iter::once(Some((a, member(6)))));
    assert_eq!(
        ranges(&groups),
        [(a, 0..2), (b, 2..3), (a, 3..4), (a, 4..5), (a, 5..6)]
    );
    assert_eq!(groups.members, [9, 2, 5, 3, 8, 6].map(member));
}

#[test]
fn changing_any_draw_binding_or_view_starts_a_new_run() {
    let a = key();
    for b in [
        DrawKey {
            view: Entity::from_bits(2),
            ..a
        },
        DrawKey {
            pipeline: RenderPipelineId::new(),
            ..a
        },
        DrawKey {
            indices: BufferId::new(),
            ..a
        },
        DrawKey {
            format: IndexFormat::Uint32,
            ..a
        },
        DrawKey {
            instance_group: BindGroupId::new(),
            ..a
        },
        DrawKey {
            posed: BindGroupId::new(),
            ..a
        },
    ] {
        let mut groups = DrawGroups::new(MultiDrawSupport::Native);
        groups.append_bin([Some((a, member(4))), Some((b, member(7)))].into_iter());
        assert_eq!(ranges(&groups), [(a, 0..1), (b, 1..2)]);
    }
}
