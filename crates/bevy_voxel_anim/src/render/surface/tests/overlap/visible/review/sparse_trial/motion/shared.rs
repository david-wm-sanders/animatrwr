//! Plan 35, 6B. One admission account per trial render world. The two
//! ceilings bound logical allocations, not driver residency or board use.
//! Keep the external supervisor and its headroom checks in place.
mod tests;
use super::*;
use std::sync::Mutex;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Bytes {
    winners: u64,
    total: u64,
}

#[derive(Clone, Resource)]
pub struct SharedBudget {
    limit: Bytes,
    peak: Arc<Mutex<Bytes>>,
    live: Arc<Mutex<Bytes>>,
}

impl Default for SharedBudget {
    fn default() -> Self {
        // Trial settings only. Allow one maximum retained pool plus one
        // maximum retry, subject to a separate limit on all modelled bytes.
        const MIB: u64 = 1024 * 1024;
        Self::new(3072 * MIB, 4608 * MIB)
    }
}

// A retained buffer, a submitted frame and its completion guard may refer
// to the same allocation. Only the last owner returns its bytes.
pub(crate) type Lease = Arc<Charge>;

pub(crate) struct Charge {
    live: Arc<Mutex<Bytes>>,
    bytes: Bytes,
}

impl Drop for Charge {
    fn drop(&mut self) {
        let mut live = self.live.lock().unwrap();
        live.winners -= self.bytes.winners;
        live.total -= self.bytes.total;
    }
}

#[derive(Clone, Copy)]
pub(super) enum Work<'a> {
    Screenshot(Scan),
    Readback(Scan),
    // The trial has already charged the pair for the entire serial block.
    Retained(Scan, &'a Attachments),
    Timing,
    DecodeAudit,
}

pub(super) struct Grant {
    pub winner: Lease,
    pub reuse: bool,
    _scratch: Lease,
}

impl SharedBudget {
    pub(crate) fn current(&self) -> (u64, u64) {
        let live = *self.live.lock().unwrap();
        (live.winners, live.total)
    }

    // Stored compute surfaces retire their winners and directory together.
    // Check the complete view against the same limit as hardware tile pools.
    pub(crate) fn stored(
        &self,
        size: UVec2,
        retained: u64,
        added: u64,
        other: u64,
    ) -> Option<Lease> {
        if retained.checked_add(added)? > BudgetPolicy::ResolutionAware.pool_bytes(size) {
            return None;
        }
        Some(self.reserve(0, added, other)?.1)
    }

    // Switch policies only between serial trials. The shared output and the
    // optional reader stay charged. No previous winner may still be live.
    pub(super) fn trial_limits(&mut self, winners: u64, total: u64) {
        let live = *self.live.lock().unwrap();
        assert_eq!(live.winners, 0);
        assert!(live.total <= total);
        self.limit = Bytes { winners, total };
        *self.peak.lock().unwrap() = live;
    }

    pub(crate) fn trial_peak(&self) -> (u64, u64) {
        let peak = *self.peak.lock().unwrap();
        (peak.winners, peak.total)
    }

    pub(super) fn report_readback(&self, device: &RenderDevice) {
        let live = *self.live.lock().unwrap();
        let allocated = device
            .wgpu_device()
            .generate_allocator_report()
            .map(|report| report.total_allocated_bytes);
        eprintln!(
            "readback_bytes,winners={},account={},allocator={allocated:?}",
            live.winners, live.total
        );
    }

    pub fn new(winners: u64, total: u64) -> Self {
        Self {
            limit: Bytes { winners, total },
            live: default(),
            peak: default(),
        }
    }

    // Admit all or nothing. Keep winner storage independently of the
    // directory, which is rebuilt even when the winner allocation survives.
    fn reserve(&self, winner: u64, directory: u64, other: u64) -> Option<(Option<Lease>, Lease)> {
        let mut live = self.live.lock().unwrap();
        let winners = live.winners.checked_add(winner)?.checked_add(directory)?;
        let scratch = directory.checked_add(other)?;
        let total = live.total.checked_add(winner)?.checked_add(scratch)?;
        if winners > self.limit.winners || total > self.limit.total {
            return None;
        }
        *live = Bytes { winners, total };
        let mut peak = self.peak.lock().unwrap();
        peak.winners = peak.winners.max(winners);
        peak.total = peak.total.max(total);
        let charge = |winners, total| {
            Arc::new(Charge {
                live: self.live.clone(),
                bytes: Bytes { winners, total },
            })
        };
        Some((
            (winner > 0).then(|| charge(winner, winner)),
            charge(directory, scratch),
        ))
    }

    // Camera targets, reusable pipeline outputs and future mesh fragments
    // have their own lifetimes and never consume the cloud winner cap.
    pub(crate) fn auxiliary(&self, bytes: u64) -> Option<Lease> {
        Some(self.reserve(0, 0, bytes)?.1)
    }

    // One lease per view and physical size, shared by dense and tiled work.
    pub(super) fn packed_output(&self, size: UVec2, limits: &WgpuLimits) -> Option<Lease> {
        self.auxiliary(OutputLayout::Packed.bytes(size, limits)?)
    }

    pub(crate) fn camera(&self, size: UVec2) -> Option<Lease> {
        // Match the resize estimate: visibility depth, MSAA colour/depth,
        // two resolves, target and capture. Charge attachments separately.
        self.auxiliary(pixels(size)?.checked_mul(16 + 48 + 16 + 8)?)
    }

    pub(super) fn admit(
        &self,
        layout: &Layout,
        storage: &Storage,
        work: Work<'_>,
        prior: Option<&Lease>,
    ) -> Option<Grant> {
        let (bytes, directory) = match storage {
            Storage::Dense => (layout.bytes, 0),
            Storage::Tiled(pool) => (pool.bytes, pool.directory_bytes),
        };
        let reuse = prior.filter(|held| {
            matches!(storage, Storage::Tiled(_))
                && Arc::ptr_eq(&held.live, &self.live)
                && held.bytes.winners == bytes
                && Arc::strong_count(held) == 1
        });
        let other = frame_bytes(layout, work)?;
        let (new, scratch) =
            self.reserve(if reuse.is_some() { 0 } else { bytes }, directory, other)?;
        Some(Grant {
            winner: reuse.cloned().or(new)?,
            reuse: reuse.is_some(),
            _scratch: scratch,
        })
    }
}

fn pixels(size: UVec2) -> Option<u64> {
    (size.min_element() > 0).then(|| u64::from(size.x) * u64::from(size.y))
}

// Four samples each of R32Uint ownership and Depth32Float.
pub(super) fn attachment_bytes(size: UVec2) -> Option<u64> {
    pixels(size)?.checked_mul(4 * (4 + 4))
}

fn frame_bytes(layout: &Layout, work: Work<'_>) -> Option<u64> {
    let size = layout.size;
    let pixels = pixels(size)?;
    let atlas = if matches!(work, Work::Retained(..)) {
        0
    } else {
        attachment_bytes(size)?
    };
    // A screenshot owns one packed output. Continuous verification holds
    // its shared output separately and maps just one staging buffer at a time.
    let packed = pixels.checked_mul(4 * 8)?;
    let (scan, transient) = match work {
        Work::Screenshot(scan) => (scan, packed.checked_add(4)?),
        // The reader holds a separate lease across poses and both layouts.
        Work::Readback(scan) | Work::Retained(scan, _) => (scan, 4),
        // Only the tiny decode fixture expands into a dense control buffer.
        // Count the expansion and a second job upload, staging is shared.
        Work::DecodeAudit => {
            let samples = layout.bytes.checked_div(layout.format.stride())?;
            let decoded = samples.checked_mul(WinnerFormat::Shaded.stride())?;
            let jobs = u64::try_from(layout.words.len())
                .ok()?
                .checked_mul(size_of::<gather::Job>() as u64)?;
            (Scan::Full, decoded.checked_add(jobs)?)
        }
        Work::Timing => (Scan::Full, 4), // Reservation counter only.
    };
    let draws = u64::try_from(layout.words.len()).ok()?;
    let tables = draws.checked_mul((size_of::<[u32; 8]>() + size_of::<gather::Job>()) as u64)?;
    // Upper bound: every region touches every bin, including padded edges.
    let bins = if scan == Scan::Full {
        0
    } else {
        let tile = scan.side();
        let tiles = u64::from(size.x.div_ceil(tile)) * u64::from(size.y.div_ceil(tile));
        let per_tile = draws.checked_add(1 + u64::from(scan.listed()))?;
        tiles
            .checked_mul(per_tile)?
            .checked_add(1)?
            .checked_mul(4)?
    };
    atlas
        .checked_add(transient)?
        .checked_add(tables)?
        .checked_add(bins)
}
