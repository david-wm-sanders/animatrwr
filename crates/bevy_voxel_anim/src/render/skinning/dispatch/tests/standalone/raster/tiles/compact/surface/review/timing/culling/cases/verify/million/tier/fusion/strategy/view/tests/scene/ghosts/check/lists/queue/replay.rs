//! Plan 25, 9.4E.1. Check traversal work separately from real capture
//! timings. Instrument the shader's comparator only in this isolated probe.
use super::*;
use bevy_msaa_oit::experimental::QueueReplay;

pub(super) fn selected() -> Option<QueueReplay> {
    let width = std::env::var("RWR_REPLAY_WIDTH").ok()?;
    assert!(std::env::var_os("RWR_FRONT_REPLAY").is_none());
    Some(match width.as_str() {
        "1" => QueueReplay::Single,
        "4" => QueueReplay::Four,
        "8" => QueueReplay::Eight,
        _ => panic!("expected RWR_REPLAY_WIDTH=1, 4 or 8"),
    })
}

pub(super) fn queue() -> Option<bevy_msaa_oit::experimental::DeepQueue> {
    let jobs = std::env::var("RWR_DEEP_JOBS").ok()?;
    assert_eq!(selected(), Some(QueueReplay::Eight));
    Some(bevy_msaa_oit::experimental::DeepQueue {
        cooperative: std::env::var_os("RWR_DEEP_WAVE").is_some(),
        capacity: jobs.parse().unwrap(),
        bind: |world, id, layout| bindings(world, world.get::<Ghosts>(id).unwrap(), layout),
        evidence: None,
    })
}

const LENGTHS: u32 = 66;

fn probe(gpu: &RenderResources, replay: QueueReplay, width: u32) {
    let shader = ResolveShader::mixed_source(include_str!("replay.wgsl"), 256, replay);
    let comparator = "fn before(a: Key, b: Key) -> bool {";
    assert_eq!(shader.matches(comparator).count(), 1);
    let src = shader.replace(comparator, &format!("{comparator} comparisons++;"));
    let module = gpu
        .0
        .wgpu_device()
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Instrumented replay"),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
    let pipeline = gpu
        .0
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Replay work counters"),
            layout: None,
            module: &module,
            entry_point: Some("probe"),
            compilation_options: default(),
            cache: None,
        });
    let output = gpu.0.create_buffer(&BufferDescriptor {
        label: Some("Replay counters and ordered signatures"),
        size: 2 * 16 * u64::from(LENGTHS),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = bind(gpu, &pipeline, &[(4, &output)]);
    let mut encoder = gpu.0.create_command_encoder(&default());
    flat::dispatch(&mut encoder, &pipeline, &group, UVec3::new(LENGTHS, 2, 1));
    gpu.1.submit([encoder.finish()]);
    let rows = words::<[u32; 4]>(gpu, &output);
    assert_eq!(count(rows.len()), LENGTHS * 2);
    for (i, [visits, comparisons, shaded, signature]) in rows.into_iter().enumerate() {
        let n = count(i) / 2;
        let expected = (1..=n).fold(0_u32, |hash, draw| hash.wrapping_mul(31).wrapping_add(draw));
        assert_eq!((shaded, signature), (n, expected), "{replay:?} row {i}");
        let scans = if width == 1 { n + 1 } else { n.div_ceil(width) };
        assert_eq!(visits, if n <= 8 { n } else { 9 + n * scans });
        if n > 8 {
            let eligible: u32 = (0..scans).map(|pass| n - pass * width).sum();
            // Single selection skips comparison with the first eligible
            // key of each productive scan. Grouped insertion uses all slots.
            let selection = if width == 1 {
                eligible - n
            } else {
                width * eligible
            };
            assert_eq!(comparisons, n * scans + selection);
        }
        eprintln!("replay_work,{width},{n},{},{visits},{comparisons}", i % 2);
    }
}

#[test]
#[ignore = "supervised GPU replay traversal and tie-order probe"]
fn verify_bevy_replay() {
    configured_case(setup, |app| {
        app.update();
        let gpu = &app
            .sub_app(RenderApp)
            .world()
            .resource::<Host>()
            .pipes
            .renderer
            .gpu;
        for (replay, width) in [
            (QueueReplay::Single, 1),
            (QueueReplay::Four, 4),
            (QueueReplay::Eight, 8),
        ] {
            probe(gpu, replay, width);
        }
    });
}
