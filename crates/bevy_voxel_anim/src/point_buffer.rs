//! Immutable point records in model-local order.
use bevy::{prelude::*, render::render_resource::ShaderType};
use bevy_rwr_assets::{VoxelPoint, VoxelPosition};

// VoxelPoint8 is the GPU record (8 bytes per point). Coordinates use nine bits each and the
// remaining five bits of the first word select a validated stick.
const _: () = assert!(bevy_rwr_assets::MAX_BONES <= 1 << 5);
const _: () = assert!(VoxelPosition::MIN == -256 && VoxelPosition::MAX == 255);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
pub struct VoxelPoint8 {
    position_and_bone: u32,
    packed_color: u32,
}

pub(super) fn point_buffer_bytes(points: usize) -> usize {
    points * size_of::<VoxelPoint8>()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Clamping and rounding quantise each channel to a byte"
)]
pub(super) fn pack_color(rgba: [f32; 4]) -> u32 {
    u32::from_le_bytes(rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// Check source alpha during packing. Rounding a translucent point to 255
/// must not make the allocation eligible for opaque rasterisation.
pub(super) fn pack_allocation(points: &[VoxelPoint]) -> (Box<[VoxelPoint8]>, bool, u32) {
    let mut opaque = true;
    let mut required = 0;
    let records = points
        .iter()
        .map(|point| {
            opaque &= point.color.alpha >= 1.;
            required = required.max(point.bone_index.saturating_add(1));
            let [x, y, z] = (point.position.as_ivec3() - IVec3::splat(VoxelPosition::MIN))
                .as_uvec3()
                .to_array();
            VoxelPoint8 {
                position_and_bone: x | y << 9 | z << 18 | point.bone_index << 27,
                packed_color: pack_color(point.color.to_f32_array()),
            }
        })
        .collect();
    (records, opaque, required)
}

#[cfg(test)]
pub(super) fn pack_points(points: &[VoxelPoint]) -> Box<[VoxelPoint8]> {
    pack_allocation(points).0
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
        assert_eq!(size_of::<VoxelPoint8>(), 8);
        assert_eq!(align_of::<VoxelPoint8>(), 4);
        assert_eq!(std::mem::offset_of!(VoxelPoint8, position_and_bone), 0);
        assert_eq!(std::mem::offset_of!(VoxelPoint8, packed_color), 4);
        assert_eq!(VoxelPoint8::min_size().get(), 8);
        assert_eq!(<[VoxelPoint8; 2]>::min_size().get(), 16);
        assert_eq!(data.len(), points.len() * 8);
        for (point, record) in points.iter().zip(data.as_chunks::<8>().0) {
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
