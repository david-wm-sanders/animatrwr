//! Separate dispatch overhead from capture and the shared fragment pool.
//! Every series writes the same 256 × 256 × 4 words, once per invocation.
use super::*;

const STORE: &str = "
@group(0) @binding(0) var<storage, read_write> samples: array<u32>;

@compute @workgroup_size(8,8,1)
fn store_sample(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + 16u * id.y + 256u * id.z;
    samples[i] = i + 1u;
}
";

fn replay<'a>(
    gpu: &RenderResources,
    pipeline: &'a ComputePipeline,
    n: u32,
    indirect: bool,
) -> timing::Replay<'a> {
    let args = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("Queue dispatch control"),
        usage: BufferUsages::INDIRECT,
        contents: bytemuck::cast_slice(&vec![[2u32, 2, 1024 / n, 0]; n as usize]),
    });
    let size = 256 * 256 * 4 * 4;
    let stride = size / u64::from(n);
    let output = gpu.0.create_buffer(&BufferDescriptor {
        label: Some("Dispatch control samples"),
        size,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut replay = timing::Replay {
        outputs: vec![output.clone()],
        calls: n,
        bytes: size + args.size(),
        ..default()
    };
    for i in 0..u64::from(n) {
        let group = gpu.0.create_bind_group(
            "Dispatch control",
            &pipeline.get_bind_group_layout(0).into(),
            &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &output,
                    offset: i * stride,
                    size: wgpu::BufferSize::new(stride),
                }),
            }],
        );
        let commands = args.clone();
        replay.labels.push(timing::RESOLVE);
        replay.steps.push(Box::new(move |encoder, stamp| {
            {
                let mut pass = encoder.begin_compute_pass(&default());
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &*group, &[]);
                if indirect {
                    pass.dispatch_workgroups_indirect(&commands, i * 16);
                } else {
                    pass.dispatch_workgroups(2, 2, 1024 / n);
                }
            }
            stamp(encoder);
        }));
    }
    replay
}

#[test]
#[ignore = "Requires the supervised GPU harness and timestamp queries"]
fn profile_queue_dispatches() {
    configured_case(setup, |app| {
        let gpu = app
            .sub_app(RenderApp)
            .world()
            .resource::<Host>()
            .pipes
            .renderer
            .gpu
            .clone();
        let pipeline = kernel(&gpu, STORE, "store_sample", None);
        for n in [8, 4, 2, 1] {
            let direct = replay(&gpu, &pipeline, n, false);
            let indirect = replay(&gpu, &pipeline, n, true);
            let a = ("direct", std::slice::from_ref(&direct));
            let b = ("indirect", std::slice::from_ref(&indirect));
            timing::measure(app, &gpu, &format!("dispatch{n}"), &[a, b, b, a]);
            for trial in [&direct, &indirect] {
                let data = flat::words(&gpu, &trial.outputs[0]);
                assert_eq!(data.len(), 256 * 256 * 4);
                assert!(
                    data.chunks_exact(data.len() / n as usize)
                        .all(|slice| slice.iter().copied().eq(1..=count(slice.len())))
                );
            }
        }
    });
}
