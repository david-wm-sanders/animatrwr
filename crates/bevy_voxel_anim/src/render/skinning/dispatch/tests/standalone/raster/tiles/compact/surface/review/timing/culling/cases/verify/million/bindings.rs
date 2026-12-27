//! 8B.6b. One resident page and view, with the same dispatch per actor as
//! fresh projection. A binding covers only its Draw, never the whole buffer.
use super::*;

struct Slots {
    bytes: Vec<u8>,
    stride: usize,
    initial: bool,
}

impl Slots {
    fn new(actors: usize, alignment: u32) -> Self {
        let stride = size_of::<Draw>().next_multiple_of(alignment as usize);
        Self {
            bytes: vec![0; actors * stride],
            stride,
            initial: true,
        }
    }

    // Keep padding zero and include it in contiguous writes. The first
    // frame uploads even a draw whose bytes happen to be all zero.
    fn update(
        &mut self,
        draws: impl ExactSizeIterator<Item = Draw>,
        mut write: impl FnMut(usize, &[u8]),
    ) {
        assert_eq!(draws.len() * self.stride, self.bytes.len());
        let mut start = None;
        for (slot, draw) in draws.enumerate() {
            let offset = slot * self.stride;
            let value = bytemuck::bytes_of(&draw);
            let dst = &mut self.bytes[offset..offset + value.len()];
            if self.initial || dst != value {
                dst.copy_from_slice(value);
                start.get_or_insert(offset);
            } else if let Some(first) = start.take() {
                write(first, &self.bytes[first..offset]);
            }
        }
        if let Some(first) = start {
            write(first, &self.bytes[first..]);
        }
        self.initial = false;
    }
}

pub(super) struct Persistent {
    slots: Slots,
    pipeline: ComputePipeline,
    buffer: Buffer,
    groups: Vec<(BindGroup, u32)>,
    writes: usize,
    uploaded: usize,
}

impl Persistent {
    pub(super) fn new(pipes: &Pipelines, scratch: &Scratch, draws: &[Instance]) -> Self {
        Self::with_counts(pipes, scratch, draws, None)
    }

    pub(super) fn with_counts(
        pipes: &Pipelines,
        scratch: &Scratch,
        draws: &[Instance],
        counts: Option<&ProjectCount>,
    ) -> Self {
        let device = &pipes.renderer.gpu.0;
        let limits = device.limits();
        let slots = Slots::new(draws.len(), limits.min_uniform_buffer_offset_alignment);
        // The current page already reserves 1 MiB for uniforms and bookkeeping.
        assert!(slots.bytes.len() <= 512 * 1024);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("Projection slots"),
            size: slots.bytes.len() as u64,
            mapped_at_creation: false,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });
        let pipeline = counts.map_or(&pipes.project[0], |c| &c.pipeline);
        let layout = BindGroupLayout::from(pipeline.get_bind_group_layout(0));
        let groups = draws
            .iter()
            .enumerate()
            .map(|(slot, draw)| {
                let binding = wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: (slot * slots.stride) as u64,
                    size: wgpu::BufferSize::new(size_of::<Draw>() as u64),
                };
                let mut entries = vec![wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(binding),
                }];
                let inputs = [
                    (1, &scratch.centres),
                    (2, &scratch.points),
                    (3, &scratch.records[0]),
                ];
                let extra = counts.into_iter().flat_map(|c| c.inputs);
                entries.extend(inputs.into_iter().chain(extra).map(|(binding, buf)| {
                    wgpu::BindGroupEntry {
                        binding,
                        resource: buf.as_entire_binding(),
                    }
                }));
                let group = device.create_bind_group("Projection actor", &layout, &entries);
                (group, count(draw.points.len()).div_ceil(THREADS))
            })
            .collect();
        Self {
            slots,
            pipeline: pipeline.clone(),
            buffer,
            groups,
            writes: 0,
            uploaded: 0,
        }
    }

    pub(super) fn project(
        &mut self,
        pipes: &Pipelines,
        scratch: &Scratch,
        scene: &Scene,
        replay: &mut Replay,
    ) {
        // Case::scene requires all draws visible. Geometry, order and
        // scratch bindings stay fixed for the lifetime of this page.
        assert_eq!(scene.views.len(), 1);
        let camera = &scene.views[0].camera;
        let params = scene.draws.iter().enumerate().map(|(i, draw)| {
            // These projectors do not use the mask word. Keep the page-local
            // directory slot there for the optional count step.
            scratch.projection_draw(camera, i, draw, count(i))
        });
        self.slots.update(params, |offset, data| {
            pipes
                .renderer
                .gpu
                .1
                .write_buffer(&self.buffer, offset as u64, data);
            self.writes += 1;
            self.uploaded += data.len();
        });
        replay.bytes += self.buffer.size() + scratch.records[0].size();
        queue_projection(
            replay,
            self.pipeline.clone(),
            self.groups.clone(),
            Vec::new(),
            1,
            scratch.layers,
        );
    }

    pub(super) fn report(&self, motion: Motion) {
        let frames = WARM + 2 * N;
        let actors = self.groups.len();
        let (writes, slots) = match motion {
            Motion::Fixed => (1, actors),
            Motion::Camera => (frames, frames * actors),
            Motion::Actor => (frames, actors + frames - 1),
        };
        assert_eq!(self.writes, writes);
        assert_eq!(self.uploaded, slots * self.slots.stride);
        eprintln!(
            "slots,{actors},{},{},{}",
            self.slots.stride, self.writes, self.uploaded
        );
    }
}

#[test]
fn aligned_slots_coalesce_adjacent_changes_and_skip_unchanged_draws() {
    use bytemuck::Zeroable;
    let mut slots = Slots::new(5, 256);
    let mut draws = [Draw::zeroed(); 5];
    let mut upload = |draws: &[Draw]| {
        let mut spans = Vec::new();
        slots.update(draws.iter().copied(), |offset, data| {
            spans.push((offset, data.len()));
            for (index, row) in data.as_chunks::<256>().0.iter().enumerate() {
                let expected = &draws[offset / 256 + index];
                assert_eq!(&row[..size_of::<Draw>()], bytemuck::bytes_of(expected));
                assert!(row[size_of::<Draw>()..].iter().all(|&b| b == 0));
            }
        });
        spans
    };
    assert_eq!(upload(&draws), [(0, 1280)]);
    assert_eq!(upload(&draws), []);
    for i in [1, 2, 4] {
        draws[i].world_from_local = Mat4::IDENTITY;
    }
    assert_eq!(upload(&draws), [(256, 512), (1024, 256)]);
    for draw in &mut draws {
        draw.clip_from_world = Mat4::IDENTITY;
    }
    assert_eq!(upload(&draws), [(0, 1280)]);
}
