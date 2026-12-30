//! Future allocations use completed samples. Current-frame correctness
//! belongs to the GPU, independently of whether a sample ever arrives.
use super::{
    Issue,
    layout::{Layout, MAX_REFERENCES, Reservation},
    pipelines::Slot,
};
use bevy::{
    platform::collections::HashMap,
    render::{
        render_resource::{Buffer, BufferDescriptor, BufferUsages, CommandEncoder, MapMode},
        renderer::RenderDevice,
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

pub(super) const FEEDBACK_BYTES: u64 = if cfg!(test) { 24 } else { 16 };

// One per camera pass. A single oversized point defeats the flat contour
// empty-block test. Wait for two completed clear frames before going back.
#[cfg(test)]
#[derive(Default, Clone, Copy)]
pub(super) struct Selector {
    quiet: u8,
    pub regional: bool,
}

#[cfg(test)]
impl Selector {
    fn observe(&mut self, oversized: Option<u32>) {
        match oversized {
            None => return,
            Some(0) => self.quiet = self.quiet.saturating_add(1),
            Some(_) => self.quiet = 0,
        }
        self.regional = self.quiet == 0 || (self.regional && self.quiet < 2);
    }
}
// The largest possible prefix is 64 * floor(u32::MAX / 64).
const IDLE: u32 = u32::MAX;
const PENDING: u32 = IDLE - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Policy {
    Fixed,
    Adaptive,
    #[cfg(test)]
    Forced(u32),
}

impl Policy {
    // Recovery reads the scatter cursors in addition to the fixed shader's
    // inputs. Keep the smaller binding layout on eight-buffer devices.
    pub fn for_device(storage_buffers: u32, routing: &[&str]) -> Self {
        if storage_buffers >= super::pipelines::required_storage_buffers(true, routing) {
            Self::Adaptive
        } else {
            Self::Fixed
        }
    }

    pub fn choose(
        self,
        layout: &Layout,
        old: Option<&mut super::pass::CameraPass>,
    ) -> Result<u32, Issue> {
        if self == Self::Fixed {
            return Ok(layout.ids);
        }
        let points = layout.points;
        #[cfg(test)]
        if let Self::Forced(ids) = self {
            if let Some(pass) = old
                && let Some(f) = &mut pass.feedback
                && f.selector.is_some()
            {
                f.next(ids, points)?;
            }
            // A forced limit applies to both passes. The larger opaque
            // roster must still have room for one shared ID per point.
            return Ok(ids.max(points));
        }
        if let Some(pass) = old
            && let Some(f) = &mut pass.feedback
        {
            return f.next(pass.reservation.layout.ids, points);
        }
        initial(points)
    }
}

pub(super) fn initial(points: u32) -> Result<u32, Issue> {
    let worst = points.checked_mul(MAX_REFERENCES).ok_or(Issue::Extent)?;
    Ok(worst.min((points * 4).max(1 << 18)))
}

pub(super) fn admit(
    mut layout: Layout,
    old: Option<Reservation>,
    adaptive: bool,
    held: &[Reservation],
    budget: u64,
    estimate: impl Fn(Layout) -> Result<Reservation, Issue>,
) -> Result<(Reservation, Reservation), Issue> {
    let check = |layout| {
        let r = estimate(layout)?;
        let r = if adaptive { r.with_feedback() } else { r };
        Ok((r, r.admit(old, adaptive, held, budget)?))
    };
    match (check(layout), old) {
        (Err(Issue::Budget | Issue::Binding), Some(previous))
            if adaptive
                && previous.layout.ids >= layout.points
                && previous.layout.ids != layout.ids =>
        {
            // Optional growth or shrink can wait. Recovery requires space
            // for at most one shared entry per point.
            layout.ids = previous.layout.ids;
            check(layout)
        }
        (other, _) => other,
    }
}

#[derive(Default)]
struct Window {
    samples: u8,
    peak: u32,
}

impl Window {
    fn observe(&mut self, ids: u32, points: u32, demand: u32) -> u32 {
        let target = |n: u32| n.saturating_add(n.div_ceil(2)).min(points * MAX_REFERENCES);
        if u64::from(demand) * 3 < u64::from(ids) {
            self.peak = self.peak.max(demand);
            self.samples += 1;
            if self.samples == 120 {
                let next = target(self.peak).max(initial(points).unwrap_or(ids));
                *self = Self::default();
                return ids.min(next);
            }
        } else {
            *self = Self::default();
            if u64::from(demand) * 5 > u64::from(ids) * 4 {
                return ids.max(target(demand));
            }
        }
        ids
    }
}

pub(super) struct Feedback {
    #[cfg(test)]
    pub selector: Option<(Selector, u32)>,
    #[cfg(test)]
    pub oversized: Arc<AtomicU32>,
    pub fade: bool,
    staging: Buffer,
    // A late callback after device recreation, pass replacement or
    // camera removal can only reach the retired pass's mailbox.
    sample: Arc<AtomicU32>,
    window: Window,
}

impl Feedback {
    // Only after draining the test device. Hold the completed sample as if
    // its map callback were pending, then deliver it or simulate a lost map.
    #[cfg(test)]
    pub fn defer_sample(&self) -> impl FnOnce(bool) + use<> {
        let mailbox = self.sample.clone();
        let demand = mailbox.swap(PENDING, Ordering::AcqRel);
        assert!(demand < PENDING);
        move |deliver| {
            let value = if deliver { demand } else { IDLE };
            assert_eq!(mailbox.swap(value, Ordering::AcqRel), PENDING);
        }
    }

    #[cfg(any(test, feature = "visibility-probe"))]
    pub fn completed(&self) -> Option<u32> {
        let demand = self.sample.load(Ordering::Acquire);
        (demand < PENDING).then_some(demand)
    }

    pub fn new(device: &RenderDevice, fade: bool) -> Self {
        Self {
            #[cfg(test)]
            selector: None,
            #[cfg(test)]
            oversized: Arc::default(),
            fade,
            staging: device.create_buffer(&BufferDescriptor {
                label: Some("Tile list demand"),
                size: FEEDBACK_BYTES,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sample: Arc::new(AtomicU32::new(IDLE)),
            window: Window::default(),
        }
    }

    pub fn next(&mut self, ids: u32, points: u32) -> Result<u32, Issue> {
        let demand = self
            .sample
            .try_update(Ordering::AcqRel, Ordering::Acquire, |value| {
                (value < PENDING).then_some(IDLE)
            });
        #[cfg(test)]
        if let Some((selector, _)) = &mut self.selector {
            selector.observe(demand.ok().map(|_| self.oversized.load(Ordering::Relaxed)));
        }
        let next = demand.map_or(ids, |n| self.window.observe(ids, points, n));
        Ok(next.max(initial(points)?))
    }

    pub fn sample(&self, encoder: &mut CommandEncoder, buffers: &HashMap<Slot, Buffer>) {
        if self
            .sample
            .compare_exchange(IDLE, PENDING, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        // The last header ends the prefix, including on a recoverable miss.
        // In the padded flat trial the global bin precedes empty headers.
        for (slot, offset, size) in [
            (Slot::Status, 0, 4),
            (Slot::Sums, 4, 4),
            (Slot::Headers, 8, 8),
        ] {
            let src = &buffers[&slot];
            encoder.copy_buffer_to_buffer(src, src.size() - size, &self.staging, offset, size);
        }
        #[cfg(test)]
        let oversized = self.selector.map(|(_, first)| {
            // First non-fine bin's exclusive prefix. Subtract it from total
            // demand to count all regional and global IDs before recovery.
            for (slot, src, dst) in [
                (Slot::Sums, first / 256 * 4, 16),
                (Slot::Headers, first * 8, 20),
            ] {
                encoder.copy_buffer_to_buffer(
                    &buffers[&slot],
                    u64::from(src),
                    &self.staging,
                    dst,
                    4,
                );
            }
            self.oversized.clone()
        });
        let read = self.staging.clone();
        let sample = self.sample.clone();
        encoder.map_buffer_on_submit(&self.staging, MapMode::Read, .., move |result| {
            let mut demand = IDLE;
            if result.is_ok() {
                if let Ok(bytes) = read.slice(..).get_mapped_range() {
                    let [status, base, local, shared]: [u32; 4] =
                        bytemuck::pod_read_unaligned(&bytes[..16]);
                    if matches!(status, 0 | 2) {
                        demand = base
                            .checked_add(local)
                            .and_then(|n| n.checked_add(shared))
                            .unwrap_or(IDLE);
                        #[cfg(test)]
                        if let Some(signal) = oversized {
                            let [block, offset]: [u32; 2] =
                                bytemuck::pod_read_unaligned(&bytes[16..]);
                            signal.store(demand - block - offset, Ordering::Relaxed);
                        }
                    }
                }
                read.unmap();
            }
            sample.store(demand, Ordering::Release);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_only_changes_on_completed_feedback() {
        let mut s = Selector::default();
        for (count, expected) in [
            (None, false),
            (Some(0), false),
            (Some(1), true),
            (Some(0), true),
            (None, true),
            (Some(64), true),
            (Some(0), true),
            (Some(0), false),
            (None, false),
        ] {
            s.observe(count);
            assert_eq!(s.regional, expected);
        }
    }

    #[test]
    fn initial_ids_are_bounded() {
        for (n, ids) in [
            (0, 0),
            (4095, 262_080),
            (4096, 262_144),
            (4097, 262_144),
            (65535, 262_144),
            (65536, 262_144),
            (65537, 262_148),
            (10_000_000, 40_000_000),
        ] {
            assert_eq!(initial(n), Ok(ids));
        }
        assert_eq!(initial(u32::MAX / 64 + 1), Err(Issue::Extent));
    }

    #[test]
    fn denied_growth_keeps_the_pool_and_charges_only_replacements() {
        use bevy::{
            prelude::*,
            render::render_resource::{BufferId, WgpuLimits},
        };
        let limits = WgpuLimits::default();
        let size = UVec2::splat(128);
        let pages = [(BufferId::new(), 800_000), (BufferId::new(), 1088)];
        let mut layout = Layout::new(size, &[100_000], &limits).unwrap();
        layout.ids = initial(layout.points).unwrap();
        let estimate =
            |l| Reservation::with_layout(UVec4::new(0, 0, 128, 128), size, l, pages, &limits);
        let old = estimate(layout).unwrap().with_feedback();
        let used = super::super::layout::charge([old].into_iter(), u64::MAX).unwrap();
        layout.ids = 500_000;
        let peak = used + 2_000_000 + FEEDBACK_BYTES;
        let try_grow = |budget| {
            admit(layout, Some(old), true, &[old], budget, estimate)
                .unwrap()
                .0
        };
        assert_eq!(try_grow(peak - 1), old);
        assert_eq!(try_grow(peak).layout.ids, layout.ids);
        layout.ids = u32::MAX;
        assert_eq!(
            admit(layout, Some(old), true, &[old], peak, estimate)
                .unwrap()
                .0,
            old
        );
    }

    #[test]
    fn grow_immediately_but_shrink_only_after_a_quiet_window() {
        let mut w = Window::default();
        let ids = 1_200_000;
        let step = |w: &mut Window, n| w.observe(ids, 100_000, n);
        assert_eq!(step(&mut w, 960_000), ids);
        assert_eq!(step(&mut w, 960_001), 1_440_002);
        assert_eq!(step(&mut w, 6_000_000), 6_400_000);
        for _ in 0..119 {
            assert_eq!(step(&mut w, 0), ids);
        }
        assert_eq!(step(&mut w, 400_000), ids);
        assert_eq!(step(&mut w, 350_000), ids);
        for _ in 0..118 {
            assert_eq!(step(&mut w, 0), ids);
        }
        assert_eq!(step(&mut w, 0), 525_000);
        for _ in 0..119 {
            assert_eq!(step(&mut w, 0), ids);
        }
        assert_eq!(step(&mut w, 0), 400_000);
    }
}
