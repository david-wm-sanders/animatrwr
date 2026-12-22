//! Pair 8 and 16 pixel tiles at the same node budget. GPU timestamps
//! bracket all scissored passes, scratch transitions, rejection and blend.
//! Measure host binning and serial completion separately.
use super::*;
use std::time::Instant;

pub(super) fn run(trial: &Tiled, mid: f32, descending: bool, completed: &mut impl FnMut()) {
    assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
    let world = trial.view.world;
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let gpu = device.wgpu_device();
    assert!(gpu.features().contains(
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    ));
    let queries = gpu.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("tile batch"),
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });
    let result = device.create_buffer(&BufferDescriptor {
        label: Some("timing and frame status"),
        size: 24,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let panes = layers(mid, false);
    let inputs = trial.prepare(&scene(&panes), true);
    let small = Batch::new(trial, 8, Layout::Samples);
    let large = Batch::new(trial, 16, Layout::Samples);
    let masked = Batch::new(trial, 16, Layout::Masks);
    let masked_small = Batch::new(trial, 8, Layout::Masks);
    let mut pairs = [
        ("aa", [&large, &large]),
        ("samples", [&small, &large]),
        ("masks", [&masked_small, &masked]),
        ("layout", [&large, &masked]),
    ];
    if descending {
        pairs.reverse();
    }
    for (name, arms) in pairs {
        for pair in 0..60 {
            for pos in 0..2 {
                let index = (pos + pair) % 2;
                let batch = arms[index];
                let start = Instant::now();
                let plan = batch.prepare(trial, &panes, &inputs, BASE);
                let setup = start.elapsed().as_nanos();
                let mut encoder = device.create_command_encoder(&default());
                encoder.write_timestamp(&queries, 0);
                batch.record(trial, &mut encoder, &plan, None);
                encoder.write_timestamp(&queries, 1);
                encoder.resolve_query_set(&queries, 0..2, &result, 0);
                encoder.copy_buffer_to_buffer(&batch.heads, batch.heads.size() - 8, &result, 16, 8);
                queue.submit([encoder.finish()]);
                let stamps = read::<u64>(world, &result, 24);
                let total = start.elapsed().as_nanos();
                completed();
                assert_eq!(stamps[2] >> 32, 0, "rejected timing");
                assert!(stamps[1] > stamps[0]);
                if pair >= 12 {
                    let elapsed = f64::from(u32::try_from(stamps[1] - stamps[0]).unwrap())
                        * f64::from(queue.get_timestamp_period());
                    eprintln!("batch_ns,{name},{pair},{index},{elapsed},{setup},{total}");
                }
            }
        }
    }
}
