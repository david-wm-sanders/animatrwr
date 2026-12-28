//! Plan 35, 6B. One admission account per trial render world. The two
//! ceilings bound logical allocations, not driver residency or board use.
//! Keep the external supervisor and its headroom checks in place.
mod tests;
use bevy::prelude::{Resource, UVec2, default};
use std::sync::{Arc, Mutex};

const MIB: u64 = 1 << 20;
// Serial transfers and validation share one reserve across the trial views.
pub(in crate::render) const SHARED_TRANSFER_BYTES: u64 = 64 * MIB;
pub(in crate::render) const MIXED_WINNER_MIB: u64 = 1536;
pub(in crate::render) const MIXED_TOTAL_MIB: u64 = 3072;

// The control keeps its original supervisor estimates. Larger ceilings
// require an explicit trial and never determine the starting allocation.
pub(in crate::render) const FIXED_POOL_BYTES: u64 = 256 * MIB;

#[derive(Clone, Copy)]
pub(in crate::render) enum BudgetPolicy {
    Fixed,
    ResolutionAware,
}

impl BudgetPolicy {
    // Use physical area so rotating a viewport cannot change its budget.
    // Both dimensions are u32, so their product always fits in u64.
    pub(in crate::render) fn pool_bytes(self, size: UVec2) -> u64 {
        let pixels = u64::from(size.x) * u64::from(size.y);
        match self {
            Self::Fixed => FIXED_POOL_BYTES,
            Self::ResolutionAware if pixels <= 1920 * 1080 => FIXED_POOL_BYTES,
            Self::ResolutionAware if pixels <= 2560 * 1440 => 2 * FIXED_POOL_BYTES,
            Self::ResolutionAware => 4 * FIXED_POOL_BYTES,
        }
    }

    // Only a failed reservation can use this temporary dense buffer.
    pub(in crate::render) fn recovery_bytes(self, size: UVec2) -> u64 {
        2 * self.pool_bytes(size)
    }
}

#[derive(Clone, Copy, Default)]
struct Bytes {
    winners: u64,
    total: u64,
}

#[derive(Clone, Resource)]
pub(in crate::render) struct SharedBudget {
    limit: Bytes,
    peak: Arc<Mutex<Bytes>>,
    live: Arc<Mutex<Bytes>>,
}

impl Default for SharedBudget {
    fn default() -> Self {
        // Trial settings only. Allow one maximum retained pool plus one
        // maximum retry, subject to a separate limit on all modelled bytes.
        Self::new(3072 * MIB, 4608 * MIB)
    }
}

// A retained buffer, a submitted frame and its completion guard may refer
// to the same allocation. Only the last owner returns its bytes.
pub(in crate::render) type Lease = Arc<Charge>;

pub(in crate::render) struct Charge {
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

pub(in crate::render) struct Grant {
    pub winner: Lease,
    pub reuse: bool,
    _scratch: Lease,
}

impl SharedBudget {
    pub(in crate::render) fn current(&self) -> (u64, u64) {
        let live = *self.live.lock().unwrap();
        (live.winners, live.total)
    }

    // Stored compute surfaces retire their winners and directory together.
    // Check the complete view against the same limit as hardware tile pools.
    pub(in crate::render) fn stored(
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
    pub(in crate::render) fn trial_limits(&mut self, winners: u64, total: u64) {
        let live = *self.live.lock().unwrap();
        assert_eq!(live.winners, 0);
        assert!(live.total <= total);
        self.limit = Bytes { winners, total };
        *self.peak.lock().unwrap() = live;
    }

    pub(in crate::render) fn trial_peak(&self) -> (u64, u64) {
        let peak = *self.peak.lock().unwrap();
        (peak.winners, peak.total)
    }

    pub(in crate::render) fn mixed() -> Self {
        Self::new(MIXED_WINNER_MIB * MIB, MIXED_TOTAL_MIB * MIB)
    }

    pub(in crate::render) fn new(winners: u64, total: u64) -> Self {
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
    pub(in crate::render) fn auxiliary(&self, bytes: u64) -> Option<Lease> {
        Some(self.reserve(0, 0, bytes)?.1)
    }

    pub(in crate::render) fn camera(&self, size: UVec2) -> Option<Lease> {
        // Match the resize estimate: visibility depth, MSAA colour/depth,
        // two resolves, target and capture. Charge attachments separately.
        self.auxiliary(pixels(size)?.checked_mul(16 + 48 + 16 + 8)?)
    }

    // Pass a prior lease only when the layout supports reusing winner storage.
    // Directory and scratch bytes are always charged for this frame.
    pub(in crate::render) fn reserve_frame(
        &self,
        bytes: u64,
        directory: u64,
        other: u64,
        prior: Option<&Lease>,
    ) -> Option<Grant> {
        let reuse = prior.filter(|held| {
            Arc::ptr_eq(&held.live, &self.live)
                && held.bytes.winners == bytes
                && Arc::strong_count(held) == 1
        });
        let (new, scratch) =
            self.reserve(if reuse.is_some() { 0 } else { bytes }, directory, other)?;
        Some(Grant {
            winner: reuse.cloned().or(new)?,
            reuse: reuse.is_some(),
            _scratch: scratch,
        })
    }
}

pub(in crate::render) fn pixels(size: UVec2) -> Option<u64> {
    (size.min_element() > 0).then(|| u64::from(size.x) * u64::from(size.y))
}

// Four samples each of R32Uint ownership and Depth32Float.
pub(in crate::render) fn attachment_bytes(size: UVec2) -> Option<u64> {
    pixels(size)?.checked_mul(4 * (4 + 4))
}
