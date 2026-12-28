//! Test-only centre and billboard rasterisers. No viewer, render graph or
//! visibility mask. Read back the winners after every layer has competed.
mod coverage;
mod profile;
mod standard;
mod subgroups;
mod tiles;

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
    outline: Option<(Vec3, u32)>,
    widths: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Depth,
    Owner,
    Resolve,
    Project,
    Packed,
}

impl Instance {
    fn layers(&self) -> u32 {
        if self.outline.is_some() { 2 } else { 1 }
    }

    fn new(points: Range<usize>) -> Self {
        Self {
            page: 0,
            points,
            pose: [Mat4::IDENTITY; MAX_BONES],
            world: Mat4::IDENTITY,
            flags: 0,
            outline: None,
            widths: crate::SkinnedUniforms::default()
                .dimensions()
                .unwrap()
                .packed_widths(),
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
    centre_start_or_layers: u32,
    count: u32,
    flags: u32,
    phase: u32,
    rank_start: u32,
    outline_shift: [f32; 3],
    outline_color: u32,
    right: [f32; 3],
    widths: u32,
    up: [f32; 3],
    samples: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Pixel {
    depth: f32,
    owner: u32,
    color: u32,
}

impl Draw {
    fn uniform(self, device: &RenderDevice) -> Buffer {
        device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::bytes_of(&self),
        })
    }
}

// Reserve zero for background. Reject an unrepresentable draw before
// allocating buffers or narrowing the dispatch dimensions.
fn end_rank(start: u32, count: u32, layers: u32) -> Option<u32> {
    start.checked_add(count.checked_mul(layers)?)
}

#[test]
fn priority_fits_the_full_depth_key() {
    assert_eq!(end_rank(0, 10_000_000, 2), Some(20_000_000));
    assert_eq!(end_rank(0, u32::MAX, 1), Some(u32::MAX));
    assert_eq!(end_rank(1, u32::MAX, 1), None);
    assert_eq!(end_rank(0, 1 << 31, 2), None);
}

// WESL can keep globals for other entry points (notably the hardware
// reference). Inspect the actual entry point rather than the whole module.
fn kernel_bindings(module: &naga::Module, name: &str) -> Vec<u32> {
    let entry = module
        .entry_points
        .iter()
        .position(|e| e.name == name)
        .unwrap();
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(module)
    .unwrap();
    let mut bindings: Vec<_> = module
        .global_variables
        .iter()
        .filter(|(id, _)| !info.get_entry_point(entry)[*id].is_empty())
        .filter_map(|(_, var)| var.binding.as_ref().map(|b| b.binding))
        .collect();
    bindings.sort_unstable();
    bindings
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

// Centre mode preserves the isolated Stage 3 kernel. The billboard kernel
// uses the camera basis in world space, independent of character scale.
#[derive(Clone, Copy)]
enum Coverage {
    Centre,
    Billboards { samples: u32, right: Vec3, up: Vec3 },
}

impl Coverage {
    fn axes(self) -> (Vec3, Vec3) {
        match self {
            Self::Centre => (Vec3::ZERO, Vec3::ZERO),
            Self::Billboards { right, up, .. } => (right, up),
        }
    }

    fn samples(self) -> u32 {
        match self {
            Self::Centre => 1,
            Self::Billboards { samples, .. } => {
                assert!(matches!(samples, 1 | 4));
                samples
            }
        }
    }
}

fn bind(
    gpu: &RenderResources,
    pipeline: &ComputePipeline,
    buffers: &[(u32, &Buffer)],
) -> BindGroup {
    let entries: Vec<_> = buffers
        .iter()
        .map(|&(binding, b)| wgpu::BindGroupEntry {
            binding,
            resource: b.as_entire_binding(),
        })
        .collect();
    gpu.0.create_bind_group(
        "Raster comparison",
        &BindGroupLayout::from(pipeline.get_bind_group_layout(0)),
        &entries,
    )
}

#[derive(Clone)]
struct Rasteriser {
    coverage: Coverage,
    gpu: RenderResources,
    skin: Option<ComputePipeline>,
    raster: ComputePipeline,
    packed: Option<ComputePipeline>,
}

struct Batch {
    points: Buffer,
    poses: Buffer,
    count: u32,
    params: Buffer,
    layers: u32,
    passes: [BindGroup; 4],
    packed: Option<BindGroup>,
}

struct Frame {
    size: UVec2,
    centres: Option<Buffer>,
    skin_jobs: u32,
    winners: Buffer,
    colors: Buffer,
    batches: Vec<Batch>,
}

impl Frame {
    fn staged_centres(&self) -> &Buffer {
        self.centres
            .as_ref()
            .expect("this reference requires staged skinning")
    }

    fn clear(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.clear_buffer(&self.winners, 0, None);
        encoder.clear_buffer(&self.colors, 0, None);
    }

    fn read(&self, gpu: &RenderResources) -> Vec<Pixel> {
        let keys = read_buffer(gpu, &self.winners);
        let colors = read_buffer(gpu, &self.colors);
        assert_eq!(keys.len(), colors.len() * 2);
        keys.as_chunks::<8>()
            .0
            .iter()
            .zip(colors.as_chunks::<4>().0)
            .map(|(key, color)| {
                let [owner, depth]: [u32; 2] = bytemuck::pod_read_unaligned(key);
                Pixel {
                    owner,
                    depth: f32::from_bits(depth),
                    color: u32::from_le_bytes(*color),
                }
            })
            .collect()
    }
}

impl Rasteriser {
    fn new() -> Self {
        Self::with_coverage(Coverage::Centre)
    }

    fn with_coverage(coverage: Coverage) -> Self {
        Self::build(coverage, false)
    }

    fn build(coverage: Coverage, fused: bool) -> Self {
        Self::on_device(coverage, fused, new_device())
    }

    fn on_device(coverage: Coverage, fused: bool, gpu: RenderResources) -> Self {
        assert!(!fused || matches!(coverage, Coverage::Billboards { .. }));
        let entry = match coverage {
            Coverage::Centre => "raster",
            Coverage::Billboards { .. } => "billboards",
        };
        let features = wgpu::Features::SHADER_INT64 | wgpu::Features::SHADER_INT64_ATOMIC_MIN_MAX;
        let supported = gpu.3.features().contains(features) && gpu.0.features().contains(features);
        eprintln!(
            "Missing packed features: adapter {:?}, device {:?}",
            features - gpu.3.features(),
            features - gpu.0.features()
        );
        eprintln!("{} ({:?}), packed {supported}", gpu.2.name, gpu.2.backend);
        let skin = (!fused).then(|| kernel(&gpu, SKIN_CENTRES, "skin_centres", None));
        let raster = kernel(&gpu, RASTER, entry, fused.then_some("FUSED"));
        let variant = if fused { "PACKED,FUSED" } else { "PACKED" };
        let packed = supported.then(|| kernel(&gpu, RASTER, entry, Some(variant)));
        Self {
            coverage,
            gpu,
            skin,
            raster,
            packed,
        }
    }

    fn dispatch(&self, encoder: &mut wgpu::CommandEncoder, frame: &Frame, phase: Phase) {
        let mut pass = encoder.begin_compute_pass(&default());
        let packed = phase == Phase::Packed;
        pass.set_pipeline(if packed {
            self.packed.as_ref().unwrap()
        } else {
            &self.raster
        });
        for batch in &frame.batches {
            let group = if packed {
                batch.packed.as_ref().unwrap()
            } else {
                &batch.passes[phase as usize]
            };
            pass.set_bind_group(0, &**group, &[]);
            if frame.centres.is_some() {
                pass.dispatch_workgroups(batch.count.div_ceil(128), batch.layers, 1);
            } else if phase == Phase::Resolve {
                // One lane per pixel resolves all its winning samples.
                pass.dispatch_workgroups(frame.size.x.div_ceil(128), frame.size.y, 1);
            } else {
                pass.dispatch_workgroups(batch.count.div_ceil(128), 1, 1);
            }
        }
    }

    fn run(&self, frame: &Frame, packed: bool) -> Vec<Pixel> {
        let mut encoder = self.gpu.0.create_command_encoder(&default());
        frame.clear(&mut encoder);
        if packed {
            self.dispatch(&mut encoder, frame, Phase::Packed);
        } else {
            self.dispatch(&mut encoder, frame, Phase::Depth);
            self.dispatch(&mut encoder, frame, Phase::Owner);
        }
        self.dispatch(&mut encoder, frame, Phase::Resolve);
        self.gpu.1.submit([encoder.finish()]);
        frame.read(&self.gpu)
    }

    fn render(
        &self,
        size: UVec2,
        camera: Mat4,
        pages: &[&[VoxelPoint]],
        draws: &[Instance],
    ) -> Vec<Pixel> {
        let frame = self.prepare(size, camera, pages, draws);
        self.verified(&frame)
    }

    fn verified(&self, frame: &Frame) -> Vec<Pixel> {
        let result = self.run(frame, false);
        if self.packed.is_some() {
            let packed = self.run(frame, true);
            for (i, (a, b)) in result.iter().zip(packed).enumerate() {
                assert_eq!(*a, b, "packed mismatch at {i}");
            }
        }
        result
    }

    fn allocate_targets(
        &self,
        size: UVec2,
        pages: &[&[VoxelPoint]],
        draws: &[Instance],
    ) -> (Option<Buffer>, Buffer, Buffer) {
        let device = &self.gpu.0;
        for page in pages {
            let bytes = u64::try_from(page.len()).unwrap() * 8;
            assert!(bytes > 0 && bytes <= device.limits().max_storage_buffer_binding_size);
        }
        let mut count = 0u32;
        let mut ranks = 0u32;
        for draw in draws {
            assert!(draw.points.end <= pages[draw.page].len());
            let n = u32::try_from(draw.points.len()).unwrap();
            assert!(
                n > 0 && n.div_ceil(128) <= device.limits().max_compute_workgroups_per_dimension
            );
            ranks = end_rank(ranks, n, draw.layers()).expect("point priority overflow");
            count = count.checked_add(n).unwrap();
        }
        let allocate = |bytes: u64| {
            assert!(bytes <= device.limits().max_storage_buffer_binding_size);
            device.create_buffer(&bevy::render::render_resource::BufferDescriptor {
                label: None,
                size: bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // The fixed-point footprint and hardware reference use texture dimensions.
        assert!(size.max_element() <= device.limits().max_texture_dimension_2d);
        let area = u64::from(
            size.x
                .checked_mul(size.y)
                .unwrap()
                .checked_mul(self.coverage.samples())
                .expect("sample address overflow"),
        );
        assert!(area > 0);
        let centres = self
            .skin
            .as_ref()
            .map(|_| allocate(u64::from(count.max(1)) * 16));
        let winners = allocate(area * 8);
        let colors = allocate(area * 4);
        (centres, winners, colors)
    }

    fn storage(&self, contents: &[u8]) -> Buffer {
        self.gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            contents,
        })
    }

    fn direct_bindings(
        &self,
        uniforms: &[Buffer; 4],
        centres: Option<&Buffer>,
        [points, poses]: [&Buffer; 2],
        [winners, colors]: [&Buffer; 2],
    ) -> ([BindGroup; 4], Option<BindGroup>) {
        let direct = |pipeline: &ComputePipeline, uniform: &Buffer, packed: bool| {
            let mut entries = vec![(0, uniform), (3, winners)];
            if let Some(buffer) = centres {
                entries.push((1, buffer));
            } else {
                entries.push((14, poses));
            }
            if !packed || centres.is_none() {
                entries.push((2, points));
            }
            if !packed {
                entries.push((4, colors));
            }
            bind(&self.gpu, pipeline, &entries)
        };
        let passes = uniforms
            .each_ref()
            .map(|uniform| direct(&self.raster, uniform, false));
        let packed = self
            .packed
            .as_ref()
            .map(|pipeline| direct(pipeline, &uniforms[0], true));
        (passes, packed)
    }

    fn prepare(
        &self,
        size: UVec2,
        clip_from_world: Mat4,
        pages: &[&[VoxelPoint]],
        draws: &[Instance],
    ) -> Frame {
        let device = &self.gpu.0;
        let (centres, winners, colors) = self.allocate_targets(size, pages, draws);
        let buffers: Vec<_> = pages
            .iter()
            .map(|page| self.storage(bytemuck::cast_slice(&pack_points(page))))
            .collect();
        let (right, up) = self.coverage.axes();
        let mut rank_start = 0;
        let mut encoder = self
            .skin
            .as_ref()
            .map(|_| device.create_command_encoder(&default()));
        let mut centre_start = 0u32;
        let mut skin_jobs = 0;
        let mut batches = Vec::new();
        for draw in draws {
            let point_start = u32::try_from(draw.points.start).unwrap();
            let count = u32::try_from(draw.points.len()).unwrap();
            let points = &buffers[draw.page];
            let poses = self.storage(bytemuck::bytes_of(&draw.pose));
            // No staging commands, offsets or jobs exist in a fused frame.
            if let Some(skin) = &self.skin {
                let job = self.storage(bytemuck::bytes_of(&[point_start, centre_start, count, 0]));
                let bindings = device.create_bind_group(
                    "Skin one instance",
                    &BindGroupLayout::from(skin.get_bind_group_layout(0)),
                    &BindGroupEntries::sequential((
                        points.as_entire_binding(),
                        poses.as_entire_binding(),
                        job.as_entire_binding(),
                        centres.as_ref().unwrap().as_entire_binding(),
                    )),
                );
                let mut pass = encoder.as_mut().unwrap().begin_compute_pass(&default());
                pass.set_pipeline(skin);
                pass.set_bind_group(0, &*bindings, &[]);
                pass.dispatch_workgroups(1, 1, 1);
                skin_jobs += 1;
            }
            let (shift, outline_color) = draw.outline.unwrap_or_default();
            let uniforms = [0, 1, 2, 3].map(|phase| {
                Draw {
                    clip_from_world,
                    world_from_local: draw.world,
                    size,
                    point_start,
                    centre_start_or_layers: if centres.is_some() {
                        centre_start
                    } else {
                        draw.layers()
                    },
                    count,
                    flags: draw.flags,
                    phase,
                    rank_start,
                    outline_shift: shift.to_array(),
                    outline_color,
                    right: right.to_array(),
                    widths: draw.widths,
                    up: up.to_array(),
                    samples: self.coverage.samples(),
                }
                .uniform(device)
            });
            let (passes, packed) = self.direct_bindings(
                &uniforms,
                centres.as_ref(),
                [points, &poses],
                [&winners, &colors],
            );
            batches.push(Batch {
                points: points.clone(),
                poses,
                count,
                params: uniforms[0].clone(),
                layers: draw.layers(),
                passes,
                packed,
            });
            rank_start += count * draw.layers();
            if centres.is_some() {
                centre_start += count;
            }
        }
        if let Some(encoder) = encoder {
            self.gpu.1.submit([encoder.finish()]);
        }
        Frame {
            size,
            centres,
            skin_jobs,
            winners,
            colors,
            batches,
        }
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

fn near_agent() -> (Vec<VoxelPoint>, Instance) {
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
    (model.points, draw)
}

#[test]
#[ignore = "requires a compute-capable adapter and RWR_DIR pointing to the vanilla installation"]
fn raster_near_agent() {
    use bevy::camera::CameraProjection;
    let (points, draw) = near_agent();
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
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn raster_depth_order_and_clear() {
    let renderer = Rasteriser::new();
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
}
