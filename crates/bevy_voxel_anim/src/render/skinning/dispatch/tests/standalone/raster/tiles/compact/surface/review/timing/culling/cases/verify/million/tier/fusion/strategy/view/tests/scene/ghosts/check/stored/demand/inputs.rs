//! Gather independent Stage 8 outputs into a single read-only binding.
//! Offsets are words. Copy on the GPU, retaining no producer handles.
use super::*;
use crate::render::skinning::dispatch::tests::standalone::raster::tiles::compact as flat;

const TRACE_BYTES: u64 = 16 * (64 + 4 * 64 * groups::RECORD as u64);

fn sources(state: &State) -> [&Buffer; 5] {
    let runner = &state.runner;
    let [heads, sums, ids, paint] = runner.stream.live.replay_inputs();
    [&runner.scratch.records[0], heads, sums, ids, paint]
}

impl Demand {
    pub(super) fn freeze(world: &World, states: &[State], dir: Directory) -> Self {
        let rows: Vec<_> = states
            .iter()
            .map(|s| (sources(s), s.runner.stream.live.relative_bins()))
            .collect();
        let result = Self::pack(world, EXTENT, dir, &rows, true);
        let bytes = result.inputs.size();
        let index = result.offsets.size() + result.regions.size();
        let transparent = result.audit(world, states);
        eprintln!("regenerated,{},{bytes},{index},{transparent}", states.len());
        result
    }

    // Both producers publish the same immutable replay layout. Only the
    // stored oracle needs extra validation bindings and a trace allocation.
    pub(super) fn pack(
        world: &World,
        size: UVec2,
        dir: Directory,
        rows: &[([&Buffer; 5], bool)],
        traced: bool,
    ) -> Self {
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        let shared = &world.resource::<budget::Account>().shared;
        let limits = gpu.0.limits();
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let (offsets, mut regions) = dir.flatten();
        if regions.is_empty() {
            regions.push(bytemuck::Zeroable::zeroed());
        }
        let index = size_of_val(offsets.as_slice()) as u64 + size_of_val(regions.as_slice()) as u64;
        let bytes = (20 * rows.len() as u64
            + rows
                .iter()
                .flat_map(|(sources, _)| sources)
                .map(|b| b.size())
                .sum::<u64>())
        .max(20);
        assert!(index.max(bytes) <= binding);
        let directory = shared.stored(size, 0, index, 0).unwrap();
        // Reserve audit counters and one rank word per cloud until comparison completes.
        let lease = shared
            .auxiliary(
                bytes
                    + if traced {
                        TRACE_BYTES + 16 + 4 * rows.len() as u64
                    } else {
                        0
                    },
            )
            .unwrap();
        let upload = |contents| {
            gpu.0.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("On-demand directory"),
                contents,
                usage: BufferUsages::STORAGE,
            })
        };
        let inputs = writable(gpu, bytes);
        let mut encoder = gpu.0.create_command_encoder(&default());
        let mut table = Vec::new();
        let mut offset = 20 * rows.len() as u64;
        for &(buffers, relative) in rows {
            let mut row = buffers.map(|src| {
                let at = u32::try_from(offset / 4).unwrap();
                encoder.copy_buffer_to_buffer(src, 0, &inputs, offset, src.size());
                offset += src.size();
                at
            });
            if !relative {
                row[2] = 0;
            }
            table.push(row);
        }
        if !table.is_empty() {
            gpu.1.write_buffer(&inputs, 0, bytemuck::cast_slice(&table));
        }
        gpu.1.submit([encoder.finish()]);
        Self {
            offsets: upload(bytemuck::cast_slice(&offsets)),
            regions: upload(bytemuck::cast_slice(&regions)),
            inputs,
            trace: traced.then(|| writable(gpu, TRACE_BYTES)),
            _inputs: lease,
            _directory: directory,
            mixed: default(),
        }
    }

    // The comparison kernel has no access to mesh nodes. Check each
    // per-instance key before sorting, including the raw one-based owner
    // behind zero alpha. A single four-counter readback covers the view.
    fn audit(&self, world: &World, states: &[State]) -> u32 {
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        let pipeline = &world.resource::<Probe>().compare;
        let mut encoder = gpu.0.create_command_encoder(&default());
        let errors = writable(gpu, 16);
        for (i, state) in states.iter().enumerate() {
            let rank = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
                label: None,
                contents: &count(i).to_le_bytes(),
                usage: BufferUsages::STORAGE,
            });
            let stream = &state.runner.stream;
            let group = bind(
                gpu,
                pipeline,
                &[
                    (0, &self.inputs),
                    (1, &stream.live.opaque_depth),
                    (2, stream.live.raw_winners()),
                    (3, &stream.saved),
                    (4, &rank),
                    (5, &errors),
                ],
            );
            flat::dispatch(&mut encoder, pipeline, &group, UVec3::new(32, 32, 4));
        }
        gpu.1.submit([encoder.finish()]);
        let counts = words::<u32>(gpu, &errors);
        assert_eq!(
            &counts[..3],
            &[0, 0, 0],
            "raw owner/depth, Standard depth, linear RGBA"
        );
        counts[3]
    }
}
