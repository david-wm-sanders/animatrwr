//! 9.4E.3. Check lane participation and blend ordering independently of
//! image quantisation. Time linked traversal and the sorting network apart.
use super::*;

fn pipeline(gpu: &RenderResources, source: String, entry: &str) -> ComputePipeline {
    let module = gpu
        .0
        .wgpu_device()
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Cooperative replay probe"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    gpu.0
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: default(),
            cache: None,
        })
}

fn output(gpu: &RenderResources, size: u64) -> Buffer {
    gpu.0.create_buffer(&BufferDescriptor {
        label: Some("Wave check"),
        size,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn signatures(gpu: &RenderResources, lanes: u32, native: u32) {
    let source = ResolveShader::wave_source(include_str!("replay.wgsl"), 256, lanes);
    let pipeline = pipeline(
        gpu,
        format!("{source}\n{}", include_str!("signatures.wgsl")),
        "signature_probe",
    );
    let lengths = 2 * lanes + 6;
    let output = output(gpu, 32 * u64::from(lengths));
    let group = bind(gpu, &pipeline, &[(4, &output)]);
    let mut e = gpu.0.create_command_encoder(&default());
    flat::dispatch(&mut e, &pipeline, &group, UVec3::new(lengths, 2, 1));
    gpu.1.submit([e.finish()]);
    let rows = words::<[u32; 4]>(gpu, &output);
    assert_eq!(count(rows.len()), 2 * lengths);
    for (i, [width, visits, shaded, signature]) in rows.into_iter().enumerate() {
        let n = count(i) / 2;
        let expected = (1..=n).fold(0_u32, |hash, draw| hash.wrapping_mul(31).wrapping_add(draw));
        assert_eq!((width, shaded, signature), (native, n, expected), "row {i}");
        let fallback = width != lanes || n > 2 * lanes;
        let extra = if fallback { n * n.div_ceil(8) } else { 0 };
        assert_eq!(visits, n.min(2 * lanes + 1) + extra);
    }
    eprintln!("wave_check,{native},{lanes},{}", 2 * lengths);
}

const JOBS: u32 = 4096;

// Interleave far and near ranks so neither half is a sorted prefix.
// Each link steps across one layer of the full job set.
fn nodes(gpu: &RenderResources, n: u32) -> Buffer {
    let mut nodes = Vec::with_capacity((JOBS * n) as usize);
    for i in 0..n {
        let rank = if i % 2 == 0 { i / 2 } else { n - 1 - i / 2 };
        for id in 0..JOBS {
            let next = if i + 1 < n {
                (i + 1) * JOBS + id + 1
            } else {
                0
            };
            nodes.push([
                0u32,
                0,
                0,
                0,
                (f32::from(u16::try_from(rank / 5).unwrap()) / 32.).to_bits(),
                rank,
                next,
                n,
            ]);
        }
    }
    gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("Interleaved mesh lists"),
        usage: BufferUsages::STORAGE,
        contents: bytemuck::cast_slice(&nodes),
    })
}

fn measure(gpu: &RenderResources, lanes: u32, pipes: &[ComputePipeline; 2], n: u32) {
    let nodes = nodes(gpu, n);
    let output = output(gpu, 8 * u64::from(JOBS * lanes));
    let groups = pipes
        .each_ref()
        .map(|p| bind(gpu, p, &[(3, &nodes), (4, &output)]));
    let mut e = gpu.0.create_command_encoder(&default());
    let queries = gpu
        .0
        .wgpu_device()
        .create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("Wave phases"),
            ty: wgpu::QueryType::Timestamp,
            count: 128,
        });
    for i in 0..40u32 {
        for leg in 0..2u32 {
            let k = (leg ^ (i % 2)) as usize;
            let index = i.saturating_sub(8) * 4 + leg * 2;
            if i >= 8 {
                e.write_timestamp(&queries, index);
            }
            flat::dispatch(&mut e, &pipes[k], &groups[k], UVec3::new(JOBS, 1, 1));
            if i >= 8 {
                e.write_timestamp(&queries, index + 1);
            }
        }
    }
    // Check the final sort, including both sides of the merge.
    flat::dispatch(&mut e, &pipes[1], &groups[1], UVec3::new(JOBS, 1, 1));
    gpu.1.submit([e.finish()]);
    let ticks = timing::clock::read_ticks(gpu, &queries);
    let period = f64::from(gpu.1.get_timestamp_period()) / 1000.;
    for (i, t) in ticks.as_chunks::<2>().0.iter().enumerate() {
        let elapsed = f64::from(u32::try_from(t[1] - t[0]).unwrap()) * period;
        eprintln!("wave_part,{n},{},{elapsed:.4}", (i % 2) ^ ((i / 2) % 2));
    }
    for (i, row) in words::<[u32; 2]>(gpu, &output).into_iter().enumerate() {
        for (half, rank) in row.into_iter().enumerate() {
            let pos = count(i) % lanes + count(half) * lanes;
            if pos < n {
                assert_eq!(rank, pos);
            }
        }
    }
}

#[test]
#[ignore = "Supervised subgroup replay order, fallback and isolated GPU costs"]
fn verify_bevy_waves() {
    configured_case(setup, |app| {
        app.update();
        let gpu = &app
            .sub_app(RenderApp)
            .world()
            .resource::<Host>()
            .pipes
            .renderer
            .gpu;
        let width = ResolveShader::wave_width(&gpu.0).expect("fixed subgroup width");
        signatures(gpu, width, width);
        if width >= 32 {
            signatures(gpu, width / 2, width);
        }
        let source = ResolveShader::wave_source(include_str!("waves.wgsl"), 256, width);
        let pipes =
            ["gather_probe", "sort_probe"].map(|entry| pipeline(gpu, source.clone(), entry));
        for n in [9, 16, 32, 35, 64].into_iter().filter(|&n| n <= 2 * width) {
            measure(gpu, width, &pipes, n);
        }
    });
}
