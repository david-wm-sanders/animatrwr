//! Per-character settings for the shared index buffer renderer.
use bevy::prelude::*;
use half::f16;

use super::{BillboardError, components::SkinnedBillboard};

/// Optional global styling applied to live draws without mutating their uniforms.
/// Frozen snapshots retain the effective Classic styling from capture time.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct VoxelOutlineSettings {
    /// Hide ink without changing the active renderer.
    pub enabled: bool,
    /// Linear RGB for default black ink. Preserve local tints and alpha effects.
    pub colour: Vec3,
    /// Scale Classic's extra width and Standard's projected width before clamping.
    pub thickness: f32,
    /// Minimum Standard exterior radius in pixels (1 to 2).
    pub minimum_width: f32,
    /// Maximum Standard exterior radius in pixels (2 to 4).
    pub maximum_width: f32,
}

impl Default for VoxelOutlineSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            colour: Vec3::ZERO,
            thickness: 1.,
            minimum_width: 1.,
            maximum_width: 4.,
        }
    }
}

impl VoxelOutlineSettings {
    pub(crate) fn apply(self, mut local: SkinnedUniforms) -> SkinnedUniforms {
        if self.enabled {
            if local.outline_color.truncate() == Vec3::ZERO {
                local.outline_color = self.colour.extend(local.outline_color.w);
            }
            local.outline_offset *= self.thickness;
        } else {
            local.outline_color = Vec4::ZERO;
            local.outline_offset = 0.;
        }
        local
    }

    pub(crate) fn width(self, projected: f32) -> f32 {
        let min = self.minimum_width.clamp(1., 2.);
        let max = self.maximum_width.clamp(2., 4.);
        (0.25 * projected * self.thickness).max(min).min(max)
    }
}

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

    #[test]
    fn global_ink_scales_only_outline_width_and_preserves_local_effects() {
        let default_ink = SkinnedUniforms::default();
        assert_eq!(
            VoxelOutlineSettings::default().apply(default_ink),
            default_ink
        );
        let mut settings = VoxelOutlineSettings {
            colour: Vec3::Y,
            thickness: 2.,
            minimum_width: 1.5,
            maximum_width: 3.,
            ..default()
        };
        let styled = settings.apply(default_ink);
        assert_eq!(styled.outline_color, Vec3::Y.extend(1.));
        assert_eq!(styled.outline_offset.to_bits(), 0.4f32.to_bits());
        assert_eq!(
            styled.point_size.to_bits(),
            default_ink.point_size.to_bits()
        );
        assert_eq!(
            styled.outline_depth_offset.to_bits(),
            default_ink.outline_depth_offset.to_bits()
        );
        for (projected, expected) in [(1., 1.5f32), (5., 2.5), (12., 3.)] {
            assert_eq!(settings.width(projected).to_bits(), expected.to_bits());
        }
        let local = SkinnedUniforms {
            outline_color: Vec4::new(1., 0., 0., 0.5),
            ..default_ink
        };
        assert_eq!(settings.apply(local).outline_color, local.outline_color);
        settings.enabled = false;
        assert_eq!(settings.apply(local).outline_color, Vec4::ZERO);
        assert_eq!(
            settings
                .apply(local)
                .dimensions()
                .unwrap()
                .max_width()
                .to_bits(),
            local.point_size.to_bits()
        );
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
