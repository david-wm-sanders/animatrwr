//! Paired GPU timings over frozen lists. Match the complete resolve and
//! capture inputs, including append order, D.5 slots and draw commands.
use super::*;
use bevy::{diagnostic::DiagnosticPath, render::diagnostic::RenderDiagnosticsPlugin};
use gpu_benchmark::timestamps::{DRAIN, Samples};

#[test]
#[ignore = "Requires the supervised GPU harness and timestamps"]
fn profile_bevy_queue() {
    configured_case(
        |app| {
            app.add_plugins(RenderDiagnosticsPlugin);
            setup(app);
        },
        |app| {
            let cam = camera_pair(app);
            app.world_mut().entity_mut(cam).insert(MsaaOit {
                fragment_pool_bytes: POOL_BYTES,
            });
            let id = render_id(app, cam);
            let w = app.sub_app_mut(RenderApp).world_mut();
            let scheduler = Scheduler::new(&w.resource::<Host>().pipes.renderer);
            let mode = Arc::new(AtomicBool::new(false));
            let flag = mode.clone();
            let builds = Arc::new(AtomicUsize::new(0));
            let counter = builds.clone();
            let cache = Mutex::new(None::<(UVec2, Vec<URect>, TileQueue)>);
            w.get_mut::<ProviderView>(id).unwrap().set_queue_batch(
                scheduler.width,
                Box::new(move |grid, spans| {
                    let mut cached = cache.lock().unwrap();
                    if cached
                        .as_ref()
                        .is_none_or(|(size, rects, _)| *size != grid || rects != spans)
                    {
                        let queue = scheduler.build(grid, spans, 32, false)?;
                        *cached = Some((grid, spans.to_vec(), queue));
                        counter.fetch_add(1, Ordering::Relaxed);
                    }
                    let mut queue = cached.as_ref().unwrap().2.clone();
                    queue.indirect = flag.load(Ordering::Relaxed);
                    Ok(queue)
                }),
            );
            let glass = pane(app, Transform::IDENTITY, AlphaMode::Blend);
            wait_mixed(app, cam);
            for case in [
                bins::Case::Sparse,
                bins::Case::Edge,
                bins::Case::Crossing,
                bins::Case::Full,
            ] {
                case.apply(app, cam, glass);
                change(app, cam).bounded = true;
                mode.store(false, Ordering::Relaxed);
                let control = shot(app, cam, true);
                let frozen = builds.load(Ordering::Relaxed);
                assert!(frozen > 0);
                mode.store(true, Ordering::Relaxed);
                assert!(control == shot(app, cam, true));
                for (block, indirect) in [false, true, true, false].into_iter().enumerate() {
                    mode.store(indirect, Ordering::Relaxed);
                    let label = format!("{case:?},{block},{indirect}");
                    measure(app, cam, &label);
                    assert_eq!(frozen, builds.load(Ordering::Relaxed));
                }
            }
        },
    );
}

fn measure(app: &mut App, cam: Entity, label: &str) {
    const N: usize = 32;
    for _ in 0..6 {
        app.update();
    }
    let path = DiagnosticPath::const_new("render/mesh_batches/elapsed_gpu");
    let mut samples = Samples::next(app, N, vec![path]);
    let mut rows = Vec::new();
    for _ in 0..N + DRAIN {
        app.update();
        if let Some(times) = samples.read(app) {
            rows.push(times[0] * 1000.);
        }
        if samples.complete() {
            break;
        }
    }
    samples.verify(label);
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        Some(Ok(()))
    );
    assert!(ghosts(app, cam).mixed.load(Ordering::Relaxed));
    for value in rows {
        eprintln!("queue_us,{label},{value:.4}");
    }
}
