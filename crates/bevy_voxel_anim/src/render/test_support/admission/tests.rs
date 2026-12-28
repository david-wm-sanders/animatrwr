//! Admission accounting without a GPU, renderer or trial layout.
use super::*;

#[test]
fn physical_area_selects_the_next_tier_in_either_orientation() {
    let policy = BudgetPolicy::ResolutionAware;
    for (size, mib) in [
        (UVec2::new(513, 387), 256),
        (UVec2::new(1920, 1080), 256),
        (UVec2::new(1920 * 1080 + 1, 1), 512),
        (UVec2::new(2560, 1440), 512),
        (UVec2::new(2560 * 1440 + 1, 1), 1024),
        (UVec2::new(3840, 2160), 1024),
        (UVec2::splat(u32::MAX), 1024),
    ] {
        for viewport in [size, UVec2::new(size.y, size.x)] {
            assert_eq!(policy.pool_bytes(viewport), mib * 1024 * 1024);
            assert_eq!(policy.recovery_bytes(viewport), 2 * mib * 1024 * 1024);
            assert_eq!(BudgetPolicy::Fixed.pool_bytes(viewport), FIXED_POOL_BYTES);
        }
    }
}

#[test]
fn attachment_pair_uses_one_non_winner_lease() {
    let bytes = attachment_bytes(UVec2::new(2560, 1440)).unwrap();
    assert_eq!(bytes, 117_964_800);
    assert_eq!(attachment_bytes(UVec2::ZERO), None);
    assert_eq!(attachment_bytes(UVec2::splat(u32::MAX)), None);
    let budget = SharedBudget::default();
    let lease = budget.auxiliary(bytes).unwrap();
    assert_eq!(budget.current().0, 0);
    assert_eq!(budget.current().1, bytes);
    drop(lease);
    assert_eq!(budget.current().1, 0);
}

#[test]
fn arithmetic_overflow_cannot_bypass_admission() {
    let shared = SharedBudget::new(u64::MAX, u64::MAX);
    assert!(shared.camera(UVec2::splat(u32::MAX)).is_none());
    assert!(shared.reserve(u64::MAX, 1, 0).is_none());
    let pending = shared.auxiliary(u64::MAX).unwrap();
    assert!(shared.auxiliary(1).is_none());
    drop(pending);
    assert_eq!(shared.current(), (0, 0));
}

#[test]
fn submitted_winners_are_reusable_only_after_the_last_reader_releases_them() {
    let budget = SharedBudget::new(96, 128);
    let frame = budget.reserve_frame(80, 16, 32, None).unwrap();
    let retained = frame.winner.clone();
    let retry = || budget.reserve_frame(80, 16, 32, Some(&retained));
    assert!(retry().is_none());
    assert_eq!(budget.current(), (96, 128));
    drop(frame);
    assert_eq!(budget.current(), (80, 80));

    let other = SharedBudget::new(96, 128);
    let separate = other.reserve_frame(80, 16, 32, Some(&retained)).unwrap();
    assert!(!separate.reuse);
    assert_eq!(other.current(), (96, 128));
    assert!(budget.reserve_frame(79, 16, 32, Some(&retained)).is_none());
    let reused = retry().unwrap();
    assert!(reused.reuse);
    assert_eq!(budget.current(), (96, 128));
    drop((reused, retained, separate));
    assert_eq!(budget.current(), (0, 0));
    assert_eq!(other.current(), (0, 0));
}

#[test]
fn stored_views_check_their_own_cap_before_charging_the_shared_account() {
    let budget = SharedBudget::mixed();
    let size = UVec2::new(1920, 1080);
    let first = budget.stored(size, 0, FIXED_POOL_BYTES, 8).unwrap();
    assert!(budget.stored(size, FIXED_POOL_BYTES, 1, 0).is_none());
    assert!(budget.stored(size, u64::MAX, 1, 0).is_none());
    assert_eq!(budget.current(), (FIXED_POOL_BYTES, FIXED_POOL_BYTES + 8));
    drop(first);
    assert_eq!(budget.current(), (0, 0));
    assert_eq!(
        budget.trial_peak(),
        (FIXED_POOL_BYTES, FIXED_POOL_BYTES + 8)
    );
}
