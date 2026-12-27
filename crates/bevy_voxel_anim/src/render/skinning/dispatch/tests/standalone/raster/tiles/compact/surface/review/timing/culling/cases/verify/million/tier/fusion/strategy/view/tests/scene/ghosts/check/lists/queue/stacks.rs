//! D.8D capture and D.1 composition with enough real hardware fragments
//! to exceed the eight-key local sort, then the 32-reference tile list.
use super::*;

use panes::{place, side};

fn pane_counts() -> &'static [usize] {
    if std::env::var_os("RWR_DEEP_VERIFY").is_some() {
        if std::env::var_os("RWR_DEEP_WAVE").is_some() {
            return &[6, 7, 1, 14, 6, 30, 31, 33, 62, 63, 1];
        }
        return &[6, 7, 1, 14, 6, 33, 1];
    }
    if let Some(replay) = replay::selected() {
        eprintln!("stack_replay,{replay:?}");
        // Include 12 and 16 contributions to exercise full final groups.
        &[1, 6, 7, 8, 9, 10, 14, 17, 33]
    } else {
        &[1, 6, 7, 8, 9, 17, 33]
    }
}

fn oracle(app: &App, cam: Entity, layers: usize, image: &[u8]) {
    let pair = ghosts(app, cam);
    panes::oracle(app, cam, layers, image, &pair.states, &pair.positions);
}

fn check_stack_image(
    app: &mut App,
    cam: Entity,
    layers: usize,
    z: f32,
    front: bool,
    reference: &[u8],
) {
    app.update();
    let image = screenshot(app, cam);
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        Some(Ok(()))
    );
    assert!(ghosts(app, cam).mixed.load(Ordering::Relaxed));
    assert_eq!(image.len(), reference.len());
    let delta = image
        .iter()
        .zip(reference)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(
        delta <= if front { 2 } else { 0 },
        "{layers} layers, {z}, D.1 delta {delta}"
    );
    oracle(app, cam, layers, &image);
    eprintln!("stack_image,{layers},{z},{delta},{}", blake3::hash(&image));
}

// Read dispatch words only in a dedicated untimed run. Batches can
// split the centre square across the two middle rows of rectangles.
fn evidence(gpu: &RenderResources, provider: &mut ProviderView) -> Option<Buffer> {
    std::env::var_os("RWR_DEEP_VERIFY")?;
    let mut config = replay::queue().unwrap();
    assert_eq!(side(), 32);
    let batches = 256 / trial_width();
    let output = gpu.0.create_buffer(&BufferDescriptor {
        label: Some("Deep dispatch audit"),
        size: 16 * u64::from(batches),
        usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    config.evidence = Some(output.clone());
    provider.set_deep_queue(config);
    Some(output)
}

fn check_jobs(gpu: &RenderResources, evidence: &Buffer, layers: usize) {
    let config = replay::queue().unwrap();
    let wave = config.cooperative && ResolveShader::wave_width(&gpu.0).is_some();
    let capacity = config.capacity.get().min(1024 * trial_width());
    let records = words::<[u32; 4]>(gpu, evidence);
    let batches = count(records.len());
    let per_batch = if batches == 1 { 4096 } else { 2048 };
    let mut accepted = 0;
    for (i, [x, y, z, attempts]) in records.into_iter().enumerate() {
        let middle = count(i) == batches / 2 || count(i) + 1 == batches / 2;
        let expected = if layers > 6 && middle { per_batch } else { 0 };
        assert_eq!(attempts, expected);
        let jobs = attempts.min(capacity);
        let dispatch = if wave {
            [jobs.min(1024), jobs.div_ceil(1024).max(1), 1]
        } else {
            [jobs.div_ceil(64), 1, 1]
        };
        assert_eq!([x, y, z], dispatch);
        accepted += jobs;
    }
    eprintln!("deep_audit,{layers},{batches},{capacity},{accepted}");
}

fn measure(
    app: &mut App,
    cam: Entity,
    route: Route,
    layers: usize,
    gpu: &RenderResources,
    scheduler: Option<&Arc<Scheduler>>,
    clock: Option<&Arc<QueueClock>>,
) {
    let detailed = app.is_plugin_added::<RenderDiagnosticsPlugin>();
    let label = format!("{layers},{route:?}");
    for _ in 0..8 {
        app.update();
    }
    let before = gpu_benchmark::completed(app);
    let records = || scheduler.map_or(0, |s| s.records.load(Ordering::Relaxed));
    let start = records();
    if detailed {
        if let Some(timer) = clock {
            timer.next.store(0, Ordering::Relaxed);
        }
        diagnostics(app, &label, route);
        if let Some(timer) = clock {
            timer.report(gpu, &label);
        }
        let profile = app.sub_app(RenderApp).world().resource::<CpuProfile>();
        let counts = profile.last_bins().unwrap();
        assert!(counts.references >= 2 * layers);
        if route.queued() {
            assert_eq!(profile.batch_instances(), 2 * layers as u64);
        }
        eprintln!("stack_bins,{label},{counts:?}");
    } else {
        serial(app, &label);
    }
    let frames = gpu_benchmark::completed(app) - before;
    assert_eq!(
        records() - start,
        if route.queued() { frames as usize } else { 0 }
    );
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        Some(Ok(()))
    );
    if let Some(s) = scheduler {
        let cache = s.cache.lock().unwrap();
        eprintln!("storage,{label},{},{}", cache.resident_bytes(), cache.peak);
    }
    eprintln!("qualified,{label},{frames}");
}

fn exercise_stack(app: &mut App) {
    let route = Route::selected();
    let front = std::env::var_os("RWR_FRONT_REPLAY").is_some();
    assert!(route.rectangular() || route == Route::Batched && !front);
    let cam = camera_pair(app);
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: POOL_BYTES,
    });
    let id = render_id(app, cam);
    let detailed = app.is_plugin_added::<RenderDiagnosticsPlugin>();
    let w = app.sub_app_mut(RenderApp).world_mut();
    let renderer = &w.resource::<Host>().pipes.renderer;
    let gpu = renderer.gpu.clone();
    let mut provider = ProviderView::new::<Ghosts>(w.resource::<RenderDevice>()).unwrap();
    provider.set_queue_front_replay(front);
    let clock = (detailed && route.queued()).then(|| Arc::new(QueueClock::new(&gpu)));
    let scheduler = install_queue(renderer, route, &mut provider, clock.clone());
    let evidence = evidence(&gpu, &mut provider);
    if detailed {
        w.init_resource::<CpuProfile>();
    }
    for &layers in pane_counts() {
        for z in [12., -12.] {
            change(app, cam).positions = if matches!(layers, 7 | 14) && z < 0. {
                [Vec3::ZERO; 2]
            } else {
                [Vec3::Z * 2., Vec3::NEG_Z * 2.]
            };
            let panes = place(app, cam, layers, z);
            change(app, cam).bounded = false;
            wait_mixed(app, cam);
            let reference = shot(app, cam, true);
            change(app, cam).bounded = true;
            let w = app.sub_app_mut(RenderApp).world_mut();
            std::mem::swap(&mut *w.get_mut::<ProviderView>(id).unwrap(), &mut provider);
            if route == Route::Batched {
                w.entity_mut(id).insert(TileBatching::default());
            }
            check_stack_image(app, cam, layers, z, front, &reference);
            if let Some(ref audit) = evidence {
                check_jobs(&gpu, audit, layers);
            } else if z > 0. {
                measure(
                    app,
                    cam,
                    route,
                    layers,
                    &gpu,
                    scheduler.as_ref(),
                    clock.as_ref(),
                );
            }
            let w = app.sub_app_mut(RenderApp).world_mut();
            if route == Route::Batched {
                let batching = w.entity_mut(id).take::<TileBatching>().unwrap();
                let (tiles, batches) = batching.counts();
                assert!(tiles > 0 && batches > 0);
                eprintln!("stack_cpu,{layers},{route:?},{z},{tiles},{batches}");
            }
            std::mem::swap(&mut *w.get_mut::<ProviderView>(id).unwrap(), &mut provider);
            for pane in panes {
                app.world_mut().despawn(pane);
            }
        }
    }
    eprintln!("stack_check,{route:?},front={front}");
}

#[test]
#[ignore = "supervised 4x hardware mesh capture and independent compute surfaces"]
fn qualify_bevy_stacks() {
    configured_case(setup, exercise_stack);
}

#[test]
#[ignore = "supervised 4x deep stack GPU timings"]
fn diagnose_bevy_stacks() {
    configured_case(
        |app| {
            app.add_plugins(RenderDiagnosticsPlugin);
            setup(app);
        },
        exercise_stack,
    );
}
