//! One history per trial view and tile layout. Only the tile count survives
//! a shrink. Dropping the view releases both its history and winner buffer.
use super::*;

// Basic hybrid. Shrink on sustained low demand, then restore the last
// successful peak on overflow without speculatively allocating a larger pool.
#[derive(Default)]
pub struct History {
    peak: u32,
    low: LowDemand,
}

impl History {
    // Start the measured window after the verified opening, keeping its peak.
    pub fn reset_window(&mut self) {
        self.low = LowDemand::default();
    }

    pub fn observe(&mut self, capacity: u32, used: u32) -> Option<u32> {
        if used > capacity {
            self.reset_window();
            return Some(grow(used).max(self.peak));
        }
        self.peak = self.peak.max(capacity);
        self.low.observe(Some(capacity), used)
    }
}

#[derive(Default)]
struct LowDemand {
    consecutive: u8,
    peak: u32,
}

impl LowDemand {
    // Judge the actual allocation, even if a binding limit capped the request.
    // Never learn a smaller size from a failed attempt or empty-only window.
    fn observe(&mut self, capacity: Option<u32>, used: u32) -> Option<u32> {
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
    history.reset_window();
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
