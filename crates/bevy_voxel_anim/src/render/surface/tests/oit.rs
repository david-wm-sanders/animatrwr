//! Mixed transparency reference data, admission and readback checks.
pub(super) mod capacity;
pub(super) mod capture;
pub(super) mod export;
pub(super) mod live;
pub(super) mod tiles;
use super::visibility::{Layout, WinnerFormat, gather, pack_for, sparse};
use bevy::{prelude::*, render::render_resource::WgpuLimits};

pub(super) const SIDE: u32 = 8;
pub(super) const STACK_CLOUDS: usize = 32;

// Moving arms may occupy any pixel of these small views. Give each cloud
// a full rectangle, even when another cloud covers the same screen area.
pub(super) fn pack_moving_clouds(
    limits: &WgpuLimits,
    size: UVec2,
    clouds: usize,
) -> Option<Layout> {
    assert!(size.max_element() <= 512);
    pack_for(
        std::iter::repeat_n(URect::from_corners(UVec2::ZERO, size), clouds),
        size,
        limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size),
        WinnerFormat::DepthOwner,
    )
    .filter(|layout| layout.fits(limits))
}

#[test]
fn directory_keeps_the_last_cloud_separate_from_mesh_flags() {
    let limits = WgpuLimits::default();
    let size = UVec2::splat(256);
    let tiles = (size / SIDE).element_product();
    // The old mesh mask reserved bit 31. Each cloud now has its own tile
    // range, including the jobs on either side of that boundary.
    for count in [31, 32, 33] {
        let mut layout = pack_moving_clouds(&limits, size, count).unwrap();
        let words = sparse::directory(&mut layout, SIDE, &limits).unwrap();
        assert_eq!(words, 1 + u32::try_from(count).unwrap() * tiles);
        for (draw, rect) in layout.words.iter().enumerate() {
            assert_eq!(rect[7], 1 + u32::try_from(draw).unwrap() * tiles);
        }
        assert_eq!(layout.pages.len(), count);
    }
}

#[test]
fn moving_clouds_require_the_complete_winner_buffer() {
    // 32 full 256 × 256 clouds, four samples per pixel and 8 bytes per winner.
    const BYTES: u64 = 64 << 20;
    let mut limits = WgpuLimits {
        max_storage_buffer_binding_size: BYTES,
        max_buffer_size: BYTES,
        ..default()
    };
    let stack = |limits: &WgpuLimits| pack_moving_clouds(limits, UVec2::splat(256), STACK_CLOUDS);
    assert_eq!(stack(&limits).unwrap().bytes, BYTES);
    limits.max_storage_buffer_binding_size -= 1;
    assert!(stack(&limits).is_none());
    limits.max_storage_buffer_binding_size = BYTES;
    limits.max_buffer_size -= 1;
    assert!(stack(&limits).is_none());
}

#[test]
fn require_room_for_every_cloud_job() {
    let mut limits = WgpuLimits {
        max_storage_buffer_binding_size: 2048,
        max_buffer_size: 2048,
        ..default()
    };
    assert_eq!(size_of::<gather::Job>(), 64);
    assert!(gather::fits(&limits, 1, STACK_CLOUDS));
    limits.max_storage_buffer_binding_size -= 1;
    assert!(!gather::fits(&limits, 1, STACK_CLOUDS));
    limits.max_storage_buffer_binding_size += 1;
    limits.max_buffer_size -= 1;
    assert!(!gather::fits(&limits, 1, STACK_CLOUDS));
}
