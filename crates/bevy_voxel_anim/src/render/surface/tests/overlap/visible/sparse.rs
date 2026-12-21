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
pub(super) fn directory(layout: &mut Layout, side: u32, limits: &WgpuLimits) -> Option<u32> {
    if !matches!(side, 4 | 8)
        || side > limits.max_compute_workgroup_size_x
        || side > limits.max_compute_workgroup_size_y
        || limits.max_compute_workgroup_size_z < 4
        || side * side * 4 > limits.max_compute_invocations_per_workgroup
    {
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

// Plan both bindings before allocating either. A reservation is one whole
// tile with four samples per pixel. END (u32::MAX) cannot be a sample index.
#[derive(Debug, PartialEq)]
pub(super) struct Budget {
    pub capacity: u32,
    pub bytes: u64,
    pub directory_bytes: u64,
}

fn budget(
    words: u32,
    side: u32,
    requested: u32,
    format: WinnerFormat,
    limits: &WgpuLimits,
) -> Option<Budget> {
    // A fixed view never needs more slots than its directory has entries.
    retained_budget(
        words,
        side,
        requested.min(words.checked_sub(1)?),
        format,
        limits,
    )
}

// Allow an existing allocation to survive a temporary reduction in visible tiles.
pub(super) fn retained_budget(
    words: u32,
    side: u32,
    capacity: u32,
    format: WinnerFormat,
    limits: &WgpuLimits,
) -> Option<Budget> {
    if words <= 1 || !matches!(side, 4 | 8) {
        return None;
    }
    let samples = capacity.checked_mul(side * side * 4)?;
    let bytes = u64::from(samples) * format.stride();
    let directory_bytes = u64::from(words) * 4;
    let limit = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    (capacity > 0 && directory_bytes.max(bytes) <= limit).then_some(Budget {
        capacity,
        bytes,
        directory_bytes,
    })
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

#[test]
fn tile_budget_checks_both_bindings_and_sort_addresses() {
    let budget = |words, side, requested, limits: &WgpuLimits| {
        self::budget(words, side, requested, WinnerFormat::Shaded, limits)
    };
    let mut limits = WgpuLimits {
        max_storage_buffer_binding_size: 4096,
        max_buffer_size: 8192,
        ..default()
    };
    // Four 4x4 tiles use 4096 bytes. The counter is never a tile.
    assert_eq!(
        budget(5, 4, 10, &limits),
        Some(Budget {
            capacity: 4,
            bytes: 4096,
            directory_bytes: 20,
        })
    );
    assert!(budget(1, 4, 1, &limits).is_none());
    assert!(budget(5, 4, 0, &limits).is_none());
    assert!(budget(6, 4, 5, &limits).is_none());
    assert!(budget(1024, 8, 1, &limits).is_some());
    assert!(budget(1025, 8, 1, &limits).is_none());
    limits.max_buffer_size = 4095;
    assert!(budget(2, 8, 1, &limits).is_none());
    limits.max_buffer_size = u64::MAX;
    limits.max_storage_buffer_binding_size = u64::MAX;
    for side in [4, 8] {
        let last = u32::MAX / (side * side * 4);
        assert!(budget(last + 1, side, last, &limits).is_some());
        assert!(budget(last + 2, side, last + 1, &limits).is_none());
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
    limits.max_compute_workgroup_size_z = 3;
    assert_eq!(directory(&mut layout, 4, &limits), None);
    limits.max_compute_workgroup_size_z = 4;
    limits.max_compute_workgroups_per_dimension = 1;
    assert_eq!(directory(&mut layout, 8, &limits), None);
}
