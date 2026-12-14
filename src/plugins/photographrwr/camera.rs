//! Perspective framing for camera-facing voxel billboards.
use bevy::{camera::CameraProjection, prelude::*};

pub(super) fn orientation(yaw: f32, pitch: f32, roll: f32) -> Quat {
    // Local +Z points back towards the camera. Rotate around local X and Z
    // so overhead views never need a look-at up vector.
    let radians = |degrees: f32| (degrees % 360.).to_radians();
    (Quat::from_rotation_y(radians(yaw))
        * Quat::from_rotation_x(-radians(pitch))
        * Quat::from_rotation_z(-radians(roll)))
    .normalize()
}

#[derive(Clone, Copy)]
pub(super) struct Framing {
    rotation: Quat,
    size: UVec2,
    fov: f32,
    padding: f32,
    target: Option<Vec3>,
    distance: Option<f32>,
    zoom: f32,
}

impl From<&super::PhotoRequest> for Framing {
    fn from(request: &super::PhotoRequest) -> Self {
        Self {
            rotation: orientation(request.yaw, request.pitch, request.roll),
            size: UVec2::new(request.width, request.height),
            fov: request.fov,
            padding: request.padding,
            target: request.target.map(Vec3::from_array),
            distance: request.distance,
            zoom: request.zoom,
        }
    }
}

impl Framing {
    pub(super) fn fit(
        self,
        corners: &[Vec3],
        half_width: f32,
        outline_depth_bias: f32,
    ) -> Result<(Transform, PerspectiveProjection), &'static str> {
        let Self {
            rotation,
            size,
            fov,
            padding,
            target,
            distance,
            zoom,
        } = self;
        let aspect = size.x as f32 / size.y as f32;
        let tangent = (fov.to_radians() * 0.5).tan();
        let fov = 2. * (tangent / zoom).atan();
        if !(fov > 0. && fov < std::f32::consts::PI) {
            return Err("Invalid effective FOV. Check --zoom and --fov");
        }
        let vertical = tangent
            * if distance.is_some() {
                1.
            } else {
                1. - padding / 50.
            };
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
        let centre = target.map_or(min * 0.5 + max * 0.5, |p| to_view * p);
        let distance = if let Some(distance) = distance {
            if !distance.is_finite() || distance <= 0. {
                return Err("--distance must be finite and positive");
            }
            distance
        } else {
            let mut distance = 0_f32;
            for &corner in corners {
                let relative = to_view * corner - centre;
                // The shader expands each centre in the image plane only. The depth
                // bias affects clipping but never changes the projected silhouette.
                let clearance = (relative.truncate().abs() + half_width) / limits;
                distance = distance.max(relative.z + clearance.max_element());
            }
            distance + 32. * f32::EPSILON * distance.max(centre.abs().max_element())
        };
        let eye = centre + Vec3::Z * distance;
        let transform = Transform::from_translation(rotation * eye).with_rotation(rotation);
        let depth = eye.z - min.z;
        if depth <= 0. {
            return Err("Entire pose is behind the camera. Check --target and --distance");
        }
        // A manual distance may place the eye inside the pose.
        let near = if eye.z > max.z {
            (eye.z - max.z) * 0.5
        } else {
            depth * 1e-5
        };
        let far = (depth + outline_depth_bias.max(0.)) * (1. + 32. * f32::EPSILON);
        if !transform.translation.is_finite() || !far.is_finite() || !(near > 0. && near < far) {
            return Err("Cannot represent fitted camera position or clipping planes");
        }
        let projection = PerspectiveProjection {
            fov,
            aspect_ratio: aspect,
            near,
            far,
            ..default()
        };
        let clip = projection.get_clip_from_view();
        if !clip.is_finite() || !clip.determinant().is_normal() || !clip.inverse().is_finite() {
            return Err(
                "Unrepresentable perspective projection. Check --zoom, --fov and --distance",
            );
        }
        Ok((transform, projection))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(rotation: Quat, size: UVec2) -> Framing {
        Framing {
            rotation,
            size,
            fov: 45.,
            padding: 10.,
            target: None,
            distance: None,
            zoom: 1.,
        }
    }

    #[test]
    fn optical_zoom_keeps_the_eye_fixed_with_and_without_manual_distance() {
        let pose = [Vec3::ZERO, Vec3::Y * 10.];
        let rotation = orientation(-35., -20., -15.);
        for distance in [None, Some(30.)] {
            for target in [None, Some(Vec3::new(2., 3., 4.))] {
                let base = Framing {
                    distance,
                    target,
                    ..settings(rotation, UVec2::splat(512))
                };
                let (eye, _) = base.fit(&pose, 1., 0.).unwrap();
                let centre = target.unwrap_or(Vec3::Y * 5.);
                let offset = rotation.inverse() * (eye.translation - centre);
                assert!(offset.truncate().length() < 1e-5);
                if let Some(d) = distance {
                    assert!((offset.z - d).abs() < 1e-5);
                    let padded = Framing {
                        padding: 20.,
                        ..base
                    }
                    .fit(&pose, 1., 0.)
                    .unwrap();
                    assert_eq!(padded.0, eye);
                }
                for zoom in [0.5, 1., 2.] {
                    let (camera, projection) = Framing { zoom, ..base }.fit(&pose, 1., 0.).unwrap();
                    assert_eq!(camera, eye);
                    let magnification =
                        (base.fov.to_radians() * 0.5).tan() / (projection.fov * 0.5).tan();
                    assert!((magnification - zoom).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn explicit_target_fits_across_fovs_and_padding() {
        for padding in [0., 5., 10., 20.] {
            for fov in [5., 45., 150.] {
                let framing = Framing {
                    padding,
                    fov,
                    target: Some(Vec3::ZERO),
                    ..settings(Quat::IDENTITY, UVec2::splat(512))
                };
                let (camera, projection) = framing.fit(&[Vec3::X * 4.], 1., 2.).unwrap();
                let edge = projection
                    .get_clip_from_view()
                    .project_point3(Vec3::X * 5. - camera.translation);
                assert!((edge.x - (1. - padding / 50.)).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn rejects_invalid_projections_and_behind_camera_poses_but_allows_crops() {
        let base = settings(Quat::IDENTITY, UVec2::splat(512));
        for invalid in [
            Framing {
                zoom: f32::MAX,
                ..base
            },
            Framing {
                zoom: f32::MIN_POSITIVE,
                ..base
            },
            Framing { fov: 0., ..base },
            Framing {
                padding: 50.,
                ..base
            },
            Framing {
                distance: Some(-1.),
                ..base
            },
            Framing {
                target: Some(Vec3::splat(f32::MAX)),
                ..base
            },
        ] {
            assert!(invalid.fit(&[Vec3::ZERO], 1., 0.).is_err());
        }
        let close = Framing {
            target: Some(Vec3::ZERO),
            distance: Some(1.),
            ..base
        };
        assert!(
            close
                .fit(&[Vec3::Z * 2.], 1., 0.)
                .unwrap_err()
                .contains("behind")
        );
        assert!(close.fit(&[Vec3::ZERO, Vec3::Z * 2.], 1., 0.).is_ok());
        assert!(orientation(f32::MAX, -f32::MAX, 360.).is_normalized());
    }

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
        let (camera, projection) = Framing {
            fov: 90.,
            padding: 0.,
            ..settings(rotation, UVec2::splat(512))
        }
        .fit(&pose, 1., 3.)
        .unwrap();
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
                        settings(rotation, size).fit(pose, 0.95, 2.5).unwrap();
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
