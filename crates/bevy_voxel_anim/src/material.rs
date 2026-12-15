//! CPU representation of the billboard shader's bind group and vertex inputs.
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

use super::components::{SkeletonData, SkinnedMeshInstance};
use super::mesh::ATTRIBUTE_VOXEL_PACKED_POINT_INDEX_AND_CORNER;
use bevy_rwr_assets::MAX_BONES;

/// Global diagnostic overrides shared by the main and outline passes.
#[derive(Resource, Default)]
pub struct VoxelRenderSettings {
    /// Use identity skin matrices to display the rest pose.
    pub bypass_skinning: bool,
    /// Replace model colors with the constraint palette.
    pub bone_colors: bool,
}

/// Binding 0 of `skinned_billboard.wesl`. Keep field order and types in sync.
#[derive(Clone, ShaderType)]
pub struct SkinnedUniforms {
    /// Transforms from model rest space into the current pose.
    pub bones: [Mat4; MAX_BONES],
    /// Linear RGBA used for the silhouette.
    pub outline_color: Vec4,
    /// Billboard width and height in world units.
    pub point_size: f32,
    /// Extra width on each side of an outline billboard.
    pub outline_offset: f32,
    /// One for the outline pass, zero for the main pass.
    pub outline_mode: u32,
    /// One to color by bone index, zero to use packed model colors.
    pub bone_color_mode: u32,
    /// Distance away from the camera in world units, applied only to outline depth.
    pub outline_depth_offset: f32,
}

impl SkinnedUniforms {
    pub(crate) fn billboard_width(&self) -> f32 {
        if self.outline_mode == 0 {
            self.point_size
        } else {
            self.point_size + 2. * self.outline_offset
        }
    }
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
            bones: [Mat4::IDENTITY; MAX_BONES],
            outline_color: Vec4::new(0., 0., 0., 1.0),
            point_size: 1.5,
            outline_offset: 0.2,
            outline_mode: 0,
            bone_color_mode: 0,
            // Clear adjacent voxel steps on slopes while retaining deeper limb contours.
            outline_depth_offset: 2.5,
        }
    }
}

/// Material for one pass of a character. Both passes share the same point buffer.
#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinnedBillboardMaterial {
    /// Per-character pose and per-pass settings.
    #[uniform(0)]
    pub uniforms: SkinnedUniforms,
    /// Read-only storage containing one record per voxel.
    #[storage(1, read_only)]
    pub points: Handle<ShaderBuffer>,
}

impl Material for SkinnedBillboardMaterial {
    fn vertex_shader() -> ShaderRef {
        let path = bevy::asset::embedded_path!("skinned_billboard.wesl");
        ShaderRef::Path(bevy::asset::AssetPath::from(path).with_source("embedded"))
    }

    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            ATTRIBUTE_VOXEL_PACKED_POINT_INDEX_AND_CORNER.at_shader_location(1),
        ])?;
        descriptor.vertex.buffers = vec![vertex_layout];
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

pub(super) fn update_skinned_materials(
    settings: Res<VoxelRenderSettings>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    skeletons: Query<&SkeletonData>,
    meshes: Query<(
        &SkinnedMeshInstance,
        &MeshMaterial3d<SkinnedBillboardMaterial>,
    )>,
) {
    for (instance, material_handle) in &meshes {
        let Ok(skeleton) = skeletons.get(instance.skeleton) else {
            continue;
        };
        let Some(mut material) = materials.get_mut(&material_handle.0) else {
            continue;
        };
        let bones = if settings.bypass_skinning {
            &[Mat4::IDENTITY; MAX_BONES]
        } else {
            &skeleton.skin_matrices
        };
        // Bevy marks AssetMut as modified on mutable dereference. Compare
        // first, since evaluating a paused skeleton can produce the same pose.
        if material.uniforms.bones != *bones {
            material.uniforms.bones = *bones;
        }
        let color_mode = u32::from(settings.bone_colors);
        if material.uniforms.bone_color_mode != color_mode {
            material.uniforms.bone_color_mode = color_mode;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::encase;

    #[test]
    fn outline_bias_uses_the_last_uniform_word_before_alignment_padding() {
        let uniforms = SkinnedUniforms::default();
        let expected: f32 = 2.5;
        let mut buffer = encase::UniformBuffer::new(Vec::<u8>::new());
        buffer.write(&uniforms).unwrap();
        let bytes = buffer.into_inner();
        let offset = MAX_BONES * 64 + 16 + 4 * 4;
        assert_eq!(bytes.len(), offset + 16);
        assert_eq!(bytes[offset..offset + 4], expected.to_le_bytes());
        let shader = include_str!("skinned_billboard.wesl");
        assert!(shader.contains("outline_depth_offset: f32,"));
    }

    // Reference calculation for the shader's clip-space depth replacement.
    #[test]
    fn outline_depth_preserves_screen_coordinates_and_clip_planes() {
        use bevy::camera::CameraProjection;
        let projection = PerspectiveProjection {
            near: 0.1,
            ..default()
        }
        .get_clip_from_view();
        let project = |distance: f32| projection * Vec4::new(0.3, -0.4, -distance, 1.);
        let outline = |distance: f32| {
            let mut clip = project(distance);
            let biased = project(distance + 2.5);
            if clip.w > 0. && clip.z >= 0. && clip.z <= clip.w && biased.w > 0. {
                clip.z = (biased.z / biased.w * clip.w).clamp(0., clip.z);
            }
            clip
        };
        for distance in [-2., 0., 0.05] {
            assert_eq!(outline(distance), project(distance));
        }
        for distance in [0.1, 5., 100., 7000.] {
            let body = project(distance);
            let edge = outline(distance);
            assert_eq!(body.xyw(), edge.xyw());
            assert!(edge.z >= 0. && edge.z < body.z);
            // A neighbouring surface hides the outline, a deeper overlap reveals it.
            let adjacent = project(distance + 2.);
            assert!(edge.z / edge.w < adjacent.z / adjacent.w);
            let behind = project(distance + 3.);
            assert!(edge.z / edge.w > behind.z / behind.w);
        }
    }
}
