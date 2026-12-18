//! Per-character settings for the shared index buffer renderer.
use bevy::prelude::*;
use half::f16;

use super::{BillboardError, components::SkinnedBillboard};

/// Global diagnostic overrides shared by the main and outline layers.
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

/// Appearance of both layers in a single draw. Frozen photographs retain a copy.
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
    /// Extra width per side. The outline width is `point_size + 2 * outline_offset`.
    pub outline_offset: f32,
    /// Effective bone palette flag after [`crate::VoxelAnimSet::UploadMaterials`].
    /// Use [`BoneColorOverride`] to control this on a live child.
    pub bone_color_mode: u32,
    /// Distance away from the camera in world units, applied only to outline depth.
    pub outline_depth_offset: f32,
}

// Use the same rounded dimensions for extraction, culling and camera fitting.
pub(super) struct BillboardDimensions {
    main_tenths: f16,
    outline_tenths: f16,
    pub bias: f16,
}

impl BillboardDimensions {
    // Match the shader. Both default widths (15 and 19 tenths) pack exactly.
    pub fn max_width(&self) -> f32 {
        self.main_tenths.to_f32().max(self.outline_tenths.to_f32()) * 0.1
    }

    pub fn packed_widths(&self) -> u32 {
        u32::from(self.main_tenths.to_bits()) | (u32::from(self.outline_tenths.to_bits()) << 16)
    }
}

impl SkinnedUniforms {
    pub(super) fn dimensions(&self) -> Result<BillboardDimensions, BillboardError> {
        fn tenths(width: f32) -> Result<f16, BillboardError> {
            if !width.is_finite() || width <= 0. {
                return Err(BillboardError::InvalidWidth(width));
            }
            Ok(f16::from_f32(
                (width * 10.).clamp(f16::MIN_POSITIVE.to_f32(), f16::MAX.to_f32()),
            ))
        }
        let bias = self.outline_depth_offset;
        if !bias.is_finite() {
            return Err(BillboardError::InvalidDepthOffset(bias));
        }
        Ok(BillboardDimensions {
            main_tenths: tenths(self.point_size)?,
            outline_tenths: tenths(self.point_size + 2. * self.outline_offset)?,
            // Canonicalise negative zero too. Only the 15 magnitude bits are stored.
            bias: if bias > 0. {
                f16::from_f32(bias.min(f16::MAX.to_f32()))
            } else {
                f16::ZERO
            },
        })
    }
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
            outline_color: Vec4::new(0., 0., 0., 1.0),
            point_size: 1.5,
            outline_offset: 0.2,
            bone_color_mode: 0,
            // Clear adjacent voxel steps on slopes while retaining deeper limb contours.
            outline_depth_offset: 2.5,
        }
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
