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
    #[cfg(test)]
    fn fit(
        self,
        corners: &[Vec3],
        half_width: f32,
        outline_depth_bias: f32,
    ) -> Result<(Transform, PerspectiveProjection), &'static str> {
        let mut poses = self.start_model()?;
        poses.include(corners, half_width, outline_depth_bias)?;
        poses.finish()
    }

    /// Each catalogue model starts with independent constraints, even when
    /// all models share the same camera options.
    pub(super) fn start_model(self) -> Result<PoseBounds, &'static str> {
        let Self {
            size,
            fov,
            padding,
            distance,
            zoom,
            ..
        } = self;
        let pixels = size.as_vec2();
        let aspect = pixels.x / pixels.y;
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
        Ok(PoseBounds {
            framing: self,
            aspect,
            fov,
            limits,
            min: Vec3::INFINITY,
            max: Vec3::NEG_INFINITY,
            positive: Vec2::NEG_INFINITY,
            negative: Vec2::NEG_INFINITY,
            bias: 0.,
        })
    }
}

/// Constant storage for any number of poses, in the chosen camera orientation.
pub(super) struct PoseBounds {
    framing: Framing,
    aspect: f32,
    fov: f32,
    limits: Vec2,
    min: Vec3,
    max: Vec3,
    positive: Vec2,
    negative: Vec2,
    bias: f32,
}

impl PoseBounds {
    pub(super) fn include(
        &mut self,
        corners: &[Vec3],
        half_width: f32,
        outline_depth_bias: f32,
    ) -> Result<(), &'static str> {
        if corners.is_empty()
            || !half_width.is_finite()
            || half_width <= 0.
            || !outline_depth_bias.is_finite()
        {
            return Err("Expected voxel bounds and finite billboard dimensions");
        }

        let to_view = self.framing.rotation.inverse();
        for &corner in corners {
            let point = to_view * corner;
            if !point.is_finite() {
                return Err("Non-finite camera-space voxel bounds");
            }
            self.include_point(point, half_width, 0.);
        }
        self.bias = self.bias.max(outline_depth_bias);
        Ok(())
    }

    // Bound each sphere by a camera-aligned cube. The convex hull of the
    // endpoint cubes also contains the cylinder joining the particles.
    pub(super) fn include_joints(
        &mut self,
        positions: &[Vec3],
        world: &GlobalTransform,
        radius: f32,
    ) -> Result<(), &'static str> {
        let to_view = self.framing.rotation.inverse();
        for &joint in positions {
            let point = to_view * world.transform_point(joint);
            if !point.is_finite() {
                return Err("Non-finite camera-space skeleton position");
            }
            self.include_point(point, radius, radius);
        }
        Ok(())
    }

    fn include_point(&mut self, point: Vec3, half_width: f32, depth: f32) {
        self.min = self.min.min(point - Vec3::Z * depth);
        self.max = self.max.max(point + Vec3::Z * depth);
        // Split |x - centre.x| into two signed constraints (likewise Y).
        // Keep depth paired with each corner until the final centre is known.
        let extent = self.limits * (point.z + depth) + half_width;
        self.positive = self.positive.max(extent + point.truncate());
        self.negative = self.negative.max(extent - point.truncate());
    }

    /// Consume the model's bounds once and reuse the result for every frame.
    pub(super) fn finish(self) -> Result<(Transform, PerspectiveProjection), &'static str> {
        let Self {
            framing,
            aspect,
            fov,
            limits,
            min,
            max,
            positive,
            negative,
            bias,
        } = self;
        if !min.is_finite() {
            return Err("Cannot frame a model without evaluated poses");
        }
        let Framing {
            rotation,
            target,
            distance,
            ..
        } = framing;
        let to_view = rotation.inverse();
        let centre = target.map_or(min * 0.5 + max * 0.5, |p| to_view * p);
        let distance = if let Some(distance) = distance {
            if !distance.is_finite() || distance <= 0. {
                return Err("--distance must be finite and positive");
            }
            distance
        } else {
            let offset = centre.truncate();
            let required = (positive - offset).max(negative + offset) / limits;
            let distance = (required.max_element() - centre.z).max(0.);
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
        let far = (depth + bias) * (1. + 32. * f32::EPSILON);
        if !(transform.translation.is_finite() && far.is_finite() && near > 0. && near < far) {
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
    fn fitting_includes_markers_beyond_the_voxel_bounds_in_each_pose() {
        let mut bounds = settings(orientation(45., 30., 10.), UVec2::new(320, 640))
            .start_model()
            .unwrap();
        bounds.include(&[Vec3::ZERO], 0.5, 0.).unwrap();
        let radius = 0.45;
        let world = GlobalTransform::from_xyz(2., 4., 6.);
        let points = [Vec3::new(-8., 15., 5.), Vec3::new(8., 10., -3.)];
        for p in points {
            bounds.include_joints(&[p], &world, radius).unwrap();
        }
        let (eye, projection) = bounds.finish().unwrap();
        let view = eye.to_matrix().inverse();
        for point in points {
            let p = view.transform_point3(world.transform_point(point));
            assert!(-p.z - radius > projection.near && -p.z + radius < projection.far);
            for x in [-radius, radius] {
                for y in [-radius, radius] {
                    let ndc = projection
                        .get_clip_from_view()
                        .project_point3(p + Vec3::new(x, y, radius));
                    assert!(ndc.truncate().abs().max_element() <= 0.80001);
                }
            }
        }
    }

    #[test]
    fn one_camera_covers_motion_and_the_largest_intermediate_pose_in_any_order() {
        let frames = [
            [Vec3::new(-6., -3., -4.), Vec3::new(-4., 1., -2.)],
            [Vec3::new(-16., -9., 1.), Vec3::new(14., 20., 9.)],
            [Vec3::new(4., 2., 3.), Vec3::new(6., 6., 5.)],
        ];
        let base = settings(orientation(25., -15., 10.), UVec2::new(640, 480));
        for framing in [
            base,
            Framing {
                target: Some(Vec3::Y),
                ..base
            },
            Framing {
                distance: Some(100.),
                zoom: 0.5,
                ..base
            },
        ] {
            let camera_for = |order: &[usize]| {
                let mut poses = framing.start_model().unwrap();
                for &index in order {
                    poses.include(&frames[index], 1., 2.5).unwrap();
                }
                let (eye, projection) = poses.finish().unwrap();
                (
                    eye,
                    projection.get_clip_from_view(),
                    projection.near,
                    projection.far,
                )
            };
            let fixed = camera_for(&[0, 1, 2]);
            assert_eq!(fixed, camera_for(&[2, 1, 0]));
            assert_eq!(fixed, camera_for(&[1, 0, 2]));
            let (eye, clip, near, far) = fixed;
            let view = eye.to_matrix().inverse();
            for &point in frames.iter().flatten() {
                let p = view.transform_point3(point);
                assert!(-p.z > near && -p.z + 2.5 < far);
                for x in [-1., 1.] {
                    for y in [-1., 1.] {
                        let ndc = clip.project_point3(p + Vec3::new(x, y, 0.));
                        assert!(ndc.truncate().abs().max_element() <= 0.80001);
                    }
                }
            }
            if framing.distance.is_none() {
                assert_ne!(eye, camera_for(&[0, 2]).0);
            }
        }
    }

    #[test]
    fn catalogue_models_do_not_share_pose_or_billboard_extents() {
        let framing = settings(Quat::IDENTITY, UVec2::splat(512));
        let mut first = framing.start_model().unwrap();
        first.include(&[Vec3::X * 100.], 12., 50.).unwrap();
        first.include(&[Vec3::ZERO], 1., 0.).unwrap();
        let (_, large) = first.finish().unwrap();
        assert!(large.far > 50.);
        assert!(framing.start_model().unwrap().finish().is_err());
        let mut second = framing.start_model().unwrap();
        second.include(&[Vec3::ZERO], 1., 0.).unwrap();
        let (eye, small) = second.finish().unwrap();
        assert_eq!(eye.translation.truncate(), Vec2::ZERO);
        assert!(small.far < 4.);
    }

    #[test]
    fn optical_zoom_keeps_the_eye_fixed_with_and_without_manual_distance() {
        let pose = [Vec3::ZERO, Vec3::Y * 10.];
        let rotation = orientation(-35., -20., -15.);
        for distance in [None, Some(30.)] {
            for target in [None, Some(Vec3::new(2., 3., 4.))] {
                let base = Framing {
                    target,
                    distance,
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
