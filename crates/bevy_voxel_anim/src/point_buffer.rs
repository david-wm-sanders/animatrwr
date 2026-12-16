//! Immutable point records. Bevy can release the CPU copy after extraction.
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy_rwr_assets::VoxelPoint;

// Binding 1 has a 32-byte stride. Position occupies 16 bytes, followed by
// little-endian RGBA channels, the bone index and two padding words.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VoxelGpuPoint {
    position: [f32; 4],
    packed_color: u32,
    bone_index: u32,
    _padding: [u32; 2],
}

pub(super) fn point_buffer_bytes(points: usize) -> usize {
    points * size_of::<VoxelGpuPoint>()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Clamping and rounding quantise each channel to a byte"
)]
fn color_byte(channel: f32) -> u32 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u32
}

pub(super) fn build_voxel_point_buffer(points: &[VoxelPoint]) -> ShaderBuffer {
    let gpu_points: Vec<VoxelGpuPoint> = points
        .iter()
        .map(|point| {
            let color = [
                point.color.red,
                point.color.green,
                point.color.blue,
                point.color.alpha,
            ]
            .map(color_byte);
            let position = point.position.to_array();
            VoxelGpuPoint {
                position: [position[0], position[1], position[2], 1.0],
                packed_color: color[0] | color[1] << 8 | color[2] << 16 | color[3] << 24,
                bone_index: point.bone_index,
                _padding: [0; 2],
            }
        })
        .collect();
    ShaderBuffer::new(gpu_points, RenderAssetUsages::RENDER_WORLD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::storage::ShaderBufferData;

    fn point() -> VoxelPoint {
        VoxelPoint {
            position: Vec3::new(2., 3., 4.),
            color: LinearRgba::new(1., 0., 0.5, 1.),
            bone_index: 16,
        }
    }

    #[test]
    fn storage_records_match_shader_stride_and_color_order() {
        let buffer = build_voxel_point_buffer(&[point(), point()]);
        let ShaderBufferData::Initialized { data, buffer_size } = buffer.data else {
            panic!("no points")
        };
        assert_eq!(size_of::<VoxelGpuPoint>(), 32);
        assert_eq!(buffer_size, 64);
        let bytes = data.as_slice();
        assert_eq!(&bytes[16..20], &[255, 0, 128, 255]);
        assert_eq!(&bytes[20..24], &16u32.to_le_bytes());
        assert_eq!(&bytes[32..36], &2f32.to_le_bytes());
        let shader = include_str!("skinned_billboard.wesl");
        assert!(shader.contains(&format!(
            "const MAX_BONES: u32 = {}u;",
            bevy_rwr_assets::MAX_BONES
        )));
    }
}
