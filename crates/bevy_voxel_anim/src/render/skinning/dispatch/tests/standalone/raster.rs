//! One sample per posed centre. This fixture deliberately uses no viewer, render
//! graph or visibility mask. The only GPU readback is the finished pixel table.
use super::*;
use crate::point_buffer::pack_points;
use bevy_rwr_assets::VoxelPoint;
use std::ops::Range;

const RASTER: &str = include_str!("raster.wesl");

#[derive(Clone)]
struct Instance {
    page: usize,
    points: Range<usize>,
    pose: [Mat4; MAX_BONES],
    world: Mat4,
    flags: u32,
}

impl Instance {
    fn new(points: Range<usize>) -> Self {
        Self {
            page: 0,
            points,
            pose: [Mat4::IDENTITY; MAX_BONES],
            world: Mat4::IDENTITY,
            flags: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Draw {
    clip_from_world: Mat4,
    world_from_local: Mat4,
    size: UVec2,
    point_start: u32,
    centre_start: u32,
    count: u32,
    flags: u32,
    phase: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Pixel {
    depth: f32,
    owner: u32,
    color: u32,
}

#[test]
fn raster_bindings_match_the_host() {
    let module = validate(RASTER, false).unwrap();
    assert_eq!(module.entry_points[0].workgroup_size, [128, 1, 1]);
    for (_, var) in module.global_variables.iter() {
        let Some(binding) = &var.binding else {
            continue;
        };
        match (&module.types[var.ty].inner, binding.binding) {
            (naga::TypeInner::Struct { span, .. }, 0) => {
                assert_eq!(*span as usize, size_of::<Draw>());
            }
            (naga::TypeInner::Array { stride, .. }, 1..=3) => {
                let sizes = [
                    size_of::<Vec4>(),
                    size_of::<VoxelPoint8>(),
                    size_of::<Pixel>(),
                ];
                assert_eq!(*stride as usize, sizes[binding.binding as usize - 1]);
            }
            _ => panic!("unexpected binding {binding:?}"),
        }
    }
}

struct Rasteriser {
    gpu: RenderResources,
    skin: ComputePipeline,
    raster: ComputePipeline,
}

impl Rasteriser {
    fn new() -> Self {
        let gpu = new_device();
        eprintln!("{} ({:?})", gpu.2.name, gpu.2.backend);
        let skin = kernel(&gpu, SKIN_CENTRES, "skin_centres", false);
        let raster = kernel(&gpu, RASTER, "raster", false);
        Self { gpu, skin, raster }
    }

    fn render(
        &self,
        size: UVec2,
        clip_from_world: Mat4,
        pages: &[&[VoxelPoint]],
        draws: &[Instance],
    ) -> Vec<Pixel> {
        let device = &self.gpu.0;
        let storage = |contents: &[u8]| {
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: None,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                contents,
            })
        };
        let buffers: Vec<_> = pages
            .iter()
            .map(|page| storage(bytemuck::cast_slice(&pack_points(page))))
            .collect();
        let count: usize = draws.iter().map(|draw| draw.points.len()).sum();
        let centres = storage(bytemuck::cast_slice(&vec![Vec4::ZERO; count.max(1)]));
        let pixels = storage(bytemuck::cast_slice(&vec![
            Pixel::default();
            size.element_product() as usize
        ]));
        let mut encoder = device.create_command_encoder(&default());
        let mut centre_start = 0u32;
        let mut batches = Vec::new();
        for draw in draws {
            assert!(draw.points.end <= pages[draw.page].len());
            let point_start = u32::try_from(draw.points.start).unwrap();
            let count = u32::try_from(draw.points.len()).unwrap();
            let points = &buffers[draw.page];
            let poses = storage(bytemuck::bytes_of(&draw.pose));
            let job = storage(bytemuck::bytes_of(&[point_start, centre_start, count, 0]));
            let bindings = device.create_bind_group(
                "Skin one instance",
                &BindGroupLayout::from(self.skin.get_bind_group_layout(0)),
                &BindGroupEntries::sequential((
                    points.as_entire_binding(),
                    poses.as_entire_binding(),
                    job.as_entire_binding(),
                    centres.as_entire_binding(),
                )),
            );
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.skin);
            pass.set_bind_group(0, &*bindings, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            batches.push((
                points,
                Draw {
                    clip_from_world,
                    world_from_local: draw.world,
                    size,
                    point_start,
                    centre_start,
                    count,
                    flags: draw.flags,
                    phase: 0,
                    pad: 0,
                },
            ));
            centre_start = centre_start.checked_add(count).unwrap();
        }

        // Each dispatch sees the completed writes of the previous phase across
        // all point pages. Nothing crosses back to the CPU between phases.
        let layout = BindGroupLayout::from(self.raster.get_bind_group_layout(0));
        for phase in 0..3 {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.raster);
            for (points, draw) in &batches {
                let params = device.create_buffer_with_data(&BufferInitDescriptor {
                    label: None,
                    usage: BufferUsages::UNIFORM,
                    contents: bytemuck::bytes_of(&Draw { phase, ..*draw }),
                });
                let bindings = device.create_bind_group(
                    "Rasterise centres",
                    &layout,
                    &BindGroupEntries::sequential((
                        params.as_entire_binding(),
                        centres.as_entire_binding(),
                        points.as_entire_binding(),
                        pixels.as_entire_binding(),
                    )),
                );
                pass.set_bind_group(0, &*bindings, &[]);
                pass.dispatch_workgroups(draw.count.div_ceil(128), 1, 1);
            }
        }
        self.gpu.1.submit([encoder.finish()]);
        let readback = read_buffer(&self.gpu, &pixels);
        assert_eq!(
            readback.len(),
            size.element_product() as usize * size_of::<Pixel>()
        );
        readback
            .as_chunks::<{ size_of::<Pixel>() }>()
            .0
            .iter()
            .map(|record| bytemuck::pod_read_unaligned(record))
            .collect()
    }
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_single_sample() {
    let renderer = Rasteriser::new();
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
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_viewport_and_invalid_projections() {
    let renderer = Rasteriser::new();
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
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_shared_points_and_competing_pages() {
    let renderer = Rasteriser::new();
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
    use bevy::camera::CameraProjection;
    use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
    let models = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
        .join("media/packages/vanilla/models");
    let read = |name| std::fs::read_to_string(models.join(name)).unwrap();
    let model = parse_voxel_model(&read("soldier_agent_female.xml")).unwrap();
    let library = parse_animation_asset(&read("soldier_animations.xml")).unwrap();
    let clip = &library.clips[library.name_to_index["running"]];
    let mut skeleton = crate::components::SkeletonData::default();
    crate::sample_paused_pose(&mut skeleton, &model, clip, 0.35);
    let mut draw = Instance::new(0..model.points.len());
    draw.pose = skeleton.skin_matrices;

    let renderer = Rasteriser::new();
    for size in [UVec2::new(800, 600), UVec2::new(1920, 1080)] {
        let projection = PerspectiveProjection {
            fov: 45f32.to_radians(),
            near: 0.1,
            aspect_ratio: size.as_vec2().x / size.as_vec2().y,
            ..default()
        };
        let camera =
            projection.get_clip_from_view() * Mat4::from_translation(Vec3::new(0., -27.5, -82.));
        let expected = reference(size, camera, &model.points, &draw);
        let actual = renderer.render(size, camera, &[&model.points], std::slice::from_ref(&draw));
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
            model.points.len(),
            fingerprint.finalize()
        );
        assert!(hits > 0 && max_ulp <= 4);
    }
}
