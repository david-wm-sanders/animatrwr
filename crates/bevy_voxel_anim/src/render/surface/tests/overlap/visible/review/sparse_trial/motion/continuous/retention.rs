//! Serial, test-only A/B comparison after the camera returns from a close-up.
use super::*;

pub(super) struct Sample {
    pub elapsed: f64,
    pub prepare: f64,
    pub used: u32,
    pub bytes: u64,
    pub retry: bool,
}

fn advance(
    app: &mut App,
    [first, second]: [Entity; 2],
    pipelines: &Pipelines,
    pool: &mut ViewPool,
    step: u8,
) -> Sample {
    let start = Instant::now();
    animate(app, first, step, 1.);
    animate(app, second, step, -1.);
    app.update();
    assert_eq!(
        app.sub_app(RenderApp)
            .world()
            .resource::<Route>()
            .draws
            .len(),
        2
    );
    render(app, pipelines, pool, start)
}

pub(super) fn render(
    app: &App,
    pipelines: &Pipelines,
    pool: &mut ViewPool,
    start: Instant,
) -> Sample {
    let fades = Pipelines::effects(app);
    let frame = pipelines.collect(app, pool, &fades, None, Work::Timing);
    let world = app.sub_app(RenderApp).world();
    pipelines.compose(world, &frame.scratch, None);
    world
        .resource::<RenderDevice>()
        .poll(driver::readback_wait())
        .expect("composition timed out");
    Sample {
        elapsed: start.elapsed().as_secs_f64() * 1000.,
        prepare: frame.prepare.as_secs_f64() * 1000.,
        used: frame.used,
        bytes: frame.scratch.winners.size(),
        retry: frame.retry,
    }
}

#[test]
#[ignore = "supervised serial timings after a moving camera cut"]
fn moving_retention() {
    let label = supervised_case();
    assert!(std::env::var_os("RWR_SURFACE_GPU").is_none());
    let (case, policy) = label.rsplit_once(',').unwrap();
    let policy = match policy {
        "retain" => Policy::Retain,
        "trim" => Policy::Trim,
        _ => panic!("use overlap,width,height,8,retain|trim"),
    };
    let (mut app, actors, mut pipelines, mut pool, _) = opening(case);
    // Retire the opening verification buffer before measuring playback.
    pipelines.reader.take();
    pool.history.begin_comparison(policy);
    supervision::admit_timing(&mut app, &label).unwrap();
    // Start the observation window after the 20 verified poses. Keep the
    // same pool for 40 further warm-ups and all 120 timed frames.
    let start = driver::completed(&app);
    for step in 20..60 {
        advance(&mut app, actors, &pipelines, &mut pool, step);
    }
    assert_eq!(driver::completed(&app), start + 40);
    let before = pool.retained.as_ref().unwrap().buffer.size();
    let allocations = pool.allocations;
    memory_readings(&mut app, "before");
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    let mut samples = Vec::with_capacity(SAMPLES);
    for step in 60..180 {
        samples.push(advance(&mut app, actors, &pipelines, &mut pool, step));
        guard.progress(driver::completed(&app), false).unwrap();
    }
    app.sub_app_mut(RenderApp).insert_resource(guard);
    assert_eq!(driver::completed(&app), start + 160);
    memory_readings(&mut app, "after");
    for (i, s) in samples.iter().enumerate() {
        eprintln!(
            "retention,{i},{},{},{},{},{}",
            s.used, s.bytes, s.retry, s.elapsed, s.prepare
        );
    }
    let after = pool.retained.as_ref().unwrap().buffer.size();
    eprintln!(
        "winner_bytes,{before},{after},allocations,{}",
        pool.allocations - allocations
    );
    report(
        "serial_overlay_ms",
        &label,
        &mut samples.iter().map(|s| s.elapsed).collect::<Vec<_>>(),
    );
    report(
        "prepare_ms",
        &label,
        &mut samples.iter().map(|s| s.prepare).collect::<Vec<_>>(),
    );

    // Check the actual final timed overlay before the independent replay
    // overwrites it. No extra animation update or screenshot is needed.
    let world = app.sub_app(RenderApp).world();
    let output = pipelines.output();
    let last = stream::overlay(
        pipelines.reader(world),
        world,
        output,
        world.get::<ExtractedView>(pool.view).unwrap().viewport.zw(),
        None,
        None,
    );
    let reference = pipelines.check(&app, &mut pool, 179);
    assert_eq!(last, reference);
    driver::summary(&mut app, &label).unwrap();
}
