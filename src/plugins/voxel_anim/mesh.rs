//! Indexed billboard geometry and the point records addressed by the vertex shader.
//!
//! Both assets are immutable. The cache keeps handles and computes bounds from
//! source voxels, so Bevy can release the CPU payloads after render extraction.
use crate::components::VoxelPoint;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshVertexAttribute};
use bevy::prelude::*;
use bevy::render::render_resource::{PrimitiveTopology, VertexFormat};
use bevy::render::storage::ShaderBuffer;

pub(super) const ATTRIBUTE_VOXEL_POINT_INDEX: MeshVertexAttribute =
    MeshVertexAttribute::new("Voxel_Point_Index", 8, VertexFormat::Uint32);
pub(super) const ATTRIBUTE_VOXEL_QUAD_CORNER: MeshVertexAttribute =
    MeshVertexAttribute::new("Voxel_Quad_Corner", 9, VertexFormat::Float32x2);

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

/// Raw payload for one copy of the vertices, indices and storage records.
pub(super) fn geometry_bytes(points: usize) -> usize {
    let vertex = size_of::<[f32; 3]>() + size_of::<u32>() + size_of::<[f32; 2]>();
    points * (4 * vertex + 6 * size_of::<u32>() + size_of::<VoxelGpuPoint>())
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
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u32);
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

/// Creates an indexed quad per point with explicit model-local point indices.
///
/// Positions are placeholders. The shader reads the actual centers from storage,
/// so the mesh alone cannot supply a useful bounding box.
pub fn build_voxel_billboard_mesh(points: &[VoxelPoint]) -> Mesh {
    let n = points.len();
    // Point indices and quad corners are explicit because vertex_index can
    // include a base-vertex offset when Bevy batches meshes into shared buffers.
    let positions = vec![[0.0_f32; 3]; n * 4];
    let mut point_indices = Vec::with_capacity(n * 4);
    let mut quad_corners = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    let corners = [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]];

    for i in 0..n {
        let base = (i * 4) as u32;
        point_indices.extend_from_slice(&[i as u32; 4]);
        quad_corners.extend_from_slice(&corners);
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(ATTRIBUTE_VOXEL_POINT_INDEX, point_indices);
    mesh.insert_attribute(ATTRIBUTE_VOXEL_QUAD_CORNER, quad_corners);
    mesh.insert_indices(Indices::U32(indices));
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
            crate::components::MAX_BONES
        )));
    }

    #[test]
    fn point_lookup_is_local_to_each_quad() {
        let mesh = build_voxel_billboard_mesh(&[point(), point()]);
        assert_eq!(mesh.count_vertices(), 8);
        assert_eq!(mesh.indices().unwrap().len(), 12);
        let Some(VertexAttributeValues::Uint32(ids)) = mesh.attribute(ATTRIBUTE_VOXEL_POINT_INDEX)
        else {
            panic!("missing point index")
        };
        assert_eq!(ids, &[0, 0, 0, 0, 1, 1, 1, 1]);
        let Some(VertexAttributeValues::Float32x2(corners)) =
            mesh.attribute(ATTRIBUTE_VOXEL_QUAD_CORNER)
        else {
            panic!("missing corners")
        };
        assert_eq!(
            corners[..4],
            [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]]
        );
        assert_eq!(corners[..4], corners[4..]);
    }
}
