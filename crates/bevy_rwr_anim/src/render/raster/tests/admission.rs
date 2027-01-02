//! Size real camera reservations without creating a device or allocating GPU buffers.
use super::{
    Issue,
    layout::{Reservation, charge},
};
use bevy::{
    prelude::*,
    render::render_resource::{BufferId, WgpuLimits},
};

const POINTS: u32 = 1923;

fn pages() -> [(BufferId, u64); 2] {
    [
        (BufferId::new(), u64::from(POINTS) * 8),
        (BufferId::new(), size_of::<crate::poses::Pose>() as u64),
    ]
}

#[test]
fn limits_before_allocation() {
    let target = UVec2::new(640, 480);
    let rect = UVec4::new(0, 0, 640, 480);
    let winner = 640 * 480 * 32;
    let limits = WgpuLimits {
        max_texture_dimension_2d: 640,
        max_compute_workgroups_per_dimension: 80,
        max_storage_buffer_binding_size: winner,
        max_buffer_size: winner,
        ..default()
    };
    let estimate =
        |rect, hw: &WgpuLimits| Reservation::estimate(rect, target, &[POINTS], pages(), hw);
    estimate(rect, &limits).unwrap();
    let mut smaller = limits.clone();
    smaller.max_texture_dimension_2d -= 1;
    assert_eq!(estimate(rect, &smaller).unwrap_err(), Issue::Extent);
    let mut smaller = limits.clone();
    smaller.max_compute_workgroups_per_dimension -= 1;
    assert_eq!(estimate(rect, &smaller).unwrap_err(), Issue::Dispatch);
    let mut smaller = limits.clone();
    smaller.max_buffer_size -= 1;
    assert_eq!(estimate(rect, &smaller).unwrap_err(), Issue::Binding);
    let mut smaller = limits.clone();
    smaller.max_storage_buffer_binding_size -= 1;
    assert_eq!(estimate(rect, &smaller).unwrap_err(), Issue::Binding);
    for invalid in [UVec4::ZERO, UVec4::new(u32::MAX, 0, 640, 480)] {
        assert_eq!(estimate(invalid, &limits).unwrap_err(), Issue::Extent);
    }
}

#[test]
fn page_binding_and_view_budget_are_independent() {
    let rect = UVec4::new(0, 0, 1920, 1080);
    let limits = WgpuLimits::default();
    // A small draw still binds its entire pool page.
    let limit = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let estimate = |bytes| {
        let mut inputs = pages();
        inputs[0].1 = bytes;
        Reservation::estimate(rect, rect.zw(), &[POINTS], inputs, &limits)
    };
    let view = estimate(limit).unwrap();
    assert_eq!(estimate(limit + 1).unwrap_err(), Issue::Binding);
    let bytes = charge([view].into_iter(), u64::MAX).unwrap();
    assert_eq!(charge([view].into_iter(), bytes), Ok(bytes));
    assert_eq!(charge([view].into_iter(), bytes - 1), Err(Issue::Budget));
}

#[test]
fn resolution_ladder() {
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 1 << 30,
        max_buffer_size: 1 << 30,
        ..default()
    };
    let inputs = pages();
    let shared = inputs[0].1 + inputs[1].1;
    let mut previous = None;
    for (w, h) in [(320, 180), (1920, 1080), (2560, 1440), (3840, 2160)] {
        let size = UVec2::new(w, h);
        let estimate = |x, y, target| {
            Reservation::estimate(UVec4::new(x, y, w, h), target, &[POINTS], inputs, &limits)
                .unwrap()
        };
        let next = estimate(0, 0, size);
        let padded = estimate(16, 8, size + UVec2::new(64, 16));
        let cost = |view| charge([view].into_iter(), u64::MAX).unwrap();
        // Only the camera attachments grow with the backing texture. The
        // viewport scratch stays fixed and overlapping views share both pages.
        let extra = padded.target.element_product() - size.element_product();
        assert_eq!(cost(padded) - cost(next), u64::from(extra) * 68);
        for held in [Some(padded), previous].into_iter().flatten() {
            let peak = cost(held) + cost(next) - shared;
            let admit = |budget| charge([held, next].into_iter(), budget);
            assert_eq!(admit(peak), Ok(peak));
            assert_eq!(admit(peak - 1), Err(Issue::Budget));
        }
        previous = Some(next);
    }
}
