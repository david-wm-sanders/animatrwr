//! Centre projection, page addressing and reverse-depth priority.
mod billboards;
mod standard;

use crate::{
    point_buffer::VoxelPoint8,
    point_pool::tests::{new_device, point},
    render::test_support::{
        raster::{Coverage, Draw, Instance, Pixel, RASTER, Rasteriser, end_rank, near_agent},
        shader::{kernel_bindings, validate},
        supervised_with,
    },
};
use bevy::{prelude::*, render::settings::RenderResources};
use bevy_rwr_assets::VoxelPoint;
use gpu_benchmark::supervision;

// Direct cargo test runs remain available. Under the supervisor, admit the
// device before creating targets and acknowledge both readback boundaries.
fn with_gpu(check: impl FnOnce(RenderResources)) {
    let gpu = new_device();
    if std::env::var_os("RWR_GPU_GUARD").is_none() {
        return check(gpu);
    }
    let mut app = supervised_with(&gpu, |_| {});
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    supervision::admit_timing(&mut app, "raster-coverage").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    check(gpu);
    app.update();
    supervision::boundary(&mut app, "after").unwrap();
}

#[test]
fn priority_fits_the_full_depth_key() {
    assert_eq!(end_rank(0, 10_000_000, 2), Some(20_000_000));
    assert_eq!(end_rank(0, u32::MAX, 1), Some(u32::MAX));
    assert_eq!(end_rank(1, u32::MAX, 1), None);
    assert_eq!(end_rank(0, 1 << 31, 2), None);
}

#[test]
fn fused_billboard_kernels_validate() {
    let split = validate(RASTER, Some("FUSED")).unwrap();
    let packed = validate(RASTER, Some("PACKED,FUSED")).unwrap();
    assert_eq!(kernel_bindings(&split, "billboards"), [0, 2, 3, 4, 14]);
    assert_eq!(kernel_bindings(&packed, "billboards"), [0, 2, 3, 14]);
}

#[test]
fn raster_bindings_match_the_host() {
    for feature in [None, Some("PACKED")] {
        let module = validate(RASTER, feature).unwrap();
        for name in ["raster", "billboards"] {
            let entry = module.entry_points.iter().find(|e| e.name == name).unwrap();
            assert_eq!(entry.workgroup_size, [128, 1, 1]);
        }
        let mut bindings = Vec::new();
        for (_, var) in module.global_variables.iter() {
            let Some(binding) = &var.binding else {
                continue;
            };
            bindings.push(binding.binding);
            match (&module.types[var.ty].inner, binding.binding) {
                (naga::TypeInner::Struct { span, .. }, 0) => {
                    assert_eq!(*span as usize, size_of::<Draw>());
                }
                (naga::TypeInner::Array { stride, .. }, 1..=4) => {
                    let sizes = [size_of::<Vec4>(), size_of::<VoxelPoint8>(), 8, 4];
                    assert_eq!(*stride as usize, sizes[binding.binding as usize - 1]);
                }
                _ => panic!("unexpected binding {binding:?}"),
            }
        }
        bindings.sort_unstable();
        assert_eq!(
            bindings,
            if feature.is_some() {
                vec![0, 1, 3]
            } else {
                vec![0, 1, 2, 3, 4]
            }
        );
    }
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_single_sample() {
    with_gpu(|gpu| {
        let renderer = Rasteriser::on_device(Coverage::Centre, false, gpu);
        let size = UVec2::new(8, 6);
        let mut expected = vec![Pixel::default(); 48];
        assert_eq!(renderer.render(size, Mat4::IDENTITY, &[], &[]), expected);
        // Skin x from -1 to 0. The middle of an 8 by 6 viewport is column 4, row 3.
        let mut draw = Instance::new(0..1);
        draw.pose[0] = Mat4::from_translation(Vec3::new(1., 0., 0.5));
        expected[28] = Pixel {
            depth: 0.5,
            owner: 1,
            color: u32::MAX,
        };
        assert_eq!(
            renderer.render(size, Mat4::IDENTITY, &[&[point(-1)]], &[draw]),
            expected
        );
    });
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_viewport_and_invalid_projections() {
    with_gpu(|gpu| {
        let renderer = Rasteriser::on_device(Coverage::Centre, false, gpu);
        // Top and left are inclusive. Right and bottom must never wrap around.
        let clips = [
            Vec4::new(-1., 1., 0.5, 1.),
            Vec4::new(1., 0., 0.5, 1.),
            Vec4::new(0., -1., 0.5, 1.),
            Vec4::new(-1.1, 0., 0.5, 1.),
            Vec4::new(0., 1.1, 0.5, 1.),
            Vec4::new(0., 0., -0.5, 1.),
            Vec4::new(0., 0., 1.1, 1.),
            Vec4::new(0., 0., 0., -1.),
            Vec4::ZERO,
            Vec4::new(f32::NAN, 0., 0.5, 1.),
            Vec4::new(0., 0., 0.5, f32::INFINITY),
        ];
        let draws = clips.map(|clip| {
            let mut draw = Instance::new(0..1);
            draw.world.w_axis = clip;
            draw
        });
        let mut expected = vec![Pixel::default(); 48];
        expected[0] = Pixel {
            depth: 0.5,
            owner: 1,
            color: u32::MAX,
        };
        assert_eq!(
            renderer.render(UVec2::new(8, 6), Mat4::IDENTITY, &[&[point(0)]], &draws),
            expected
        );
    });
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_shared_points_and_competing_pages() {
    with_gpu(|gpu| {
        let renderer = Rasteriser::on_device(Coverage::Centre, false, gpu);
        let mut shared = [point(10), point(0)];
        shared[1].color = LinearRgba::new(0., 1., 0., 1.);
        let mut other = [point(0), point(1)];
        other[1].color = LinearRgba::new(0., 0., 1., 1.);
        // Two instances share page 0 and skip the first point. Page 1 overlaps
        // the left instance from behind, then supplies the middle pixel.
        let mut left = Instance::new(1..2);
        left.world = Mat4::from_translation(Vec3::new(-0.5, 0., 0.75));
        let mut right = left.clone();
        right.world.w_axis.x = 0.5;
        right.flags = crate::render::FLAG_BONE_COLOR;
        let mut back = Instance::new(0..2);
        back.page = 1;
        back.world =
            Mat4::from_translation(Vec3::new(-0.5, 0., 0.25)) * Mat4::from_scale(Vec3::splat(0.5));
        let mut expected = vec![Pixel::default(); 48];
        expected[26] = Pixel {
            depth: 0.75,
            owner: 1,
            color: 0xff00_ff00,
        };
        expected[28] = Pixel {
            depth: 0.25,
            owner: 4,
            color: 0xffff_0000,
        };
        expected[30] = Pixel {
            depth: 0.75,
            owner: 2,
            color: 0xff33_33ff,
        };
        let actual = renderer.render(
            UVec2::new(8, 6),
            Mat4::IDENTITY,
            &[&shared, &other],
            &[left, right, back],
        );
        assert_eq!(actual, expected);
    });
}

// Compare the entire sparse image with a serial CPU z-buffer. Use original
// model data here so an addressing or packing mistake cannot cancel itself out.
fn reference(size: UVec2, camera: Mat4, points: &[VoxelPoint], draw: &Instance) -> Vec<Pixel> {
    let mut pixels = vec![Pixel::default(); size.element_product() as usize];
    for (i, point) in points.iter().enumerate() {
        let bone = draw.pose[point.bone_index as usize];
        let local = bone.transform_point3(point.position.as_vec3());
        let ndc = camera.project_point3(draw.world.transform_point3(local));
        let xy = Vec2::new(1. + ndc.x, 1. - ndc.y) * 0.5 * size.as_vec2();
        // The near camera should contain the entire character.
        assert!(xy.cmpge(Vec2::ZERO).all() && xy.cmplt(size.as_vec2()).all());
        assert!((0.0..=1.0).contains(&ndc.z));
        let pixel = xy.as_uvec2();
        let dst = &mut pixels[(pixel.y * size.x + pixel.x) as usize];
        if ndc.z >= dst.depth {
            *dst = Pixel {
                depth: ndc.z,
                owner: u32::try_from(i + 1).unwrap(),
                color: crate::point_buffer::pack_color(point.color.to_f32_array()),
            };
        }
    }
    pixels
}

#[test]
#[ignore = "requires a compute-capable adapter and RWR_DIR pointing to the vanilla installation"]
fn raster_near_agent() {
    with_gpu(|gpu| {
        use bevy::camera::CameraProjection;
        let (points, draw) = near_agent();
        let renderer = Rasteriser::on_device(Coverage::Centre, false, gpu);
        for size in [UVec2::new(800, 600), UVec2::new(1920, 1080)] {
            let projection = PerspectiveProjection {
                fov: 45f32.to_radians(),
                near: 0.1,
                aspect_ratio: size.as_vec2().x / size.as_vec2().y,
                ..default()
            };
            let camera = projection.get_clip_from_view()
                * Mat4::from_translation(Vec3::new(0., -27.5, -82.));
            let expected = reference(size, camera, &points, &draw);
            let actual = renderer.render(size, camera, &[&points], std::slice::from_ref(&draw));
            assert_eq!(actual.len(), expected.len());
            let mut hits = 0;
            let mut max_ulp = 0;
            // Keep the exact ID/colour fingerprint independent of floating-point depth drift.
            let mut fingerprint = blake3::Hasher::new();
            for (i, (gpu, cpu)) in actual.iter().zip(expected).enumerate() {
                fingerprint.update(&gpu.owner.to_le_bytes());
                fingerprint.update(&gpu.color.to_le_bytes());
                assert_eq!((gpu.owner, gpu.color), (cpu.owner, cpu.color), "pixel {i}");
                if cpu.owner == 0 {
                    assert_eq!(gpu.depth, 0.);
                } else {
                    hits += 1;
                    max_ulp = max_ulp.max(gpu.depth.to_bits().abs_diff(cpu.depth.to_bits()));
                }
            }
            eprintln!(
                "{size}: {} points, {hits} occupied pixels, maximum depth difference {max_ulp} ULP, BLAKE3 {}",
                points.len(),
                fingerprint.finalize()
            );
            assert!(hits > 0 && max_ulp <= 4);
        }
    });
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_depth_order_and_clear() {
    with_gpu(|gpu| {
        let renderer = Rasteriser::on_device(Coverage::Centre, false, gpu);
        let size = UVec2::ONE;
        let mut second = point(0);
        second.color = LinearRgba::BLACK;
        let page = [point(0), second];
        let render = |draws: &[Instance]| renderer.render(size, Mat4::IDENTITY, &[&page], draws)[0];
        let mut layer = Instance::new(0..2);
        layer.world = Mat4::from_translation(Vec3::Z);
        // At the near plane the later point wins. At zero bias the last
        // outline primitive wins instead. A later draw beats both layers.
        let main = Pixel {
            depth: 1.,
            owner: 2,
            color: 0xff00_0000,
        };
        assert_eq!(render(&[layer.clone()]), main);
        layer.outline = Some((Vec3::ZERO, 0xff00_ffff));
        let outline = Pixel {
            depth: 1.,
            owner: 4,
            color: 0xff00_ffff,
        };
        assert_eq!(render(&[layer.clone()]), outline);
        let mut next_draw = Instance::new(0..1);
        next_draw.world = layer.world;
        assert_eq!(
            render(&[layer.clone(), next_draw.clone()]),
            Pixel {
                depth: 1.,
                owner: 5,
                color: u32::MAX
            }
        );
        // A one-ULP difference must beat any priority. No distance subtraction.
        next_draw.world.w_axis.z = f32::from_bits(1f32.to_bits() - 1);
        assert_eq!(render(&[layer.clone(), next_draw]), outline);
        layer.outline = Some((-Vec3::Z * 0.25, 0xff00_ffff));
        assert_eq!(render(&[layer]), main);
        // A far-plane hit shares the clear depth but has a nonzero owner.
        let frame = renderer.prepare(size, Mat4::IDENTITY, &[&page], &[Instance::new(0..1)]);
        let far = Pixel {
            depth: 0.,
            owner: 1,
            color: u32::MAX,
        };
        for _ in 0..2 {
            assert_eq!(renderer.run(&frame, false), [far]);
            if renderer.packed.is_some() {
                assert_eq!(renderer.run(&frame, true), [far]);
            }
        }

        // Synthetic Plan 33 threshold: two rounded distances differ by 2.5,
        // but the preserved reverse depths place the gap just below it.
        let depths = [0.000_076_916_09_f32, 0.000_076_768_476_f32];
        let [front, back] = [0, 1].map(|i| {
            let mut draw = Instance::new(0..1);
            draw.world.w_axis.z = depths[i];
            let depth = render(&[draw]).depth;
            assert_eq!(depth.to_bits(), depths[i].to_bits());
            depth
        });
        assert_eq!((0.1 / back - 0.1 / front).to_bits(), 2.5_f32.to_bits());
        assert!(0.1 * (front - back) < 2.5 * back * front);
        let mut empty = frame;
        empty.batches.clear();
        assert_eq!(renderer.run(&empty, false), [Pixel::default()]);
    });
}
