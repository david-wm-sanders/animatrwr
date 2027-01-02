//! Plan 25 H.1. Single-process fixture counters. The coarse pass never
//! clocks individual actors. Nested spans run only in a separate replay.
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Instant,
};

pub(crate) static ENABLED: AtomicBool = AtomicBool::new(false);
pub(crate) static DETAIL: AtomicBool = AtomicBool::new(false);
pub(crate) static PLAYBACK: Meter = Meter::new();
pub(crate) static GATHER: Meter = Meter::new();
pub(crate) static COMMIT: Meter = Meter::new();
pub(crate) static SELECT: Meter = Meter::new();
pub(crate) static ADVANCED: Meter = Meter::new();
pub(crate) static DEFERRED: Meter = Meter::new();
pub(crate) static REUSED: Meter = Meter::new();
pub(crate) static MISSES: Meter = Meter::new();
pub(crate) static BONES: Meter = Meter::new();
pub(crate) static GUIDES: Meter = Meter::new();
pub(crate) static BOUNDS: Meter = Meter::new();
pub(crate) static UPLOAD: Meter = Meter::new();
pub(crate) static CLOCK_OVERRIDE: Meter = Meter::new();
pub(crate) static ADAPT: Meter = Meter::new();
pub(crate) static EXTRACT: Meter = Meter::new();
pub(crate) static WRITES: Meter = Meter::new();
pub(crate) static BUILDS: Meter = Meter::new();
pub(crate) static REBUILDS: Meter = Meter::new();
pub(crate) static COMPARES: Meter = Meter::new();

pub(crate) struct Meter {
    nanos: AtomicU64,
    calls: AtomicU64,
}

impl Meter {
    const fn new() -> Self {
        Self {
            nanos: AtomicU64::new(0),
            calls: AtomicU64::new(0),
        }
    }

    pub(crate) fn start(&self) -> Option<Span<'_>> {
        ENABLED.load(Relaxed).then(|| Span(self, Instant::now()))
    }

    pub(crate) fn detail(&self) -> Option<Span<'_>> {
        DETAIL.load(Relaxed).then(|| Span(self, Instant::now()))
    }

    pub(crate) fn record(&self) {
        if DETAIL.load(Relaxed) {
            self.calls.fetch_add(1, Relaxed);
        }
    }

    pub(crate) fn take(&self) -> (u64, u64) {
        (self.nanos.swap(0, Relaxed), self.calls.swap(0, Relaxed))
    }
}

pub(crate) struct Span<'a>(&'a Meter, Instant);

impl Drop for Span<'_> {
    fn drop(&mut self) {
        let elapsed = u64::try_from(self.1.elapsed().as_nanos()).unwrap();
        self.0.nanos.fetch_add(elapsed, Relaxed);
        self.0.calls.fetch_add(1, Relaxed);
    }
}
