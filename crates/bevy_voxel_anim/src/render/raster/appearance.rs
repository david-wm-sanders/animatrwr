//! Private Ultra experiment. The adapter supplies a linear tint and a height
//! band in posed local units. Only the winning point contributes opacity.
use super::{GpuCloudInstance, Issue};
use bevy::prelude::*;

#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) struct PointEffect {
    pub tint: Vec3,
    // Fully visible at and below x, invisible at and above y.
    pub band: Option<Vec2>,
}

impl Default for PointEffect {
    fn default() -> Self {
        Self {
            tint: Vec3::ONE,
            band: None,
        }
    }
}

impl PointEffect {
    pub(super) fn validate(self, row: &GpuCloudInstance, posed: bool) -> Result<(), Issue> {
        if !self.tint.is_finite()
            || self.tint.min_element() < 0.
            || self.tint.max_element() > 1.
            || self
                .band
                .is_some_and(|b| !b.is_finite() || b.x >= b.y || !(b.y - b.x).is_finite())
            || (!posed && row.packed_pose_palette_bias & super::super::FLAG_BONE_COLOR != 0)
        {
            return Err(Issue::Subject);
        }
        Ok(())
    }

    pub(super) fn tint_word(self) -> u32 {
        if self.tint == Vec3::ONE {
            return u32::MAX;
        }
        crate::point_buffer::pack_color(self.tint.extend(1.).to_array())
    }
}

pub(super) type StyledRow = (GpuCloudInstance, PointEffect);

#[test]
fn validate_effect_inputs() {
    let mut row = GpuCloudInstance::default();
    let effect = PointEffect::default();
    assert!(effect.validate(&row, false).is_ok());
    for band in [
        Vec2::ONE,
        Vec2::new(1., 0.),
        Vec2::NAN,
        Vec2::new(-f32::MAX, f32::MAX),
    ] {
        assert_eq!(
            PointEffect {
                band: Some(band),
                ..effect
            }
            .validate(&row, true),
            Err(Issue::Subject)
        );
    }
    assert_eq!(
        PointEffect {
            tint: Vec3::NAN,
            ..effect
        }
        .validate(&row, true),
        Err(Issue::Subject)
    );
    row.packed_pose_palette_bias = super::super::FLAG_BONE_COLOR;
    assert_eq!(effect.validate(&row, false), Err(Issue::Subject));
    assert!(effect.validate(&row, true).is_ok());
}
