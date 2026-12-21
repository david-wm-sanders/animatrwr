//! Plan 35, 3E.5D. One supervised 4K view at a time. Fixed trials
//! calibrate before timing. Moving views use separate pool and recovery limits.
use super::*;

pub(super) const SIZE_4K: UVec2 = UVec2::new(3840, 2160);
const MIB: u64 = 1024 * 1024;
pub(super) const FIXED_LIMIT: u64 = 512 * MIB;

pub(super) fn allowed(scene: &str, mode: &str, pilot: bool) -> bool {
    let selected = match scene {
        "far" | "single" | "close" => "region",
        "partial" | "full" => "masked",
        _ => return false,
    };
    if pilot {
        return scene == "full" && mode == selected;
    }
    mode == selected || matches!(mode, "medium" | "high" | "full" | "scissor" | "split")
}

// Check before replacing the camera target. Size the dispatch for every
// candidate tile even if most of them turn out to be empty.
fn fits(limits: &WgpuLimits, listed: bool) -> bool {
    let size = SIZE_4K;
    let groups = if listed {
        size.x.div_ceil(16) * size.y.div_ceil(16)
    } else {
        size.x.div_ceil(8)
    };
    limits.max_texture_dimension_2d >= size.x
        && limits.max_compute_workgroups_per_dimension >= groups
        && limits.max_compute_workgroup_size_x >= 8
        && limits.max_compute_workgroup_size_y >= 8
        && limits.max_compute_workgroup_size_z >= 4
        && limits.max_compute_invocations_per_workgroup >= 256
        && OutputLayout::Packed.bytes(size, limits).is_some()
}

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
        fits(&limits, listed),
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

#[test]
fn restrict_uhd_to_selected_paths_and_check_exact_limits() {
    assert!(allowed("full", "masked", true));
    assert!(!allowed("partial", "masked", true));
    assert!(!allowed("full", "region", false));
    assert!(!allowed("single", "masked", false));
    assert!(allowed("close", "region", false));
    assert!(allowed("partial", "masked", false));
    let mut limits = WgpuLimits {
        max_texture_dimension_2d: 3840,
        max_compute_workgroups_per_dimension: 32_400,
        max_storage_buffer_binding_size: 265_420_800,
        max_buffer_size: 265_420_800,
        ..default()
    };
    assert!(fits(&limits, true));
    limits.max_compute_workgroups_per_dimension -= 1;
    assert!(!fits(&limits, true));
    assert!(fits(&limits, false));
    limits.max_storage_buffer_binding_size -= 1;
    assert!(!fits(&limits, false));
}
