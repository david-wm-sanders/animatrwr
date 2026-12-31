//! Stable camera proximity from the bind skeleton, independent of animation.
use bevy::prelude::*;
use bevy_rwr_assets::VoxelModelAsset;

/// Optional world distances for a camera with [`VoxelCameraFade`](crate::VoxelCameraFade).
/// Without this component the default transition is 15 to 30 world units.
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
}

impl CameraCapsule {
    pub(crate) const HIDDEN: f32 = 15.;
    pub(crate) const OPAQUE: f32 = 30.;
    #[cfg(test)]
    pub(crate) const MIDPOINT: f32 = f32::midpoint(Self::HIDDEN, Self::OPAQUE);

    pub(crate) fn from_model(model: &VoxelModelAsset) -> Self {
        let mut joints = model.rest_particle_positions.iter().copied();
        let first = joints.next().unwrap_or(model.rest_pose_center);
        let (lo, hi) = joints.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let centre = lo.midpoint(hi);
        // Stop four units inside the bind extremities. Short rigs collapse
        // to one centre, without exchanging the two endpoints.
        let axis = Vec3::Y * ((hi.y - lo.y) * 0.5 - 4.).max(0.);
        Self {
            start: centre - axis,
            end: centre + axis,
        }
    }

    pub(crate) fn axis(self, world: &GlobalTransform) -> [Vec3; 2] {
        [
            world.transform_point(self.start),
            world.transform_point(self.end),
        ]
    }

    pub(crate) fn distance(self, world: &GlobalTransform, camera: Vec3) -> f32 {
        let [start, end] = self.axis(world);
        let segment = end - start;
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
        let sphere = CameraCapsule {
            start: Vec3::ZERO,
            end: Vec3::ZERO,
        };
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
