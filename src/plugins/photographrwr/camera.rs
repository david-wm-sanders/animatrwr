//! Perspective framing for camera-facing voxel billboards.
use bevy::prelude::*;

pub(super) fn orientation(yaw: f32, pitch: f32, roll: f32) -> Quat {
    // Local +Z points back towards the camera. Rotate around local X and Z
    // so overhead views never need a look-at up vector.
    let radians = |degrees: f32| (degrees % 360.).to_radians();
    (Quat::from_rotation_y(radians(yaw))
        * Quat::from_rotation_x(-radians(pitch))
        * Quat::from_rotation_z(-radians(roll)))
    .normalize()
}

pub(super) fn fit(
    corners: &[Vec3],
    half_width: f32,
    outline_depth_bias: f32,
    rotation: Quat,
    size: UVec2,
    vertical_fov_degrees: f32,
    padding_percent: f32,
) -> Result<(Transform, PerspectiveProjection), &'static str> {
    let aspect = size.x as f32 / size.y as f32;
    let fov = vertical_fov_degrees.to_radians();
    let vertical = (fov * 0.5).tan() * (1. - padding_percent / 50.);
    let limits = Vec2::new(vertical * aspect, vertical);
    if !limits.is_finite() || limits.min_element() <= 0. {
        return Err("Invalid perspective limits for image dimensions, FOV or padding");
    }
    if corners.is_empty()
        || !half_width.is_finite()
        || half_width <= 0.
        || !outline_depth_bias.is_finite()
    {
        return Err("Expected voxel bounds and finite billboard dimensions");
    }

    let to_view = rotation.inverse();
    let mut min = Vec3::INFINITY;
    let mut max = Vec3::NEG_INFINITY;
    for &corner in corners {
        let point = to_view * corner;
        if !point.is_finite() {
            return Err("Non-finite camera-space voxel bounds");
        }
        min = min.min(point);
        max = max.max(point);
    }
    let centre = min * 0.5 + max * 0.5;
    let mut distance = 0_f32;
    for &corner in corners {
        let relative = to_view * corner - centre;
        // The shader expands each centre in the image plane only. The depth
        // bias affects clipping but never changes the projected silhouette.
        let clearance = (relative.truncate().abs() + half_width) / limits;
        distance = distance.max(relative.z + clearance.max_element());
    }
    let margin = 32. * f32::EPSILON * distance.max(centre.abs().max_element());
    let eye = centre + Vec3::Z * (distance + margin);
    let transform = Transform::from_translation(rotation * eye).with_rotation(rotation);
    let near = (eye.z - max.z) * 0.5;
    let far = eye.z - min.z + outline_depth_bias.max(0.) + margin;
    if !transform.translation.is_finite() || !far.is_finite() || !(near > 0. && near < far) {
        return Err("Cannot represent fitted camera position or clipping planes");
    }
    Ok((
        transform,
        PerspectiveProjection {
            fov,
            aspect_ratio: aspect,
            near,
            far,
            ..default()
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;

    #[test]
    fn orbit_axes_and_clockwise_roll() {
        for (angles, axis, expected) in [
            ((0., 0., 0.), Vec3::Z, Vec3::Z),
            ((90., 0., 0.), Vec3::Z, Vec3::X),
            ((0., 90., 0.), Vec3::Z, Vec3::Y),
            ((0., -90., 0.), Vec3::Z, Vec3::NEG_Y),
            ((0., 0., 90.), Vec3::X, Vec3::NEG_Y),
        ] {
            let (yaw, pitch, roll) = angles;
            assert!((orientation(yaw, pitch, roll) * axis).abs_diff_eq(expected, 1e-6));
        }
    }

    #[test]
    fn off_axis_limb_uses_its_own_depth_and_camera_aligned_midpoint() {
        let rotation = orientation(37., 20., -15.);
        let pose = [
            Vec3::new(-8., 0., -5.),
            Vec3::new(12., 4., -5.),
            Vec3::new(2., 2., 5.),
        ]
        .map(|p| rotation * p);
        let (camera, projection) =
            fit(&pose, 1., 3., rotation, UVec2::splat(512), 90., 0.).unwrap();
        // The rear points need 11 units of clearance at z=-5. The nearest
        // point needs one at z=5, so the eye belongs at z=6 in both cases.
        let eye = rotation.inverse() * camera.translation;
        assert!(eye.abs_diff_eq(Vec3::new(2., 2., 6.), 1e-4));
        assert!(projection.far > 14.);
    }

    #[test]
    fn outlined_poses_fit_tightly_at_every_aspect_and_angle() {
        let poses: &[&[Vec3]] = &[
            &[Vec3::new(3., 8., -2.)],
            &[Vec3::ZERO, Vec3::Y * 60.],
            &[Vec3::NEG_X * 32., Vec3::X * 32.],
            &[Vec3::NEG_Z * 40., Vec3::Z * 40.],
            &[
                Vec3::ZERO,
                Vec3::Y * 50.,
                Vec3::new(31., 39., 12.),
                Vec3::new(-7., 24., -5.),
            ],
        ];
        for size in [
            UVec2::splat(1024),
            UVec2::new(512, 1024),
            UVec2::new(1024, 512),
        ] {
            for angles in [
                (0., 0., 0.),
                (90., 0., 0.),
                (45., 15., 25.),
                (0., 90., 0.),
                (0., -90., 0.),
            ] {
                let rotation = orientation(angles.0, angles.1, angles.2);
                for &pose in poses {
                    let (camera, projection) =
                        fit(pose, 0.95, 2.5, rotation, size, 45., 10.).unwrap();
                    let view = camera.to_matrix().inverse();
                    let clip = projection.get_clip_from_view();
                    let mut outermost = 0_f32;
                    for &point in pose {
                        let centre = view.transform_point3(point);
                        assert!(-centre.z > projection.near && -centre.z + 2.5 < projection.far);
                        for x in [-0.95, 0.95] {
                            for y in [-0.95, 0.95] {
                                let ndc = clip.project_point3(centre + Vec3::new(x, y, 0.));
                                assert!((0.0..=1.0).contains(&ndc.z));
                                outermost = outermost.max(ndc.truncate().abs().max_element());
                            }
                        }
                    }
                    // 10% on each side leaves 80% of the NDC half-span.
                    assert!(
                        (0.799..=0.80001).contains(&outermost),
                        "{size:?} {angles:?} {pose:?}: {outermost}"
                    );
                }
            }
        }
    }
}
