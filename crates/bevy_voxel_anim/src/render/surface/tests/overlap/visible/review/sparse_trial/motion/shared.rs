//! Translate the sparse trial's layout and temporary work into logical byte charges.
mod tests;
use super::*;
use crate::render::test_support::admission::pixels;
pub(super) use crate::render::test_support::admission::{Grant, Lease, attachment_bytes};

#[derive(Clone, Copy)]
pub(super) enum Work<'a> {
    Screenshot(Scan),
    Readback(Scan),
    // The trial has already charged the pair for the entire serial block.
    Retained(Scan, &'a Attachments),
    Timing,
    DecodeAudit,
}

impl SharedBudget {
    pub(super) fn report_readback(&self, device: &RenderDevice) {
        let (winners, total) = self.current();
        let allocated = device
            .wgpu_device()
            .generate_allocator_report()
            .map(|report| report.total_allocated_bytes);
        eprintln!("readback_bytes,winners={winners},account={total},allocator={allocated:?}");
    }

    // One lease per view and physical size, shared by dense and tiled work.
    pub(super) fn packed_output(&self, size: UVec2, limits: &WgpuLimits) -> Option<Lease> {
        self.auxiliary(OutputLayout::Packed.bytes(size, limits)?)
    }

    pub(super) fn admit(
        &self,
        layout: &Layout,
        storage: &Storage,
        work: Work<'_>,
        prior: Option<&Lease>,
    ) -> Option<Grant> {
        let (bytes, directory, reusable) = match storage {
            Storage::Dense => (layout.bytes, 0, None),
            Storage::Tiled(pool) => (pool.bytes, pool.directory_bytes, prior),
        };
        self.reserve_frame(bytes, directory, frame_bytes(layout, work)?, reusable)
    }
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
