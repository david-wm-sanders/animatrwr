//! Per-character settings for the shared index buffer renderer.
use bevy::prelude::*;

use super::components::SkinnedBillboard;

pub use bevy_animated_pointclouds::{SkinnedUniforms, VoxelOutlineSettings};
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
