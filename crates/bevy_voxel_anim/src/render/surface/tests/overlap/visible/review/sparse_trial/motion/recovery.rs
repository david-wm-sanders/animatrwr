//! One retry of a frozen offscreen pose. Trying budgets here never submits
//! work. A second gather, even an unsuccessful one, exhausts the retry.
use super::*;

mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Recovery {
    SparseFirst,
    DenseOnly,
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Attempt {
    Initial,
    DenseControl,
    Replay(u32),
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(super) enum FrameError {
    #[error("surface layout or allocation unsupported, reduce resolution or visible layers")]
    Unsupported,
    #[error("surface demand mapping failed, no complete image available")]
    MissingCount,
    #[error("invalid surface demand of {used} tiles for {entries} directory entries")]
    InvalidCount { used: u32, entries: u64 },
    #[error("surface demand changed during replay from {expected} to {used} tiles")]
    Changed { expected: u32, used: u32 },
    #[error("surface pool overflow, {0} tiles needed")]
    Overflow(u32),
    #[error(
        "cannot recover {used} tiles at {width}x{height} ({stride} bytes per sample), reduce resolution or visible layers"
    )]
    Refused {
        used: u32,
        width: u32,
        height: u32,
        stride: u64,
    },
}

impl Attempt {
    pub(super) fn check(self, used: u32, capacity: u32, entries: u64) -> Result<(), FrameError> {
        if u64::from(used) > entries {
            return Err(FrameError::InvalidCount { used, entries });
        }
        if let Self::Replay(expected) = self
            && used != expected
        {
            return Err(FrameError::Changed { expected, used });
        }
        if used > capacity {
            return Err(FrameError::Overflow(used));
        }
        Ok(())
    }
}

impl ViewPool {
    // Each invocation owns the frame's resources. An error drops the
    // completed gather and its leases before we can admit a replacement.
    pub(super) fn recover<T>(
        &mut self,
        mut run: impl FnMut(&mut Self, Attempt) -> Result<T, FrameError>,
    ) -> Result<T, FrameError> {
        let previous = self.requested;
        let outcome = match run(self, Attempt::Initial) {
            Err(FrameError::Overflow(used)) if self.recovery != Recovery::Reject => {
                self.retries += 1;
                run(self, Attempt::Replay(used))
            }
            outcome => outcome,
        };
        // A rejected pose must not force an unaffordable reservation on
        // the next frame. Keep the last viable request for the new gather.
        if outcome.is_err() {
            self.requested = previous;
        }
        outcome
    }

    pub(super) fn replay(
        &self,
        layout: &mut Layout,
        limits: &WgpuLimits,
        shared: &SharedBudget,
        work: Work<'_>,
        used: u32,
    ) -> Result<(Storage, shared::Grant), FrameError> {
        let size = layout.size;
        let refused = FrameError::Refused {
            used,
            width: size.x,
            height: size.y,
            stride: layout.format.stride(),
        };
        if !layout.fits(limits)
            || OutputLayout::Packed.bytes(size, limits).is_none()
            || (layout.format == WinnerFormat::DepthOwner && !compact::supported(limits))
        {
            return Err(refused);
        }
        let words = sparse::directory(layout, self.side, limits).ok_or(FrameError::Unsupported)?;
        if used == 0 || used >= words {
            return Err(FrameError::InvalidCount {
                used,
                entries: u64::from(words - 1),
            });
        }
        if self.recovery == Recovery::SparseFirst {
            // Keep the hybrid high-water mark where possible. If either
            // ceiling rejects that headroom, try exactly the observed count.
            let preferred = self.requested.max(used);
            for capacity in [preferred, used] {
                if let Some(pool) =
                    sparse::retained_budget(words, self.side, capacity, layout.format, limits)
                    && pool.bytes + pool.directory_bytes <= self.budget.pool_bytes(size)
                {
                    let plan = Storage::Tiled(pool);
                    if let Some(grant) = shared.admit(layout, &plan, work, None) {
                        return Ok((plan, grant));
                    }
                }
                if preferred == used {
                    break;
                }
            }
        }
        if self.recovery != Recovery::Reject
            && let Some(plan) =
                dense_storage(layout.bytes, self.budget.recovery_bytes(size), limits)
            && let Some(grant) = shared.admit(layout, &plan, work, None)
        {
            return Ok((plan, grant));
        }
        Err(refused)
    }
}
