//! Compare the compute winners with native sample coverage on the same device.
use super::{Coverage, Instance, Pixel, Rasteriser, near_agent, point, validate, with_gpu};
use crate::render::test_support::raster::hardware::{HARDWARE, Hardware};
use bevy::{camera::CameraProjection, prelude::*};

#[test]
fn hardware_reference_validates() {
    for feature in [None, Some("MSAA")] {
        validate(HARDWARE, feature).unwrap();
    }
}

fn compare(
    renderer: &Rasteriser,
    hardware: &Hardware,
    camera: Mat4,
    draws: &[Instance],
) -> Vec<Pixel> {
    let frame = renderer.prepare(hardware.size, camera, &[&[point(0)]], draws);
    let expected = hardware.owners(&renderer.gpu, &frame);
    let actual = renderer.verified(&frame);
    // Every synthetic draw has one point at the origin. Compute expected
    // depths independently of the GPU, including the Classic outline bias.
    let mut depths = Vec::new();
    for draw in draws {
        let world = draw.world * draw.pose[0].w_axis;
        let clip = camera * world;
        depths.push(clip.z / clip.w);
        if let Some((shift, _)) = draw.outline {
            let biased = camera * (world + shift.extend(0.));
            depths.push(biased.z / biased.w);
        }
    }
    let samples = renderer.coverage.samples() as usize;
    assert_eq!(actual.len(), expected.len());
    for (i, (pixel, owner)) in actual.iter().zip(expected).enumerate() {
        let xy = i / samples;
        let width = hardware.size.x as usize;
        assert_eq!(
            pixel.owner,
            owner,
            "{samples}x at ({}, {}) lane {}",
            xy % width,
            xy / width,
            i % samples
        );
        if owner == 0 {
            assert_eq!(*pixel, Pixel::default());
        } else {
            let depth = depths[owner as usize - 1];
            assert!(depth.to_bits().abs_diff(pixel.depth.to_bits()) <= 4);
        }
    }
    actual
}

#[test]
#[ignore = "requires a compute-capable graphics adapter with 4x R32Uint MSAA"]
fn billboard_sample_owners_match_hardware() {
    with_gpu(|gpu| {
        // Side-on camera. Using world X/Y instead of camera right/up collapses
        // the quads in this view. One world unit covers one orthographic pixel.
        let basis = Mat4::from_cols(Vec4::Z, Vec4::Y, -Vec4::X, Vec4::W);
        let size = UVec2::new(32, 16);
        let view = basis.transpose();
        let ortho = Mat4::from_scale(Vec3::new(1. / 16., 1. / 8., -1.)) * view;
        let at = |x, y, z: f32| {
            let mut draw = Instance::new(0..1);
            draw.world = Mat4::from_translation(basis.transform_vector3(Vec3::new(x, y, -z)));
            draw
        };
        for samples in [1, 4] {
            let renderer = Rasteriser::on_device(
                Coverage::Billboards {
                    samples,
                    right: Vec3::Z,
                    up: Vec3::Y,
                },
                false,
                gpu.clone(),
            );
            let hardware = Hardware::new(&renderer, size);
            let check = |camera, draws: &[Instance]| compare(&renderer, &hardware, camera, draws);
            // Centres outside each side still contribute. Reject wholly outside
            // quads and near/far violations even if their XY covers the screen.
            let edges = [
                at(-16.125, 0., 0.25),
                at(16.125, 0., 0.25),
                at(0., 8.125, 0.25),
                at(0., -8.125, 0.25),
                at(-17., 0., 0.75),
                at(0., 0., -0.01),
                at(0., 0., 1.01),
            ];
            let pixels = check(ortho, &edges);
            for owner in 1..=4 {
                assert!(pixels.iter().any(|p| p.owner == owner));
            }
            assert!(pixels.iter().all(|p| p.owner <= 4));

            // One shared edge, one exact tie and a farther overlapping point.
            // Pan through every sample position, including exact edge hits.
            let mut moving = [
                at(0., 0., 0.5),
                at(1.5, 0., 0.5),
                at(0., 0., 0.5),
                at(0., 0., 0.25),
            ];
            moving[2].pose[0] = Mat4::from_translation(Vec3::Z * 0.25);
            moving[2].world.w_axis.z -= 0.25;
            let mut partial = false;
            for step in 0u16..=32 {
                let offset = f32::from(step) / 32.;
                let camera = ortho * Mat4::from_translation(Vec3::new(0., -offset, offset));
                let pixels = check(camera, &moving);
                assert!(pixels.iter().all(|p| matches!(p.owner, 0 | 2 | 3)));
                for owner in [2, 3] {
                    assert!(
                        pixels
                            .iter()
                            .any(|p| p.owner == owner && p.color == u32::MAX)
                    );
                }
                partial |= pixels.chunks_exact(samples as usize).any(|lanes| {
                    lanes.iter().any(|p| p.owner == 2) && lanes.iter().any(|p| p.owner == 3)
                });
            }
            assert_eq!(partial, samples == 4);

            // Projected size varies with depth. The wider biased outline must
            // remain visible at the edge without replacing the closer interior.
            let perspective = PerspectiveProjection {
                fov: std::f32::consts::FRAC_PI_2,
                aspect_ratio: 2.,
                near: 0.01,
                ..default()
            }
            .get_clip_from_view()
                * view;
            let mut layered = at(0., 0., 2.);
            layered.outline = Some((Vec3::X * 0.25, 0xff00_0000));
            let pixels = check(perspective, &[layered, at(0., 0., -1.), at(0., 0., 0.001)]);
            assert!(pixels.iter().any(|p| p.owner == 1 && p.color == u32::MAX));
            assert!(
                pixels
                    .iter()
                    .any(|p| p.owner == 2 && p.color == 0xff00_0000)
            );
            let close = check(perspective, &[at(0., 0., 0.03125)]);
            assert!(close.iter().all(|p| p.owner == 1));
            eprintln!("{samples}x: 36 views matched hardware, including a 192 px close-up");
        }
    });
}

#[test]
#[ignore = "requires 4x R32Uint MSAA and RWR_DIR pointing to the vanilla installation"]
fn billboard_near_agent() {
    with_gpu(|gpu| {
        let (points, draw) = near_agent();
        let size = UVec2::new(800, 600);
        let projection = PerspectiveProjection {
            fov: 45f32.to_radians(),
            near: 0.1,
            aspect_ratio: 4. / 3.,
            ..default()
        }
        .get_clip_from_view();
        for samples in [1, 4] {
            let renderer = Rasteriser::on_device(
                Coverage::Billboards {
                    samples,
                    right: Vec3::X,
                    up: Vec3::Y,
                },
                false,
                gpu.clone(),
            );
            let hardware = Hardware::new(&renderer, size);
            let mut differences = 0;
            let mut holes = 0;
            let mut occupied = 0;
            // A one-pixel pan at the character origin. Depth and pose stay fixed.
            for step in 0u16..=8 {
                let dx = f32::from(step) / 8. * 2. * 82. / (800. * projection.x_axis.x);
                let camera = projection * Mat4::from_translation(Vec3::new(dx, -27.5, -82.));
                let frame = renderer.prepare(size, camera, &[&points], std::slice::from_ref(&draw));
                let expected = hardware.owners(&renderer.gpu, &frame);
                let actual = renderer.verified(&frame);
                assert_eq!(actual.len(), expected.len());
                for (pixel, owner) in actual.iter().zip(expected) {
                    occupied += usize::from(owner != 0);
                    differences += usize::from(pixel.owner != owner);
                    holes += usize::from((pixel.owner == 0) != (owner == 0));
                }
            }
            eprintln!(
                "{samples}x agent: {occupied} occupied samples, {differences} owner differences, {holes} coverage differences"
            );
            assert!(occupied > 0);
            assert_eq!(differences, 0);
        }
    });
}
