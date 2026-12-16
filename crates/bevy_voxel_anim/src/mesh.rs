//! Indexed billboard geometry and the point records addressed by the vertex shader.
//!
//! Both assets are immutable. The cache keeps handles and computes bounds from
//! source voxels, so Bevy can release the CPU payloads after render extraction.
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshVertexAttribute};
use bevy::prelude::*;
use bevy::render::render_resource::{PrimitiveTopology, VertexFormat};
use bevy::render::storage::ShaderBuffer;
use bevy_rwr_assets::VoxelPoint;

pub(super) const ATTRIBUTE_VOXEL_PACKED_POINT_INDEX_AND_CORNER: MeshVertexAttribute =
    MeshVertexAttribute::new(
        "Voxel_Packed_Point_Index_And_Corner",
        8,
        VertexFormat::Uint32,
    );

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

fn fits_u16_indices(points: usize) -> bool {
    // Each quad uses four vertices, and triangle lists can use index 65,535.
    points <= (usize::from(u16::MAX) + 1) / 4
}

pub(super) fn point_buffer_bytes(points: usize) -> usize {
    points * size_of::<VoxelGpuPoint>()
}

/// Raw payload for one copy of the vertices, indices and storage records.
pub(super) fn geometry_bytes(points: usize) -> usize {
    let vertex = size_of::<u32>();
    let index = if fits_u16_indices(points) {
        size_of::<u16>()
    } else {
        size_of::<u32>()
    };
    points * (4 * vertex + 6 * index) + point_buffer_bytes(points)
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

// Two low bits select the corner, leaving 30 bits for each model-local point index.
#[expect(
    clippy::cast_possible_truncation,
    reason = "The packed index limit is checked before narrowing"
)]
fn packed_point_count(count: usize) -> u32 {
    assert!(
        count <= 1 << 30,
        "Too many points for 30-bit billboard indices"
    );
    count as u32
}

/// Creates an indexed quad per point with a packed model-local point index and corner.
///
/// The only vertex attribute is a packed `u32`. The shader reads centres from
/// storage, so the mesh has no position attribute. The plugin supplies animated
/// bounds from the original points.
///
/// # Panics
/// Panics if the model exceeds the packed index limit of 2³⁰ points.
pub fn build_voxel_billboard_mesh(points: &[VoxelPoint]) -> Mesh {
    let n = points.len();
    let point_count = packed_point_count(n);
    // Point indices and quad corners are explicit because vertex_index can
    // include a base-vertex offset when Bevy batches meshes into shared buffers.
    let mut packed_point_index_and_corners = Vec::with_capacity(n * 4);

    for point_index in 0..point_count {
        // The low two bits encode the corner in the same order as the mesh vertices.
        let base = point_index << 2;
        packed_point_index_and_corners.extend_from_slice(&[base, base | 1, base | 2, base | 3]);
    }

    let indices = (0..point_count).flat_map(|point_index| {
        let base = point_index << 2;
        [base, base + 1, base + 2, base + 2, base + 1, base + 3]
    });
    let indices = if fits_u16_indices(n) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "At most 16,384 quads, so the largest vertex index is 65,535"
        )]
        let narrow = indices.map(|index| index as u16).collect();
        Indices::U16(narrow)
    } else {
        Indices::U32(indices.collect())
    };

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(
        ATTRIBUTE_VOXEL_PACKED_POINT_INDEX_AND_CORNER,
        packed_point_index_and_corners,
    );
    mesh.insert_indices(indices);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{mesh::VertexAttributeValues, render::storage::ShaderBufferData};

    fn point() -> VoxelPoint {
        VoxelPoint {
            position: Vec3::new(2., 3., 4.),
            color: LinearRgba::new(1., 0., 0.5, 1.),
            bone_index: 16,
        }
    }

    #[test]
    fn last_packed_corner_uses_all_32_bits() {
        let count = packed_point_count(1 << 30);
        assert_eq!(((count - 1) << 2) | 3, u32::MAX);
    }

    #[test]
    #[should_panic(expected = "Too many points for 30-bit billboard indices")]
    fn rejects_overflow_before_allocating_vertices() {
        packed_point_count((1 << 30) + 1);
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

    #[test]
    fn vertex_layout_matches_enabled_material_passes() {
        use crate::SkinnedBillboardMaterial;

        let mesh = build_voxel_billboard_mesh(&[point()]);
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_POSITION));
        assert!(!SkinnedBillboardMaterial::enable_prepass());
        assert!(!SkinnedBillboardMaterial::enable_shadows());
        assert_eq!(mesh.get_vertex_size(), 4);
        assert_eq!(
            mesh.create_packed_vertex_buffer_data(),
            bytemuck::cast_slice::<u32, u8>(&[0, 1, 2, 3])
        );
    }

    #[test]
    fn point_lookup_is_local_to_each_quad() {
        let mesh = build_voxel_billboard_mesh(&[point(), point()]);
        assert_eq!(mesh.count_vertices(), 8);
        let Some(Indices::U16(indices)) = mesh.indices() else {
            panic!("missing 16-bit indices");
        };
        assert_eq!(indices, &[0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7]);
        let Some(VertexAttributeValues::Uint32(packed_point_index_and_corners)) =
            mesh.attribute(ATTRIBUTE_VOXEL_PACKED_POINT_INDEX_AND_CORNER)
        else {
            panic!("missing packed point index and corner");
        };
        assert_eq!(packed_point_index_and_corners, &[0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(geometry_bytes(2), 120);
    }

    fn payload_bytes(mesh: &Mesh, points: usize) -> usize {
        mesh.get_vertex_buffer_size()
            + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len)
            + point_buffer_bytes(points)
    }

    #[test]
    fn index_width_changes_only_after_the_last_addressable_u16_quad() {
        let mut points = vec![point(); 16_384];
        let mesh = build_voxel_billboard_mesh(&points);
        let Some(Indices::U16(indices)) = mesh.indices() else {
            panic!("missing 16-bit indices at the cutoff");
        };
        assert_eq!(indices.len(), 16_384 * 6);
        assert_eq!(indices.last(), Some(&65_535));
        assert_eq!(
            geometry_bytes(points.len()),
            payload_bytes(&mesh, points.len())
        );

        points.push(point());
        let mesh = build_voxel_billboard_mesh(&points);
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("missing 32-bit indices above the cutoff");
        };
        assert_eq!(indices.len(), 16_385 * 6);
        assert_eq!(indices.last(), Some(&65_539));
        assert_eq!(
            geometry_bytes(points.len()),
            payload_bytes(&mesh, points.len())
        );
    }
}
