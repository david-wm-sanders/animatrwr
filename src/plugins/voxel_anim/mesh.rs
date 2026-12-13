//! Indexed billboard geometry and the point records addressed by the vertex shader.
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshVertexAttribute};
use bevy::prelude::*;
use bevy::render::render_resource::{PrimitiveTopology, VertexFormat};
use bevy::render::storage::ShaderBuffer;
use crate::components::VoxelPoint;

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
    ShaderBuffer::from(gpu_points)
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
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(ATTRIBUTE_VOXEL_POINT_INDEX, point_indices);
    mesh.insert_attribute(ATTRIBUTE_VOXEL_QUAD_CORNER, quad_corners);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
