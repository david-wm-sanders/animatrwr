//! Serial verification only. A map is complete and released before reusing
//! offset zero. Never map the unused tail of the final copy.
use bevy::{
    prelude::*,
    render::{
        render_resource::*,
        renderer::{RenderDevice, RenderQueue},
    },
};
use std::sync::{Arc, OnceLock};

pub const LIMIT: u64 = 64 * 1024 * 1024;

pub struct Reader(Buffer);

fn ranges(size: u64, capacity: u64) -> impl Iterator<Item = (u64, u64)> {
    assert!(size.is_multiple_of(4) && capacity.is_multiple_of(4) && capacity > 0);
    (0..size)
        .step_by(usize::try_from(capacity).unwrap())
        .map(move |offset| (offset, capacity.min(size - offset)))
}

fn require_mapping(result: Option<&bool>, offset: u64) {
    assert_eq!(
        result,
        Some(&true),
        "missing or failed map at byte {offset}"
    );
}

impl Reader {
    pub fn new(world: &World, bytes: u64) -> Self {
        let device = world.resource::<RenderDevice>();
        Self(device.create_buffer(&BufferDescriptor {
            label: Some("bounded sparse verification"),
            size: bytes.clamp(4, LIMIT),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }))
    }

    pub fn chunks(
        &self,
        world: &World,
        source: &Buffer,
        size: u64,
        mut consume: impl FnMut(u64, &[u8]),
    ) {
        assert!(size <= source.size());
        let device = world.resource::<RenderDevice>();
        for (offset, len) in ranges(size, self.0.size()) {
            let mut encoder = device.create_command_encoder(&default());
            encoder.copy_buffer_to_buffer(source, offset, &self.0, 0, len);
            world.resource::<RenderQueue>().submit([encoder.finish()]);
            let slice = self.0.slice(..len);
            let status = Arc::new(OnceLock::new());
            let result = status.clone();
            slice.map_async(MapMode::Read, move |r| result.set(r.is_ok()).unwrap());
            device
                .poll(gpu_benchmark::readback_wait())
                .expect("sparse readback timed out");
            require_mapping(status.get(), offset);
            consume(offset, &slice.get_mapped_range().unwrap());
            self.0.unmap();
        }
    }

    // Small directories and legacy fixtures that explicitly inspect raw files.
    pub fn values<T: bytemuck::Pod>(&self, world: &World, source: &Buffer, size: u64) -> Vec<T> {
        let mut values = Vec::with_capacity(usize::try_from(size).unwrap() / size_of::<T>());
        self.chunks(world, source, size, |_, bytes| {
            values.extend_from_slice(bytemuck::cast_slice(bytes));
        });
        values
    }
}

#[test]
fn copy_only_complete_aligned_ranges_and_the_actual_tail() {
    assert_eq!(ranges(0, LIMIT).count(), 0);
    assert_eq!(ranges(2 * LIMIT, LIMIT).count(), 2);
    assert_eq!(
        ranges(LIMIT + 4, LIMIT).collect::<Vec<_>>(),
        [(0, LIMIT), (LIMIT, 4)]
    );
    assert_eq!(ranges(2_u64 << 30, LIMIT).count(), 32);
}

#[test]
fn reject_missing_or_failed_maps_before_consuming_stale_bytes() {
    for failed in [None, Some(&false)] {
        assert!(std::panic::catch_unwind(|| require_mapping(failed, LIMIT)).is_err());
    }
    require_mapping(Some(&true), 0);
}
