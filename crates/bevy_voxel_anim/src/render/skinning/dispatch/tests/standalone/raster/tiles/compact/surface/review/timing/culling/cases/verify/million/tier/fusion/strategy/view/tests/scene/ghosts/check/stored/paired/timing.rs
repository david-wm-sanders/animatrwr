use super::*;
use bevy_msaa_oit::experimental::BatchPoint;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Phase {
    Begin,
    Produced,
    Shaded,
    Filtered,
    Gathered,
    Packed,
    Resolve,
    Resolved,
    Blend,
    Done,
}

#[derive(Resource)]
pub(super) struct Stamp {
    queries: wgpu::QuerySet,
    phases: Mutex<Vec<Phase>>,
}
impl Stamp {
    fn begin(world: &mut World) {
        let queries = world
            .resource::<RenderDevice>()
            .wgpu_device()
            .create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("Matched replay"),
                ty: wgpu::QueryType::Timestamp,
                count: 2048,
            });
        world.insert_resource(Self {
            queries,
            phases: default(),
        });
        world.insert_resource(BatchObserver(|world, e, point| {
            Self::mark(
                world,
                e,
                match point {
                    BatchPoint::Resolve => Phase::Resolve,
                    BatchPoint::Resolved => Phase::Resolved,
                    BatchPoint::Blend => Phase::Blend,
                    BatchPoint::Done => Phase::Done,
                },
            );
        }));
    }
    pub(super) fn mark(world: &World, e: &mut CommandEncoder, phase: Phase) {
        if let Some(clock) = world.get_resource::<Self>() {
            let mut phases = clock.phases.lock().unwrap();
            let slot = count(phases.len());
            assert!(slot < clock.queries.count());
            e.write_timestamp(&clock.queries, slot);
            phases.push(phase);
        }
    }
    fn finish(world: &mut World, label: &str, frames: usize) {
        world.remove_resource::<BatchObserver>().unwrap();
        let clock = world.remove_resource::<Self>().unwrap();
        let phases = clock.phases.into_inner().unwrap();
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        let result = gpu.0.create_buffer(&BufferDescriptor {
            label: None,
            size: phases.len() as u64 * 8,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.0.create_command_encoder(&default());
        encoder.resolve_query_set(&clock.queries, 0..count(phases.len()), &result, 0);
        gpu.1.submit([encoder.finish()]);
        let ticks = words::<u64>(gpu, &result);
        let mut rows = Vec::new();
        let mut totals = [0.; 8];
        let mut open = false;
        for (index, phase) in phases.into_iter().enumerate() {
            let col = match phase {
                Phase::Begin => {
                    assert!(!open);
                    open = true;
                    continue;
                }
                Phase::Produced => 0,
                Phase::Shaded => 1,
                Phase::Filtered => 2,
                Phase::Gathered => 3,
                Phase::Packed => 4,
                Phase::Resolve | Phase::Blend => 5,
                Phase::Resolved => 6,
                Phase::Done => 7,
            };
            assert!(open);
            let elapsed = ticks[index].checked_sub(ticks[index - 1]).unwrap();
            totals[col] += f64::from(u32::try_from(elapsed).unwrap())
                * f64::from(gpu.1.get_timestamp_period())
                / 1000.;
            if phase == Phase::Done {
                rows.push(totals);
                totals = [0.; 8];
                open = false;
            }
        }
        assert!(!open);
        assert_eq!(rows.len(), frames);
        for row in rows {
            eprintln!("matched_gpu,{label},{}", values(&row));
        }
    }
}

fn values(row: &[f64]) -> String {
    row.iter()
        .map(|us| format!("{us:.4}"))
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn window(
    app: &mut App,
    id: Entity,
    label: &str,
    mode: Mode,
    profile: bool,
    frames: usize,
) {
    // Reset the animation clock after warm-up. A frozen window always
    // follows a rebuild at zero, even immediately after a moving pair.
    {
        let world = app.sub_app(RenderApp).world();
        let mut pair = world.get::<Matched>(id).unwrap().0.lock().unwrap();
        pair.step = 0;
        pair.mode = Mode::Fixed;
    }
    for _ in 0..4 {
        app.update();
    }
    let world = app.sub_app_mut(RenderApp).world_mut();
    {
        let mut pair = world.get::<Matched>(id).unwrap().0.lock().unwrap();
        pair.producer = Vec::with_capacity(frames);
        pair.frames = 0;
        pair.calls = 0;
        pair.mode = mode;
        pair.timed = true;
    }
    world.insert_resource(StatusBatch::new(world.resource()));
    if profile {
        Stamp::begin(world);
    }
    let first = gpu_benchmark::completed(app);
    let mut rows = Vec::with_capacity(frames);
    for _ in 0..frames {
        let start = Instant::now();
        app.update();
        rows.push(start.elapsed().as_secs_f64() * 1e6);
    }
    assert_eq!(gpu_benchmark::completed(app) - first, count(frames));
    let world = app.sub_app_mut(RenderApp).world_mut();
    if profile {
        Stamp::finish(world, label, frames);
    }
    let status = world.remove_resource::<StatusBatch>().unwrap();
    let gpu = &world.resource::<Host>().pipes.renderer.gpu;
    let flags = status
        .finish(|buffer, bytes| {
            let mut data = words::<u32>(gpu, buffer);
            data.truncate(usize::try_from(bytes / 4).unwrap());
            data
        })
        .unwrap();
    assert_eq!(flags, vec![0; frames]);
    let mut pair = world.get::<Matched>(id).unwrap().0.lock().unwrap();
    pair.timed = false;
    assert_eq!(pair.frames, count(frames));
    let n = frames * pair.actors.len();
    assert_eq!(pair.calls, if mode == Mode::Frozen { 0 } else { count(n) });
    assert!(
        words::<u32>(gpu, &pair.flags)[..n]
            .iter()
            .all(|&word| word == 0)
    );
    if !profile {
        eprintln!("matched_us,{label},{}", values(&rows));
        eprintln!("matched_cpu,{label},{}", values(&pair.producer));
    }
}
