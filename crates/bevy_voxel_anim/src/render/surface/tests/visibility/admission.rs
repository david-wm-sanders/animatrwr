//! Sparse surface admission and one-retry planning. No device is needed to
//! decide whether a frame fits. The trial owns allocation and submission.
mod handover;
mod limits;
pub mod mixed;
pub mod policy;
mod recovery;
mod shared;
pub mod workloads;

use super::{
    Layout, WinnerFormat, cases, gather, output::OutputLayout, pack, pack_for, sparse, tiles::Scan,
};
use crate::render::{
    surface::{Attachments, tests::readback::chunks as readback},
    test_support::admission::{BudgetPolicy, FIXED_POOL_BYTES, Grant, Lease, SharedBudget},
};
use bevy::{
    prelude::*,
    render::render_resource::{Buffer, WgpuLimits},
};
pub use recovery::{Attempt, FrameError, Recovery};
pub use shared::Work;

pub fn compact_supported(limits: &WgpuLimits) -> bool {
    // Points, centres, jobs, compact input, slots, shaded audit output.
    limits.max_storage_buffers_per_shader_stage >= 6 && limits.max_bindings_per_bind_group >= 14
}

const FIXED_RECOVERY_BYTES: u64 = 2 * FIXED_POOL_BYTES;

#[derive(Debug, PartialEq)]
pub enum Storage {
    Tiled(sparse::Budget),
    Dense,
}

fn choose(
    format: WinnerFormat,
    dense_bytes: u64,
    words: Option<u32>,
    side: u32,
    requested: u32,
    limit: u64,
    limits: &WgpuLimits,
) -> Option<Storage> {
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    if let Some(words) = words
        && matches!(side, 4 | 8)
    {
        let available = limit.saturating_sub(u64::from(words) * 4).min(binding);
        let bytes_per_tile = u64::from(side * side) * 4 * format.stride();
        let slots = u32::try_from(available / bytes_per_tile).unwrap_or(u32::MAX);
        if let Some(plan) =
            sparse::retained_budget(words, side, requested.min(slots), format, limits)
        {
            return Some(Storage::Tiled(plan));
        }
    }
    dense_storage(dense_bytes, limit, limits)
}

pub fn dense_storage(bytes: u64, limit: u64, limits: &WgpuLimits) -> Option<Storage> {
    (bytes <= limit
        && bytes <= limits.max_storage_buffer_binding_size
        && bytes <= limits.max_buffer_size)
        .then_some(Storage::Dense)
}

fn grow(used: u32) -> u32 {
    used.saturating_add(used.div_ceil(10))
}

pub struct Retained {
    pub buffer: Buffer,
    pub lease: Lease,
}

pub struct ViewPool {
    pub camera: Option<Lease>,
    pub budget: BudgetPolicy,
    pub recovery: Recovery,
    pub format: WinnerFormat,
    pub history: policy::History,
    pub view: Entity,
    pub side: u32,
    pub requested: u32,
    pub retained: Option<Retained>,
    pub retries: usize,
    pub allocations: usize,
}

impl ViewPool {
    pub fn for_view(view: Entity, side: u32) -> Self {
        Self {
            camera: None,
            budget: BudgetPolicy::Fixed,
            recovery: Recovery::SparseFirst,
            format: WinnerFormat::Shaded,
            history: policy::History::default(),
            view,
            side,
            // Deliberately exercise recovery on the opening frame without
            // a synchronous calibration pass or a model-specific estimate.
            requested: 1,
            retained: None,
            retries: 0,
            allocations: 0,
        }
    }

    // Plan the opening gather or an explicitly dense diagnostic control.
    pub fn plan(
        &mut self,
        layout: &mut Layout,
        limits: &WgpuLimits,
        dense: bool,
    ) -> Option<Storage> {
        OutputLayout::Packed.bytes(layout.size, limits)?;
        if layout.format == WinnerFormat::DepthOwner && !compact_supported(limits) {
            return None;
        }
        if dense {
            return dense_storage(
                layout.bytes,
                self.budget.recovery_bytes(layout.size),
                limits,
            );
        }
        let words = sparse::directory(layout, self.side, limits);
        if let Some(words) = words {
            // The first directory word holds the reservation counter.
            self.requested = self.history.predict(self.requested, words - 1);
        }
        choose(
            layout.format,
            layout.bytes,
            words,
            self.side,
            self.requested,
            self.budget.pool_bytes(layout.size),
            limits,
        )
    }
}

#[test]
fn capacity_respects_directory_device_and_retry_limits() {
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 8192,
        ..default()
    };
    let plan = |words, bytes| {
        choose(
            WinnerFormat::Shaded,
            8192,
            words,
            8,
            grow(2),
            bytes,
            &limits,
        )
    };
    // Three directory entries plus the counter cost 16 bytes.
    assert!(matches!(
        plan(Some(4), 8208),
        Some(Storage::Tiled(sparse::Budget { capacity: 2, .. }))
    ));
    assert!(matches!(
        plan(Some(4), 8207),
        Some(Storage::Tiled(sparse::Budget { capacity: 1, .. }))
    ));
    assert_eq!(plan(None, 8192), Some(Storage::Dense));
    assert_eq!(plan(None, 8191), None);
    assert_eq!(plan(Some(4), 4111), None);
    assert!(matches!(
        plan(Some(2), 8208),
        Some(Storage::Tiled(sparse::Budget { capacity: 2, .. }))
    ));
    assert_eq!(
        choose(WinnerFormat::Shaded, 8193, None, 8, 1, u64::MAX, &limits),
        None
    );
    assert_eq!(grow(3569), 3926);
    assert_eq!(grow(u32::MAX), u32::MAX);
}
