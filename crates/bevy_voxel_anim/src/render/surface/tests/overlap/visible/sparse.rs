//! Each instance has its own rectangle of screen-tile indices. The GPU
//! reserves whole tiles in one shared winner pool, regardless of atlas page.
use super::*;
use visibility::sparse::budget;
pub(super) use visibility::sparse::{Budget, directory, extent, retained_budget};

pub(super) struct Pool {
    pub side: u32,
    pub capacity: u32,
    pub bytes: u64,
    pub slots: Buffer,
}

impl Pool {
    pub fn new(
        device: &RenderDevice,
        layout: &mut Layout,
        side: u32,
        capacity: u32,
    ) -> Option<Self> {
        let limits = device.limits();
        let words = directory(layout, side, &limits)?;
        Some(Self::allocate(
            device,
            side,
            budget(words, side, capacity, layout.format, &limits)?,
        ))
    }

    pub fn allocate(device: &RenderDevice, side: u32, budget: Budget) -> Self {
        let Budget {
            capacity,
            bytes,
            directory_bytes,
        } = budget;
        let slots = device.create_buffer(&BufferDescriptor {
            label: Some("surface tile count and instance slots"),
            size: directory_bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Self {
            side,
            capacity,
            bytes,
            slots,
        }
    }
}
