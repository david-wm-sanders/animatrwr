//! CPU-only. A live grant stands in for work awaiting the serial GPU wait.
use super::*;

fn screen(size: UVec2) -> Layout {
    pack(
        std::iter::once(URect::from_corners(UVec2::ZERO, size)),
        size,
        u64::MAX,
    )
    .unwrap()
}

#[test]
fn cameras_share_a_cap_including_directories_and_retries() {
    let mut world = World::new();
    let mut first = ViewPool::for_view(world.spawn_empty().id(), 8);
    let mut second = ViewPool::for_view(world.spawn_empty().id(), 4);
    let mut layout = screen(UVec2::splat(8));
    let limits = WgpuLimits::default();
    let a = first.plan(&mut layout, &limits, false).unwrap();
    let b = second.plan(&mut layout, &limits, false).unwrap();
    let retry = second.plan(&mut layout, &limits, true).unwrap();
    // One 8x8 tile plus two directory words. The second camera uses one
    // 4x4 tile and five words. Its dense retry needs all 64 pixels.
    let shared = SharedBudget::new(4104 + 1044, u64::MAX);
    let in_flight = shared.admit(&layout, &a, Work::Timing, None).unwrap();
    let held = in_flight.winner.clone();
    let other = shared.clone();
    let failed = other.admit(&layout, &b, Work::Timing, None).unwrap();
    assert_eq!(shared.current().0, 5148);
    drop(failed);
    let before = shared.current();
    assert!(other.admit(&layout, &retry, Work::Timing, None).is_none());
    assert_eq!(shared.current(), before);
    // Dropping the camera cannot free the submitted allocation early.
    drop(held);
    drop(first);
    assert_eq!(shared.current(), before);
    drop(in_flight);
    let dense = other.admit(&layout, &retry, Work::Timing, None).unwrap();
    assert_eq!(shared.current().0, 4096);
    drop(dense);
    assert_eq!(shared.current(), (0, 0));
}

#[test]
fn exact_reuse_only_after_completion_and_only_in_the_same_account() {
    let mut layout = screen(UVec2::splat(8));
    let mut pool = ViewPool::for_view(Entity::PLACEHOLDER, 8);
    let plan = pool
        .plan(&mut layout, &WgpuLimits::default(), false)
        .unwrap();
    let shared = SharedBudget::new(4104, u64::MAX);
    let pending = shared.admit(&layout, &plan, Work::Timing, None).unwrap();
    let retained = pending.winner.clone();
    let again = || shared.admit(&layout, &plan, Work::Timing, Some(&retained));
    assert!(again().is_none());
    drop(pending);
    assert_eq!(shared.current(), (4096, 4096));
    let wrong = SharedBudget::new(4103, u64::MAX);
    assert!(
        wrong
            .admit(&layout, &plan, Work::Timing, Some(&retained))
            .is_none()
    );
    let reused = again().unwrap();
    assert!(reused.reuse);
    assert_eq!(shared.current().0, 4104);
    drop(reused);
    drop(retained);
    assert_eq!(shared.current(), (0, 0));
}

#[test]
fn hybrid_shrink_and_regrowth_charge_old_and_new_until_released() {
    let mut layout = screen(UVec2::splat(80));
    let mut pool = ViewPool::for_view(Entity::PLACEHOLDER, 8);
    let limits = WgpuLimits::default();
    pool.requested = 100;
    let large = pool.plan(&mut layout, &limits, false).unwrap();
    for _ in 0..59 {
        assert_eq!(pool.history.observe(100, 10), None);
    }
    pool.requested = pool.history.observe(100, 10).unwrap();
    assert_eq!(pool.requested, 11);
    let small = pool.plan(&mut layout, &limits, false).unwrap();
    let peak = 111 * 4096 + 101 * 4;
    for cap in [peak - 1, peak] {
        let shared = SharedBudget::new(cap, u64::MAX);
        let held = shared
            .admit(&layout, &large, Work::Timing, None)
            .unwrap()
            .winner;
        let replacement = shared.admit(&layout, &small, Work::Timing, Some(&held));
        if cap < peak {
            assert!(replacement.is_none());
            assert_eq!(shared.current().0, 100 * 4096);
            continue;
        }
        let replacement = replacement.unwrap();
        assert!(!replacement.reuse);
        assert_eq!(shared.current().0, peak);
        drop(held);
        let trimmed = replacement.winner.clone();
        assert_eq!(shared.current().0, 11 * 4096 + 404);
        drop(replacement);
        assert_eq!(shared.current().0, 11 * 4096);
        pool.requested = pool.history.observe(11, 12).unwrap();
        assert_eq!(
            pool.plan(&mut layout, &limits, false).as_ref(),
            Some(&large)
        );
        let regrown = shared
            .admit(&layout, &large, Work::Timing, Some(&trimmed))
            .unwrap();
        assert_eq!(shared.current().0, peak);
        drop(trimmed);
        drop(regrown);
        assert_eq!(shared.current(), (0, 0));
    }
}

#[test]
fn device_limit_counts_camera_overlap_output_bins_and_other_producers() {
    let size = UVec2::new(17, 8);
    let layout = screen(size);
    let pixels = 17 * 8;
    let output = pixels * 32;
    let mesh = 64;
    let camera = pixels * 88;
    // Two partial 16px bins, three offsets, two references and two listed IDs.
    let bins = 7 * 4;
    let extra = pixels * 32 + 96 + bins + 4;
    assert_eq!(
        frame_bytes(&layout, Work::Readback(Scan::Masked16)),
        Some(extra)
    );
    let total = camera + output + mesh + layout.bytes + extra;
    for max in [total - 1, total] {
        let shared = SharedBudget::new(layout.bytes, max);
        let resident = shared.camera(size).unwrap();
        let pipelines = shared.packed_output(size, &WgpuLimits::default()).unwrap();
        let fragments = shared.auxiliary(mesh).unwrap();
        let prior = shared.current();
        assert_eq!(prior.0, 0);
        let frame = shared.admit(
            &layout,
            &Storage::Dense,
            Work::Readback(Scan::Masked16),
            None,
        );
        assert_eq!(frame.is_some(), max == total);
        if frame.is_some() {
            assert_eq!(shared.current().1, total);
            assert!(shared.camera(UVec2::ONE).is_none());
        }
        drop(frame);
        assert_eq!(shared.current(), prior);
        let replacement = shared.camera(UVec2::ONE).unwrap();
        assert_eq!(shared.current().1, prior.1 + 88);
        drop((resident, pipelines, fragments));
        assert_eq!(shared.current().1, 88);
        drop(replacement);
        assert_eq!(shared.current(), (0, 0));
    }
}

#[test]
fn four_k_readback_fits_with_a_bounded_reader() {
    let shared = SharedBudget::default();
    let size = cases::SIZE_4K;
    let _camera = shared.camera(size).unwrap();
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 512 * 1024 * 1024,
        max_buffer_size: 512 * 1024 * 1024,
        ..default()
    };
    let _output = shared.packed_output(size, &limits).unwrap();
    let rect = URect::from_corners(UVec2::ZERO, size);
    let layout = pack(std::iter::repeat_n(rect, 4), size, u64::MAX).unwrap();
    assert!(layout.bytes <= BudgetPolicy::ResolutionAware.recovery_bytes(size));
    let _reader = shared.auxiliary(readback::LIMIT).unwrap();
    let before = shared.current();
    let frame = shared
        .admit(&layout, &Storage::Dense, Work::Readback(Scan::Full), None)
        .unwrap();
    assert!(shared.auxiliary(layout.bytes - readback::LIMIT).is_none());
    drop(frame);
    assert_eq!(shared.current(), before);
    let timing = shared
        .admit(&layout, &Storage::Dense, Work::Timing, None)
        .unwrap();
    assert_eq!(shared.current().0, layout.bytes);
    drop(timing);
    assert_eq!(shared.current(), before);
}
