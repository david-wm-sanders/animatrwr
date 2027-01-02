//! Stable camera proximity from the bind skeleton, independent of animation.
use bevy::prelude::*;
use bevy_rwr_assets::VoxelModelAsset;

pub use bevy_animated_pointclouds::{CameraCapsule, VoxelCameraFadeRange};
pub(crate) fn from_model(model: &VoxelModelAsset, bounds: &crate::BoneBounds) -> CameraCapsule {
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
    CameraCapsule {
        start: centre - axis,
        end: centre + axis,
        automatic: if model.rest_particle_positions.is_empty() {
            VoxelCameraFadeRange::default()
        } else {
            VoxelCameraFadeRange::automatic(forward)
        },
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
            let capsule = from_model(&model, &bounds);
            assert_eq!(capsule.automatic.distances(), expected);
        }
        let bounds = crate::BoneBounds::new(&model.points);
        model.rest_particle_positions.clear();
        assert_eq!(
            from_model(&model, &bounds).automatic,
            VoxelCameraFadeRange::default()
        );
    }
}
