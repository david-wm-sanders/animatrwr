//! Plan 35, 3E.5D. One supervised 4K view at a time. Fixed trials
//! calibrate before timing. Moving views use separate pool and recovery limits.
use super::*;
use visibility::cases::uhd_fits;
pub(super) use visibility::cases::{SIZE_4K, uhd_allowed as allowed};

const MIB: u64 = 1024 * 1024;
pub(super) const FIXED_LIMIT: u64 = 512 * MIB;

pub(super) fn preflight(app: &App, listed: bool) {
    let world = app.sub_app(RenderApp).world();
    let limits = world.resource::<RenderDevice>().limits();
    eprintln!(
        "uhd_limits,{:?},texture={},buffer={},binding={},groups={},invocations={}",
        world.resource::<RenderAdapterInfo>().backend,
        limits.max_texture_dimension_2d,
        limits.max_buffer_size,
        limits.max_storage_buffer_binding_size,
        limits.max_compute_workgroups_per_dimension,
        limits.max_compute_invocations_per_workgroup
    );
    assert!(
        uhd_fits(&limits, listed),
        "unsupported 4K packed surface or dispatch"
    );
}

// Check the actual rectangles after extraction, before the first calibration
// allocation. Bound even a completely occupied sparse directory. The dense
// reference is checked independently of the production device's binding cap.
pub(super) fn check_layout(app: &App, side: u32, masked: bool) {
    let world = app.sub_app(RenderApp).world();
    let device = world.resource::<RenderDevice>();
    let route = world.resource::<Route>();
    let view = world.get::<ExtractedView>(route.view).unwrap();
    let mut layout = route.layout(app.world(), world, view);
    assert_eq!(layout.size, SIZE_4K);
    assert!(layout.bytes <= FIXED_LIMIT);
    assert!(layout.regions.len() <= 266);
    let limits = device.limits();
    let words = sparse::directory(&mut layout, side, &limits).unwrap();
    let max_bytes = u64::from(words - 1) * u64::from(side * side * 64) + u64::from(words) * 4;
    assert!(max_bytes <= FIXED_LIMIT, "4K fixed scratch budget exceeded");
    if masked {
        Scan::Masked16
            .directory(device, &layout)
            .expect("4K candidate list must fit");
    }
    eprintln!(
        "uhd_layout,dense={},sparse_ceiling={max_bytes}",
        layout.bytes
    );
}
