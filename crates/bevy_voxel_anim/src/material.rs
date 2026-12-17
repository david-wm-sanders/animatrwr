//! Per-pass settings and bindings for the shared index buffer renderer.
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use half::f16;

use super::components::SkinnedBillboard;

/// Global diagnostic overrides shared by the main and outline passes.
#[derive(Resource, Default)]
pub struct VoxelRenderSettings {
    /// Use identity skin matrices to display the rest pose.
    pub bypass_skinning: bool,
    /// Replace model colors with the constraint palette.
    pub bone_colors: bool,
}

/// Override [`VoxelRenderSettings::bone_colors`] on a live render child.
/// Remove this component to follow the global setting again.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoneColorOverride(pub bool);

/// Appearance of one main or outline draw. Frozen children retain a copy.
/// The renderer rounds the final width (in tenths of a world unit) and depth
/// bias (in world units) to binary16. Width saturates to the positive normal
/// range and bias to `0..=65_504`. A non-positive width or non-finite dimension
/// invalidates the draw.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SkinnedUniforms {
    /// Linear RGBA used for the silhouette. Extraction clamps each channel to
    /// the 0..=1 range and rounds it to the nearest 8-bit value.
    pub outline_color: Vec4,
    /// Billboard width and height in world units.
    pub point_size: f32,
    /// Extra width on each side of an outline billboard.
    pub outline_offset: f32,
    /// One for the outline pass, zero for the main pass.
    pub outline_mode: u32,
    /// Effective bone palette flag after [`crate::VoxelAnimSet::UploadMaterials`].
    /// Use [`BoneColorOverride`] to control this on a live child.
    pub bone_color_mode: u32,
    /// Distance away from the camera in world units, applied only to outline depth.
    pub outline_depth_offset: f32,
}

// Use the same rounded dimensions for extraction, culling and camera fitting.
pub(super) struct BillboardDimensions {
    width_tenths: f16,
    pub bias: f16,
}

impl BillboardDimensions {
    // Match the shader. Both default widths (15 and 19 tenths) pack exactly.
    pub fn width(&self) -> f32 {
        self.width_tenths.to_f32() * 0.1
    }

    pub fn packed(&self) -> u32 {
        u32::from(self.width_tenths.to_bits()) | (u32::from(self.bias.to_bits()) << 16)
    }
}

impl SkinnedUniforms {
    pub(super) fn dimensions(&self) -> Result<BillboardDimensions, &'static str> {
        let (width, bias) = if self.outline_mode == 0 {
            (self.point_size, 0.)
        } else {
            (
                self.point_size + 2. * self.outline_offset,
                self.outline_depth_offset,
            )
        };
        if !width.is_finite() || width <= 0. {
            return Err("Invalid billboard width");
        }
        if !bias.is_finite() {
            return Err("Non-finite outline depth offset");
        }
        Ok(BillboardDimensions {
            width_tenths: f16::from_f32(
                (width * 10.).clamp(f16::MIN_POSITIVE.to_f32(), f16::MAX.to_f32()),
            ),
            bias: f16::from_f32(bias.clamp(0., f16::MAX.to_f32())),
        })
    }
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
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

/// Shared read-only bindings for one point page and pose buffer pair.
/// Edit [`SkinnedUniforms`] on a render child to customise a single pass.
/// Mutating this asset affects every character sharing the pair.
#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinnedBillboardMaterial {
    /// Storage page only. The draw child owns the exact range through [`crate::BillboardBuffers`].
    #[storage(0, read_only)]
    pub points: Handle<ShaderBuffer>,
    /// One array of 17 skin matrices per slot, indexed by the render child's `MeshTag`.
    #[storage(1, read_only)]
    pub poses: Handle<ShaderBuffer>,
}

impl Material for SkinnedBillboardMaterial {
    // The shared index buffer renderer issues both draws in the opaque phase.
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn vertex_shader() -> ShaderRef {
        let path = bevy::asset::embedded_path!("skinned_billboard.wesl");
        ShaderRef::Path(bevy::asset::AssetPath::from(path).with_source("embedded"))
    }

    fn fragment_shader() -> ShaderRef {
        Self::vertex_shader()
    }
}

pub(super) fn update_bone_colors(
    settings: Res<VoxelRenderSettings>,
    mut draws: Query<(&mut SkinnedUniforms, Option<&BoneColorOverride>), With<SkinnedBillboard>>,
) {
    // Frozen draws have no SkinnedBillboard and keep the captured effective mode.
    for (mut appearance, local) in &mut draws {
        let mode = u32::from(local.map_or(settings.bone_colors, |value| value.0));
        if appearance.bone_color_mode != mode {
            appearance.bone_color_mode = mode;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_index_buffer_draws_skip_stock_mesh_passes() {
        assert!(!SkinnedBillboardMaterial::enable_prepass());
        assert!(!SkinnedBillboardMaterial::enable_shadows());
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
