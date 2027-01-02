use bevy::{
    prelude::*,
    render::{
        extract_component::ExtractComponent,
        render_resource::{
            DownlevelFlags, TextureFormat, TextureFormatFeatureFlags, TextureUsages, WgpuLimits,
        },
        renderer::{RenderAdapter, RenderDevice},
    },
};
const CENTRE_BYTES: u64 = size_of::<Vec4>() as u64;
/// Request hardware Standard contours on the indirect view or a direct photo camera.
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct VoxelStandardCamera;

impl VoxelStandardCamera {
    /// Maximum number of points in a single direct hardware Standard capture.
    pub fn capture_limit(adapter: &RenderAdapter, device: &RenderDevice) -> usize {
        adapter_limit(adapter, device).min(u32::from(u16::MAX) + 1) as usize
    }

    /// Check hardware attachment and filter limits before allocating a capture target.
    /// A successful check still requires a ready pipeline and valid subjects.
    pub fn supports_size(adapter: &RenderAdapter, device: &RenderDevice, size: UVec2) -> bool {
        supported(adapter, device, size)
    }
}

pub fn output_bytes(size: UVec2) -> u64 {
    u64::from(size.x.div_ceil(8)) * u64::from(size.y.div_ceil(8)) * 64 * 4 * 8
}
fn supported(adapter: &RenderAdapter, device: &RenderDevice, size: UVec2) -> bool {
    let limits = device.limits();
    size.min_element() > 0
        && size.max_element() <= limits.max_texture_dimension_2d
        && output_bytes(size)
            <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
        && limits.max_compute_invocations_per_workgroup >= 256
        && [TextureFormat::R32Uint, TextureFormat::Depth32Float]
            .iter()
            .all(|&format| {
                let features = adapter.get_texture_format_features(format);
                features
                    .flags
                    .contains(TextureFormatFeatureFlags::MULTISAMPLE_X4)
                    && features
                        .allowed_usages
                        .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING)
            })
}

pub fn centre_limit(limits: &WgpuLimits, compute: bool) -> u32 {
    // Vertex stage uses instances, points, centres, offsets and Bevy visibility.
    if !compute
        || limits.max_compute_workgroup_size_x < 128
        || limits.max_compute_invocations_per_workgroup < 128
        || limits.max_compute_workgroups_per_dimension == 0
        || limits.max_storage_buffers_per_shader_stage < 5
    {
        return 0;
    }
    let bytes = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size);
    u32::try_from(bytes / CENTRE_BYTES).unwrap_or(u32::MAX)
}

pub fn adapter_limit(adapter: &RenderAdapter, device: &RenderDevice) -> u32 {
    let limits = device.limits();
    let compute = adapter
        .get_downlevel_capabilities()
        .flags
        .contains(DownlevelFlags::COMPUTE_SHADERS);
    centre_limit(&limits, compute)
}
