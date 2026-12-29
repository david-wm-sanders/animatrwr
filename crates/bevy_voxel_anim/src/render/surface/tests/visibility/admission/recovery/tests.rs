use super::*;

fn fixture(format: WinnerFormat, tile: u32) -> (ViewPool, Layout) {
    let mut pool = ViewPool::for_view(Entity::PLACEHOLDER, tile);
    pool.format = format;
    pool.requested = grow(6);
    let bounds = URect::new(0, 0, 33, 17);
    let layout = pack_for(std::iter::once(bounds), bounds.max, u64::MAX, format).unwrap();
    (pool, layout)
}

#[test]
fn retry_accounts_for_stride_directory_and_pending_bytes_before_growth() {
    for format in [WinnerFormat::Shaded, WinnerFormat::DepthOwner] {
        for tile in [4, 8] {
            let (view, mut layout) = fixture(format, tile);
            let mut limits = WgpuLimits::default();
            let dir = u64::from(sparse::directory(&mut layout, tile, &limits).unwrap()) * 4;
            let slot = u64::from(tile * tile * 4) * format.stride();
            let exact = dir + 6 * slot;
            let total = exact + 33 * 17 * 32 + 96 + 4;
            let shared = SharedBudget::new(exact + slot, total + slot);
            let held = shared.auxiliary(1).unwrap();
            let (plan, grant) = view
                .replay(&mut layout, &limits, &shared, Work::Timing, 6)
                .unwrap();
            assert_eq!(
                plan,
                Storage::Tiled(sparse::Budget {
                    capacity: 6,
                    bytes: 6 * slot,
                    directory_bytes: dir
                })
            );
            drop((grant, held));
            let (plan, grant) = view
                .replay(&mut layout, &limits, &shared, Work::Timing, 6)
                .unwrap();
            assert!(matches!(
                plan,
                Storage::Tiled(sparse::Budget { capacity: 7, .. })
            ));
            drop(grant);
            let tight = SharedBudget::new(exact - 1, u64::MAX);
            assert!(matches!(
                view.replay(&mut layout, &limits, &tight, Work::Timing, 6),
                Err(FrameError::Refused { .. })
            ));
            // Isolate the winner binding. This viewport fits the same
            // limit even with 8-byte winners, but two dense layers cannot.
            let rect = URect::new(0, 0, 3 * tile, 2 * tile);
            let mut layout = pack_for([rect; 2].into_iter(), rect.max, u64::MAX, format).unwrap();
            limits.max_storage_buffer_binding_size = 6 * slot;
            assert!(matches!(
                view.replay(&mut layout, &limits, &shared, Work::Timing, 6)
                    .unwrap()
                    .0,
                Storage::Tiled(sparse::Budget { capacity: 6, .. })
            ));
            limits.max_storage_buffer_binding_size -= 1;
            assert!(
                view.replay(&mut layout, &limits, &shared, Work::Timing, 6)
                    .is_err()
            );
        }
    }
}

#[test]
fn padded_sparse_edges_can_require_dense_recovery() {
    for format in [WinnerFormat::Shaded, WinnerFormat::DepthOwner] {
        let (mut view, mut layout) = fixture(format, 8);
        let limits = WgpuLimits::default();
        let shared = SharedBudget::new(layout.bytes, u64::MAX);
        view.requested = grow(15);
        let (plan, grant) = view
            .replay(&mut layout, &limits, &shared, Work::Timing, 15)
            .unwrap();
        assert_eq!(plan, Storage::Dense);
        assert!(
            view.replay(&mut layout, &limits, &shared, Work::Timing, 15)
                .is_err()
        );
        drop(grant);
        assert!(
            view.replay(&mut layout, &limits, &shared, Work::Timing, 15)
                .is_ok()
        );
    }
}

#[test]
fn invalid_counts_and_changed_replay_never_trigger_a_third_gather() {
    let (mut view, mut layout) = fixture(WinnerFormat::Shaded, 8);
    for used in [0, 16, u32::MAX] {
        assert!(matches!(
            view.replay(
                &mut layout,
                &WgpuLimits::default(),
                &SharedBudget::default(),
                Work::Timing,
                used
            ),
            Err(FrameError::InvalidCount { .. })
        ));
    }
    assert!(Attempt::Initial.check(0, 1, 15).is_ok());
    assert!(matches!(
        Attempt::Initial.check(16, 1, 15),
        Err(FrameError::InvalidCount { .. })
    ));
    for next in [5, 6, 7] {
        let mut calls = 0;
        let result = view.recover(|_, attempt| {
            calls += 1;
            match attempt {
                Attempt::Initial => attempt.check(6, 1, 15),
                Attempt::Replay(6) => attempt.check(next, 6, 15),
                _ => unreachable!(),
            }
        });
        assert_eq!(calls, 2);
        assert_eq!(result.is_ok(), next == 6);
    }
    let before = view.retries;
    assert_eq!(
        view.recover(|_, _| Err::<(), _>(FrameError::MissingCount)),
        Err(FrameError::MissingCount)
    );
    assert_eq!(view.retries, before);
    assert_eq!(view.recover(|_, _| Ok(42)), Ok(42));
}

#[test]
fn rejected_overflow_keeps_the_last_request_without_replaying() {
    let (mut view, _) = fixture(WinnerFormat::DepthOwner, 8);
    view.recovery = Recovery::Reject;
    let previous = view.requested;
    let used = previous + 1;
    let result = view.recover(|pool, attempt| {
        assert_eq!(attempt, Attempt::Initial);
        pool.requested = grow(used);
        attempt.check(used, previous, 15)
    });
    assert_eq!(result, Err(FrameError::Overflow(used)));
    assert_eq!(view.requested, previous);
    assert_eq!(view.retries, 0);
}

#[test]
fn a_refused_pose_does_not_set_the_next_request() {
    let (mut view, _) = fixture(WinnerFormat::Shaded, 8);
    let previous = view.requested;
    let result = view.recover(|view, attempt| {
        if attempt == Attempt::Initial {
            view.requested = grow(100);
            return Err(FrameError::Overflow(100));
        }
        Err::<(), _>(FrameError::Unsupported)
    });
    assert_eq!(result, Err(FrameError::Unsupported));
    assert_eq!(view.requested, previous);
    assert_eq!(view.retries, 1);
}

#[test]
fn replay_respects_the_normal_ceiling_even_when_the_device_can_allocate_more() {
    let limits = WgpuLimits {
        max_buffer_size: 2 * FIXED_RECOVERY_BYTES,
        max_storage_buffer_binding_size: 2 * FIXED_RECOVERY_BYTES,
        ..default()
    };
    for format in [WinnerFormat::Shaded, WinnerFormat::DepthOwner] {
        let (mut view, _) = fixture(format, 8);
        let rect = URect::new(0, 0, 3840, 2160);
        let mut layout = pack_for([rect; 3].into_iter(), rect.max, u64::MAX, format).unwrap();
        let account = SharedBudget::default();
        let words = sparse::directory(&mut layout, 8, &limits).unwrap();
        let slots =
            u32::try_from((FIXED_POOL_BYTES - u64::from(words) * 4) / (256 * format.stride()))
                .unwrap();
        view.requested = grow(slots);
        let (plan, grant) = view
            .replay(&mut layout, &limits, &account, Work::Timing, slots)
            .unwrap();
        assert!(matches!(plan,Storage::Tiled(pool) if pool.capacity == slots));
        drop(grant);
        assert!(matches!(
            view.replay(&mut layout, &limits, &account, Work::Timing, slots + 1),
            Err(FrameError::Refused { .. })
        ));
    }
}
