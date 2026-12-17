//! Immutable point records in model-local order.
use bevy::prelude::*;
use bevy_rwr_assets::{VoxelPoint, VoxelPosition};

// Binding 1 has an 8-byte stride. Coordinates use nine bits each and the
// remaining five bits of the first word select a validated stick.
const _: () = assert!(bevy_rwr_assets::MAX_BONES <= 1 << 5);
const _: () = assert!(VoxelPosition::MIN == -256 && VoxelPosition::MAX == 255);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct VoxelGpuPoint {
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
pub(super) fn pack_color(rgba: [f32; 4]) -> u32 {
    u32::from_le_bytes(rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8))
}

pub(super) fn pack_points(points: &[VoxelPoint]) -> Box<[VoxelGpuPoint]> {
    points
        .iter()
        .map(|point| {
            let [x, y, z] = (point.position.as_ivec3() - IVec3::splat(VoxelPosition::MIN))
                .as_uvec3()
                .to_array();
            VoxelGpuPoint {
                position_and_bone: x | y << 9 | z << 18 | point.bone_index << 27,
                packed_color: pack_color(point.color.to_f32_array()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_rgba_rounds_and_clamps_each_channel() {
        for (color, bytes) in [
            ([0., 0., 0., 1.], [0, 0, 0, 255]),
            ([1., 0., 1., 0.], [255, 0, 255, 0]),
            ([0.0019, 0.25, 0.5, 0.75], [0, 64, 128, 191]),
            ([-0.25, 2., 0.1, 1.25], [0, 255, 26, 255]),
        ] {
            assert_eq!(pack_color(color).to_le_bytes(), bytes);
        }
    }

    #[test]
    fn storage_records_match_shader_stride_and_color_order() {
        let points: Vec<_> = (-256..=255)
            .map(|x| VoxelPoint {
                position: VoxelPosition::new(x, -1 - x, x ^ 127).unwrap(),
                color: LinearRgba::new(1., 0., 0.5, 0.25),
                bone_index: if x < 0 { 0 } else { 16 },
            })
            .collect();
        let packed = pack_points(&points);
        let data: &[u8] = bytemuck::cast_slice(&packed);
        assert_eq!(size_of::<VoxelGpuPoint>(), 8);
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
