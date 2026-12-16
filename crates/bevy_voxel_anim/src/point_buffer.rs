//! Immutable point records. Bevy can release the CPU copy after extraction.
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy_rwr_assets::{VoxelPoint, VoxelPosition};

// Binding 1 has an 8-byte stride. Coordinates use nine bits each and the
// remaining five bits of the first word select a validated stick.
const _: () = assert!(bevy_rwr_assets::MAX_BONES <= 1 << 5);
const _: () = assert!(VoxelPosition::MIN == -256 && VoxelPosition::MAX == 255);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VoxelGpuPoint {
    position_and_bone: u32,
    packed_color: u32,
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
            let [x, y, z] = (point.position.as_ivec3() - IVec3::splat(VoxelPosition::MIN))
                .as_uvec3()
                .to_array();
            VoxelGpuPoint {
                position_and_bone: x | y << 9 | z << 18 | point.bone_index << 27,
                packed_color: color[0] | color[1] << 8 | color[2] << 16 | color[3] << 24,
            }
        })
        .collect();
    ShaderBuffer::new(gpu_points, RenderAssetUsages::RENDER_WORLD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::storage::ShaderBufferData;

    #[test]
    fn storage_records_match_shader_stride_and_color_order() {
        let points: Vec<_> = (-256..=255)
            .map(|x| VoxelPoint {
                position: VoxelPosition::new(x, -1 - x, x ^ 127).unwrap(),
                color: LinearRgba::new(1., 0., 0.5, 0.25),
                bone_index: if x < 0 { 0 } else { 16 },
            })
            .collect();
        let buffer = build_voxel_point_buffer(&points);
        let ShaderBufferData::Initialized { data, buffer_size } = buffer.data else {
            panic!("no points")
        };
        assert_eq!(size_of::<VoxelGpuPoint>(), 8);
        assert_eq!(buffer_size, 512 * 8);
        assert_eq!(data.len(), points.len() * 8);
        for (point, record) in points.iter().zip(data.chunks_exact(8)) {
            let word = u32::from_le_bytes(record[..4].try_into().unwrap());
            let xyz =
                [0, 9, 18].map(|shift: u32| i32::try_from((word >> shift) & 511).unwrap() - 256);
            assert_eq!(xyz, point.position.as_ivec3().to_array());
            assert_eq!(word >> 27, point.bone_index);
            assert_eq!(&record[4..], &[255, 0, 128, 64]);
        }
        let shader = include_str!("skinned_billboard.wesl");
        assert!(shader.contains(&format!(
            "const MAX_BONES: u32 = {}u;",
            bevy_rwr_assets::MAX_BONES
        )));
    }
}
