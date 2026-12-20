//! Each instance has its own rectangle of screen-tile indices. The GPU
//! reserves whole tiles in one shared winner pool, regardless of atlas page.
use super::*;

pub(super) struct Pool {
    pub side: u32,
    pub capacity: u32,
    pub bytes: u64,
    pub slots: Buffer,
}

pub(super) fn extent(rect: [u32; 8], side: u32) -> UVec2 {
    let [x, y, right, bottom, ..] = rect;
    UVec2::new(
        right.div_ceil(side) - x / side,
        bottom.div_ceil(side) - y / side,
    )
}

// Word zero is the reservation count. Remaining words are indexed by
// instance and screen tile, never by batch order or the atomic slot number.
fn directory(layout: &mut Layout, side: u32, limits: &WgpuLimits) -> Option<u32> {
    if !matches!(side, 4 | 8) || side * side * 4 > limits.max_compute_invocations_per_workgroup {
        return None;
    }
    let mut next = 1_u32;
    for rect in &mut layout.words {
        let tiles = extent(*rect, side);
        if tiles.max_element() > limits.max_compute_workgroups_per_dimension {
            return None;
        }
        rect[7] = next;
        next = next.checked_add(tiles.x.checked_mul(tiles.y)?)?;
    }
    Some(next)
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
        let capacity = capacity.min(words - 1);
        let samples = capacity.checked_mul(side * side * 4)?;
        let bytes = u64::from(samples) * 16;
        let directory_bytes = u64::from(words) * 4;
        if capacity == 0
            || directory_bytes.max(bytes)
                > limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size)
        {
            return None;
        }
        let slots = device.create_buffer(&BufferDescriptor {
            label: Some("surface tile count and instance slots"),
            size: directory_bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Some(Self {
            side,
            capacity,
            bytes,
            slots,
        })
    }
}

#[test]
fn instance_directories_preserve_unaligned_bounds_and_check_dispatch_limits() {
    let rect = URect::new(7, 3, 16, 9);
    let mut layout = pack([rect, rect].into_iter(), UVec2::splat(16), u64::MAX).unwrap();
    let mut limits = WgpuLimits::default();
    assert_eq!(directory(&mut layout, 8, &limits), Some(9));
    assert_eq!([layout.words[0][7], layout.words[1][7]], [1, 5]);
    assert_eq!(directory(&mut layout, 4, &limits), Some(19));
    assert_eq!(directory(&mut layout, 0, &limits), None);
    limits.max_compute_workgroups_per_dimension = 1;
    assert_eq!(directory(&mut layout, 8, &limits), None);
}
