//! One history per trial view and tile layout. Only the tile count survives
//! a shrink. Dropping the view releases both its history and winner buffer.
use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Policy {
    Retain,
    Trim,
    /// Shrink on sustained low demand and remember the peak for the next overflow.
    #[default]
    Hybrid,
    Cooldown,
    Predictive,
}

#[derive(Default)]
pub(super) struct History {
    policy: Policy,
    peak: u32,
    last_capacity: u32,
    cooldown: u8,
    candidates: u32,
    occupied: u32,
    pub predicted_from: Option<u32>,
    low: LowDemand,
}

impl History {
    // Every comparison starts its observation window after the verified
    // opening, even when the selected policy matches the default. Keep the
    // peak and the last frame's coverage for regrowth and prediction.
    pub fn begin_comparison(&mut self, policy: Policy) {
        self.policy = policy;
        self.low = LowDemand::default();
        self.cooldown = 0;
    }

    // Apply the previous occupancy ratio to the new projected rectangles.
    // Cross multiplication keeps the estimate exact for u32 counts. The
    // ordinary budget check still caps the resulting allocation.
    pub fn predict(&mut self, requested: u32, candidates: u32) -> u32 {
        self.predicted_from = None;
        let previous = std::mem::replace(&mut self.candidates, candidates);
        if self.policy == Policy::Predictive
            && self.peak > requested
            && previous > 0
            && candidates > previous
            && u64::from(self.occupied) * u64::from(candidates)
                > u64::from(requested) * u64::from(previous)
        {
            self.predicted_from = Some(requested);
            return self.peak;
        }
        requested
    }

    pub fn observe(&mut self, capacity: u32, used: u32) -> Option<u32> {
        self.occupied = used;
        if used > capacity {
            self.low = LowDemand::default();
            let target = grow(used);
            return Some(
                if matches!(
                    self.policy,
                    Policy::Hybrid | Policy::Cooldown | Policy::Predictive
                ) {
                    target.max(self.peak)
                } else {
                    target
                },
            );
        }
        self.peak = self.peak.max(capacity);
        let previous = std::mem::replace(&mut self.last_capacity, capacity);
        if self.policy == Policy::Retain {
            return None;
        }
        // Count the first successful regrown frame as the first hold frame.
        if matches!(self.policy, Policy::Cooldown | Policy::Predictive)
            && previous != 0
            && capacity > previous
        {
            self.cooldown = 60;
            self.low = LowDemand::default();
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }
        self.low.observe(Some(capacity), used)
    }
}

#[derive(Default)]
pub(super) struct LowDemand {
    consecutive: u8,
    peak: u32,
}

impl LowDemand {
    // Judge the actual allocation, even if a binding limit capped the request.
    // Never learn a smaller size from a failed attempt or empty-only window.
    pub(super) fn observe(&mut self, capacity: Option<u32>, used: u32) -> Option<u32> {
        if capacity.is_none_or(|slots| used.saturating_mul(4) >= slots) {
            *self = Self::default();
            return None;
        }
        self.peak = self.peak.max(used);
        self.consecutive += 1;
        if self.consecutive < 60 {
            return None;
        }
        let peak = std::mem::take(self).peak;
        (peak > 0).then(|| grow(peak))
    }
}

#[test]
fn predict_only_when_projected_occupancy_exceeds_capacity() {
    let mut history = History {
        policy: Policy::Predictive,
        ..default()
    };
    assert_eq!(history.predict(100, 200), 100);
    history.observe(100, 70);
    assert_eq!(history.predict(20, 40), 20);
    history.observe(20, 10);
    assert_eq!(history.predict(20, 80), 20);
    history.observe(20, 20);
    assert_eq!(history.predict(20, 81), 100);
    assert_eq!(history.predicted_from, Some(20));
    history.observe(100, 0);
    assert_eq!(history.predict(20, u32::MAX), 20);
    assert_eq!(history.predicted_from, None);
}

#[test]
fn cooldown_only_delays_shrinking_after_regrowth() {
    let mut history = History {
        policy: Policy::Cooldown,
        ..default()
    };
    for _ in 0..59 {
        assert_eq!(history.observe(100, 10), None);
    }
    assert_eq!(history.observe(100, 10), Some(11));
    history.observe(11, 10);
    assert_eq!(history.observe(11, 13), Some(100));
    for _ in 0..119 {
        assert_eq!(history.observe(100, 10), None);
    }
    assert_eq!(history.observe(100, 10), Some(11));
}

#[test]
fn shrink_needs_a_full_low_demand_window() {
    let mut history = LowDemand::default();
    for interruption in [Some(25), Some(26), None] {
        for _ in 0..59 {
            assert_eq!(history.observe(Some(100), 24), None);
        }
        assert_eq!(
            history.observe(interruption.map(|_| 100), interruption.unwrap_or(0)),
            None
        );
    }
    assert_eq!(history.observe(Some(100), 19), None);
    for _ in 0..58 {
        assert_eq!(history.observe(Some(100), 5), None);
    }
    assert_eq!(history.observe(Some(100), 1), Some(21));
    for _ in 0..60 {
        assert_eq!(history.observe(Some(21), 0), None);
    }
}

#[test]
fn remember_only_successful_allocations_and_allow_larger_demand() {
    let mut history = History::default();
    assert_eq!(history.observe(1, 200), Some(220));
    assert_eq!(history.observe(100, 80), None);
    for _ in 0..59 {
        assert_eq!(history.observe(100, 10), None);
    }
    assert_eq!(history.observe(100, 10), Some(11));
    assert_eq!(history.observe(11, 12), Some(100));
    assert_eq!(history.observe(100, 110), Some(121));
}

#[test]
fn default_replays_the_first_return_with_one_retry() {
    let mut history = History::default();
    // The verified opening ends with nine low-demand frames.
    for _ in 0..9 {
        assert_eq!(history.observe(31_047, 4_000), None);
    }
    history.begin_comparison(Policy::default());
    for _ in 0..59 {
        assert_eq!(history.observe(31_047, 4_463), None);
    }
    assert_eq!(history.observe(31_047, 4_000), Some(4_910));
    assert_eq!(history.observe(4_910, 4_000), None);
    assert_eq!(history.observe(4_910, 5_476), Some(31_047));
    assert_eq!(history.observe(31_047, 13_362), None);
    assert_eq!(history.observe(31_047, 28_224), None);
    // Basic hybrid starts counting immediately after regrowth.
    for _ in 0..59 {
        assert_eq!(history.observe(31_047, 4_000), None);
    }
    assert_eq!(history.observe(31_047, 4_000), Some(4_400));
}

#[test]
fn separate_views_and_recreated_layouts_have_independent_peaks() {
    let mut world = World::new();
    let view = world.spawn_empty().id();
    let other = world.spawn_empty().id();
    let mut a = ViewPool::for_view(view, 8);
    let mut b = ViewPool::for_view(other, 8);
    a.history.observe(100, 80);
    b.history.observe(50, 41);
    assert_eq!(a.history.observe(10, 11), Some(100));
    assert_eq!(b.history.observe(10, 11), Some(50));
    drop(a);
    assert_eq!(
        ViewPool::for_view(view, 4).history.observe(10, 11),
        Some(13)
    );
    world.despawn(other);
    drop(b);
    let replacement = world.spawn_empty().id();
    assert_ne!(other, replacement);
    assert_eq!(
        ViewPool::for_view(replacement, 8).history.observe(10, 11),
        Some(13)
    );
}
