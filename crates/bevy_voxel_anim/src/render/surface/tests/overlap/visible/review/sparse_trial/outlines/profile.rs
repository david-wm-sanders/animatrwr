//! Standalone GPU intervals on one frozen extraction. Commands share a
//! submission. Resolve timestamps only after a block has completed.
use super::*;

const FRAMES: u32 = 48;
const STAMPS: u32 = 6;
const BYTES: u64 = (FRAMES * STAMPS) as u64 * 8;

pub(super) struct Probe {
    kernels: [(ComputePipeline, BindGroup); 2],
    extent: UVec3,
    pub(super) output: Buffer,
}

fn shader() -> String {
    compact::shader_source() + "\n" + include_str!("neighbours.wgsl")
}

impl Probe {
    pub(super) fn new(world: &World, surface: &Surface) -> Self {
        let device = world.resource::<RenderDevice>();
        let pool = surface.scratch.pool.as_ref().unwrap();
        let output = device.create_buffer(&BufferDescriptor {
            label: Some("read probe checksums"),
            size: pool.bytes / 2,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let table = (0..surface.fades.len())
            .map(surface.frame(world).jobs())
            .collect::<Vec<_>>();
        let jobs = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("frozen lookup jobs"),
            contents: bytemuck::cast_slice(&table),
            usage: BufferUsages::STORAGE,
        });
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("neighbour lookup cost"),
            source: ShaderSource::Wgsl(shader().into()),
        });
        let kernels = [0., 1.].map(|neighbours| {
            let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &module,
                entry_point: Some("sample_neighbours"),
                compilation_options: PipelineCompilationOptions {
                    constants: &[
                        ("STORAGE_SIDE", f64::from(TILE)),
                        ("NEIGHBOURS", neighbours),
                    ],
                    ..default()
                },
                cache: None,
            });
            let group = device.create_bind_group(
                "read sparse surface",
                &pipeline.get_bind_group_layout(0).into(),
                &DynamicBindGroupEntries::new_with_indices((
                    (8, output.as_entire_binding()),
                    (9, jobs.as_entire_binding()),
                    (11, pool.slots.as_entire_binding()),
                    (13, surface.scratch.winners.as_entire_binding()),
                )),
            );
            (pipeline, group)
        });
        let extent = table
            .iter()
            .map(|words| sparse::extent(words[0], TILE))
            .fold(UVec2::ZERO, UVec2::max)
            .extend(u32::try_from(table.len()).unwrap());
        Self {
            kernels,
            extent,
            output,
        }
    }

    pub(super) fn dispatch(&self, encoder: &mut CommandEncoder, neighbours: bool) {
        let (kernel, group) = &self.kernels[usize::from(neighbours)];
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(kernel);
        pass.set_bind_group(0, &**group, &[]);
        pass.dispatch_workgroups(self.extent.x, self.extent.y, self.extent.z);
    }
}

fn results(world: &World, set: &wgpu::QuerySet, label: &str, reverse: bool) {
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let output = device.create_buffer(&BufferDescriptor {
        label: Some("outline GPU spans"),
        size: BYTES,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.resolve_query_set(set, 0..FRAMES * STAMPS, &output, 0);
    queue.submit([encoder.finish()]);
    let stamps = read::<u64>(world, &output, BYTES);
    let scale = f64::from(queue.get_timestamp_period()) / 1e6;
    let (first, second) = if reverse {
        ("cross", "centre")
    } else {
        ("centre", "cross")
    };
    for (name, start, end) in [
        ("direct", 0, 1),
        ("gather", 1, 2),
        ("order", 2, 3),
        ("surface", 1, 3),
        (first, 3, 4),
        (second, 4, 5),
    ] {
        let mut ms = stamps
            .as_chunks::<{ STAMPS as usize }>()
            .0
            .iter()
            .map(|row| {
                assert!(row[end] > row[start]);
                f64::from(u32::try_from(row[end] - row[start]).unwrap()) * scale
            })
            .collect::<Vec<_>>();
        assert_eq!(ms.len(), FRAMES as usize);
        report(name, label, &mut ms);
    }
}

pub(super) fn measure(app: &mut App, surface: &Surface, reference: &Reference) {
    supervision::admit_timing(app, "outline timings").unwrap();
    app.update();
    let world = app.sub_app(RenderApp).world();
    let probe = Probe::new(world, surface);
    let device = world.resource::<RenderDevice>().wgpu_device();
    assert!(
        device.features().contains(
            WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS
        )
    );
    let set = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("Plan 33"),
        ty: wgpu::QueryType::Timestamp,
        count: FRAMES * STAMPS,
    });
    // Bracket the manual submissions with completed Bevy updates. The
    // supervisor observes real frames. No update enters a GPU interval.
    memory_readings(app, "before");
    // Reverse the lookup order independently of the billboard layer count.
    for (block, main) in [false, true, true, false].into_iter().enumerate() {
        select(app, main);
        let reverse = block >= 2;
        let world = app.sub_app(RenderApp).world();
        let queue = world.resource::<RenderQueue>();
        let device = world.resource::<RenderDevice>();
        for i in 0..FRAMES + 12 {
            let mut encoder = device.create_command_encoder(&default());
            let mark = |encoder: &mut CommandEncoder, offset: u32| {
                if i >= 12 {
                    encoder.write_timestamp(&set, (i - 12) * STAMPS + offset);
                }
            };
            mark(&mut encoder, 0);
            reference.draw(world, &mut encoder, None);
            mark(&mut encoder, 1);
            surface.gather(world, &mut encoder);
            mark(&mut encoder, 2);
            surface.order(world, &mut encoder);
            mark(&mut encoder, 3);
            probe.dispatch(&mut encoder, reverse);
            mark(&mut encoder, 4);
            probe.dispatch(&mut encoder, !reverse);
            mark(&mut encoder, 5);
            queue.submit([encoder.finish()]);
            device.poll(driver::readback_wait()).unwrap();
        }
        let pool = surface.scratch.pool.as_ref().unwrap();
        assert!((1..=pool.capacity).contains(&count(world, pool)));
        results(world, &set, &format!("{block},{main}"), reverse);
    }
    app.update();
    memory_readings(app, "after");
}

#[test]
fn neighbour_probe_uses_the_compact_reader() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
