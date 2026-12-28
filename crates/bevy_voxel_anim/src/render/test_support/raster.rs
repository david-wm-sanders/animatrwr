//! Reference compute rasteriser for coverage checks and historical comparisons.
//! No viewer or render graph. Read back winners after all layers have competed.
pub mod hardware;

use super::shader::{SKIN_CENTRES, kernel};
use crate::{
    point_buffer::pack_points,
    point_pool::tests::{new_device, read_buffer},
};
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayout, Buffer, BufferInitDescriptor,
            BufferUsages, ComputePipeline,
        },
        renderer::RenderDevice,
        settings::RenderResources,
    },
};
use bevy_rwr_assets::{MAX_BONES, VoxelPoint};
use gpu_benchmark::supervision;
use std::ops::Range;

// Direct cargo test runs remain available. Under the supervisor, admit the
// device before creating targets and acknowledge both readback boundaries.
pub(in crate::render) fn with_gpu(check: impl FnOnce(RenderResources)) {
    let gpu = new_device();
    if std::env::var_os("RWR_GPU_GUARD").is_none() {
        return check(gpu);
    }
    let mut app = super::supervised_with(&gpu, |_| {});
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    supervision::admit_timing(&mut app, "raster-coverage").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    check(gpu);
    app.update();
    supervision::boundary(&mut app, "after").unwrap();
}

pub const RASTER: &str = include_str!("raster/raster.wesl");

#[derive(Clone)]
pub struct Instance {
    pub page: usize,
    pub points: Range<usize>,
    pub pose: [Mat4; MAX_BONES],
    pub world: Mat4,
    pub flags: u32,
    pub outline: Option<(Vec3, u32)>,
    pub widths: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Depth,
    Owner,
    Resolve,
    Project,
    Packed,
}

impl Instance {
    pub fn layers(&self) -> u32 {
        if self.outline.is_some() { 2 } else { 1 }
    }

    pub fn new(points: Range<usize>) -> Self {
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
pub struct Draw {
    pub clip_from_world: Mat4,
    pub world_from_local: Mat4,
    pub size: UVec2,
    pub point_start: u32,
    pub centre_start_or_layers: u32,
    pub count: u32,
    pub flags: u32,
    pub phase: u32,
    pub rank_start: u32,
    pub outline_shift: [f32; 3],
    pub outline_color: u32,
    pub right: [f32; 3],
    pub widths: u32,
    pub up: [f32; 3],
    pub samples: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Pixel {
    pub depth: f32,
    pub owner: u32,
    pub color: u32,
}

impl Draw {
    pub fn uniform(self, device: &RenderDevice) -> Buffer {
        device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::bytes_of(&self),
        })
    }
}

// Reserve zero for background. Reject an unrepresentable draw before
// allocating buffers or narrowing the dispatch dimensions.
pub fn end_rank(start: u32, count: u32, layers: u32) -> Option<u32> {
    start.checked_add(count.checked_mul(layers)?)
}

// Centre mode preserves the isolated Stage 3 kernel. The billboard kernel
// uses the camera basis in world space, independent of character scale.
#[derive(Clone, Copy)]
pub enum Coverage {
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

    pub fn samples(self) -> u32 {
        match self {
            Self::Centre => 1,
            Self::Billboards { samples, .. } => {
                assert!(matches!(samples, 1 | 4));
                samples
            }
        }
    }
}

pub fn bind(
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
pub struct Rasteriser {
    pub coverage: Coverage,
    pub gpu: RenderResources,
    pub skin: Option<ComputePipeline>,
    raster: ComputePipeline,
    pub packed: Option<ComputePipeline>,
}

pub struct Batch {
    pub points: Buffer,
    pub poses: Buffer,
    pub count: u32,
    pub params: Buffer,
    pub layers: u32,
    pub passes: [BindGroup; 4],
    packed: Option<BindGroup>,
}

pub struct Frame {
    pub size: UVec2,
    pub centres: Option<Buffer>,
    pub skin_jobs: u32,
    pub winners: Buffer,
    pub colors: Buffer,
    pub batches: Vec<Batch>,
}

impl Frame {
    pub fn staged_centres(&self) -> &Buffer {
        self.centres
            .as_ref()
            .expect("this reference requires staged skinning")
    }

    pub fn clear(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.clear_buffer(&self.winners, 0, None);
        encoder.clear_buffer(&self.colors, 0, None);
    }

    pub fn read(&self, gpu: &RenderResources) -> Vec<Pixel> {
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
    pub fn new() -> Self {
        Self::with_coverage(Coverage::Centre)
    }

    pub fn with_coverage(coverage: Coverage) -> Self {
        Self::build(coverage, false)
    }

    pub fn build(coverage: Coverage, fused: bool) -> Self {
        Self::on_device(coverage, fused, new_device())
    }

    pub fn on_device(coverage: Coverage, fused: bool, gpu: RenderResources) -> Self {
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

    pub fn dispatch(&self, encoder: &mut wgpu::CommandEncoder, frame: &Frame, phase: Phase) {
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

    pub fn run(&self, frame: &Frame, packed: bool) -> Vec<Pixel> {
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

    pub fn render(
        &self,
        size: UVec2,
        camera: Mat4,
        pages: &[&[VoxelPoint]],
        draws: &[Instance],
    ) -> Vec<Pixel> {
        let frame = self.prepare(size, camera, pages, draws);
        self.verified(&frame)
    }

    pub fn verified(&self, frame: &Frame) -> Vec<Pixel> {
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

    pub fn storage(&self, contents: &[u8]) -> Buffer {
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

    pub fn prepare(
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

pub fn near_agent() -> (Vec<VoxelPoint>, Instance) {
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
