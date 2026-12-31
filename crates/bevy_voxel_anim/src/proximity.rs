//! Stable camera proximity from the bind skeleton, independent of animation.
use bevy::prelude::*;
use bevy_rwr_assets::VoxelModelAsset;

/// Fixed world distances for a camera with [`VoxelCameraFade`](crate::VoxelCameraFade).
/// Omit this component for automatic per-model distances. Inserting `default()`
/// explicitly fixes all characters at 15 to 30 world units.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct VoxelCameraFadeRange {
    hidden: f32,
    opaque: f32,
}

impl Default for VoxelCameraFadeRange {
    fn default() -> Self {
        Self {
            hidden: CameraCapsule::HIDDEN,
            opaque: CameraCapsule::OPAQUE,
        }
    }
}

impl VoxelCameraFadeRange {
    fn automatic(forward_reach: f32) -> Self {
        let base = Self::default();
        let margin = (forward_reach - base.hidden).clamp(0., 5.);
        Self {
            hidden: base.hidden + margin,
            opaque: base.opaque + 2. * margin,
        }
    }

    /// Returns `None` unless both distances are finite and 0 ≤ hidden < opaque.
    pub fn new(hidden: f32, opaque: f32) -> Option<Self> {
        (hidden >= 0. && hidden < opaque && opaque.is_finite()).then_some(Self { hidden, opaque })
    }

    /// Distances from the bind capsule axis at zero and full opacity.
    pub fn distances(self) -> [f32; 2] {
        [self.hidden, self.opaque]
    }

    pub(crate) fn opacity(self, distance: f32) -> f32 {
        let t = ((distance - self.hidden) / (self.opaque - self.hidden)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}

#[derive(Component, Clone, Copy, Debug)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct CameraCapsule {
    start: Vec3,
    end: Vec3,
    automatic: VoxelCameraFadeRange,
}

impl CameraCapsule {
    pub(crate) const HIDDEN: f32 = 15.;
    pub(crate) const OPAQUE: f32 = 30.;
    #[cfg(test)]
    pub(crate) const MIDPOINT: f32 = f32::midpoint(Self::HIDDEN, Self::OPAQUE);

    pub(crate) fn from_model(model: &VoxelModelAsset, bounds: &crate::BoneBounds) -> Self {
        let mut joints = model.rest_particle_positions.iter().copied();
        let first = joints.next().unwrap_or(model.rest_pose_center);
        let (lo, hi) = joints.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let centre = lo.midpoint(hi);
        // Stop four units inside the bind extremities. Short rigs collapse
        // to one centre, without exchanging the two endpoints.
        let axis = Vec3::Y * ((hi.y - lo.y) * 0.5 - 4.).max(0.);
        // The unpadded bind boxes already bound every voxel centre. Read local
        // +Z only, so outstretched arms and animated poses cannot widen the fade.
        let forward = bounds.bind_boxes().iter().fold(0_f32, |reach, (_, b)| {
            reach.max(b.center.z + b.half_extents.z - centre.z)
        });
        Self {
            start: centre - axis,
            end: centre + axis,
            automatic: if model.rest_particle_positions.is_empty() {
                VoxelCameraFadeRange::default()
            } else {
                VoxelCameraFadeRange::automatic(forward)
            },
        }
    }

    pub(crate) fn range(
        self,
        world: &GlobalTransform,
        explicit: Option<&VoxelCameraFadeRange>,
    ) -> VoxelCameraFadeRange {
        if let Some(range) = explicit {
            return *range;
        }
        // The reach is in model units. Only apply a nonzero margin when
        // the transform preserves lengths, including after parent rotation.
        if self.automatic.hidden > Self::HIDDEN {
            let basis = world.affine().matrix3;
            if !(basis.transpose() * basis).abs_diff_eq(bevy::math::Mat3A::IDENTITY, 1e-5) {
                return VoxelCameraFadeRange::default();
            }
        }
        self.automatic
    }

    pub(crate) fn distance(self, world: &GlobalTransform, camera: Vec3) -> f32 {
        let start = world.transform_point(self.start);
        let segment = world.transform_point(self.end) - start;
        let delta = camera - start;
        let length = segment.length_squared();
        let t = if length > 0. {
            (delta.dot(segment) / length).clamp(0., 1.)
        } else {
            0.
        };
        (delta - t * segment).length()
    }

    #[cfg(test)]
    pub(crate) fn opacity(distance: f32) -> f32 {
        VoxelCameraFadeRange::default().opacity(distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_forward_reach_from_the_bind_axis_moves_the_limits() {
        let mut model = crate::plugin_tests::arm();
        model.rest_particle_positions = vec![Vec3::new(0., 0., 9.), Vec3::new(0., 40., 11.)];
        for (z, expected) in [
            (-90, [15., 30.]),
            (25, [15., 30.]),
            (26, [16., 32.]),
            (28, [18., 36.]),
            (30, [20., 40.]),
            (33, [20., 40.]),
        ] {
            model.points[0].position = bevy_rwr_assets::VoxelPosition::new(90, 0, z).unwrap();
            let bounds = crate::BoneBounds::new(&model.points);
            let capsule = CameraCapsule::from_model(&model, &bounds);
            assert_eq!(capsule.automatic.distances(), expected);
        }
        let bounds = crate::BoneBounds::new(&model.points);
        model.rest_particle_positions.clear();
        assert_eq!(
            CameraCapsule::from_model(&model, &bounds).automatic,
            VoxelCameraFadeRange::default()
        );
    }

    #[test]
    fn fixed_camera_ranges_override_reach_and_scaled_models_keep_the_baseline() {
        let capsule = CameraCapsule {
            automatic: VoxelCameraFadeRange::automatic(22.5),
            ..default()
        };
        let rotated = GlobalTransform::from_rotation(Quat::from_rotation_y(1.2));
        let scaled = GlobalTransform::from_scale(Vec3::new(1., 2., 1.));
        assert_eq!(capsule.range(&rotated, None).distances(), [20., 40.]);
        assert_eq!(capsule.range(&scaled, None).distances(), [15., 30.]);
        for fixed in [
            VoxelCameraFadeRange::default(),
            VoxelCameraFadeRange::new(10., 24.).unwrap(),
        ] {
            assert_eq!(capsule.range(&rotated, Some(&fixed)), fixed);
            assert_eq!(capsule.range(&scaled, Some(&fixed)), fixed);
        }
    }

    #[test]
    fn camera_range_rejects_invalid_distances_and_preserves_smoothstep() {
        for (lo, hi) in [
            (-1., 2.),
            (3., 3.),
            (3., 2.),
            (f32::NAN, 1.),
            (0., f32::INFINITY),
        ] {
            assert!(VoxelCameraFadeRange::new(lo, hi).is_none());
        }
        let range = VoxelCameraFadeRange::new(0., 16.).unwrap();
        assert_eq!(
            [0., 4., 8., 16., 30.].map(|d| range.opacity(d)),
            [0., 0.15625, 0.5, 1., 1.]
        );
    }

    #[test]
    fn proximity_is_clamped_to_the_transformed_segment() {
        let c = CameraCapsule {
            start: Vec3::Y * 4.,
            end: Vec3::Y * 40.,
            ..default()
        };
        let world = GlobalTransform::from(
            Transform::from_xyz(1., 2., 3.)
                .with_scale(Vec3::splat(2.))
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        );
        for (along, distance) in [(4., 8.), (11., 14.), (40., 20.)] {
            let p = world.transform_point(Vec3::Y * along) + Vec3::Z * distance;
            assert!((c.distance(&world, p) - distance).abs() < 1e-4);
        }
        for (y, d) in [(-4., 8.), (4., 0.), (30., 0.), (54., 14.)] {
            assert_eq!(c.distance(&GlobalTransform::IDENTITY, Vec3::Y * y), d);
        }
        let sphere = CameraCapsule::default();
        assert_eq!(
            sphere.distance(&GlobalTransform::IDENTITY, Vec3::new(3., 4., 0.)),
            5.
        );
        assert_eq!(
            [0., 15., 22.5, 30., 35.].map(CameraCapsule::opacity),
            [0., 0., 0.5, 1., 1.]
        );
    }
}
