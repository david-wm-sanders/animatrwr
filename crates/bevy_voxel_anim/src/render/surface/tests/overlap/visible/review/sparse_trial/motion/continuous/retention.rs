//! Serial, test-only A/B comparison after the camera returns from a close-up.
use super::*;

#[derive(Default)]
struct LowDemand {
    consecutive: u8,
    peak: u32,
}

impl LowDemand {
    // Judge the actual allocation, even if a binding limit capped the request.
    // Never learn a smaller size from a failed attempt or empty-only window.
    fn observe(&mut self, capacity: Option<u32>, used: u32) -> Option<u32> {
        if capacity.is_none_or(|slots| used.saturating_mul(4) >= slots) {
            *self = Self::default();
            return None;
        }
        self.peak = self.peak.max(used);
        self.consecutive += 1;
        if self.consecutive < 60 {
            return None;
        }
        let peak = std::mem::take(self).peak;
        (peak > 0).then(|| grow(peak))
    }
}

#[test]
fn shrink_needs_a_full_low_demand_window() {
    let mut history = LowDemand::default();
    for interruption in [Some(25), Some(26), None] {
        for _ in 0..59 {
            assert_eq!(history.observe(Some(100), 24), None);
        }
        assert_eq!(
            history.observe(interruption.map(|_| 100), interruption.unwrap_or(0)),
            None
        );
    }
    assert_eq!(history.observe(Some(100), 19), None);
    for _ in 0..58 {
        assert_eq!(history.observe(Some(100), 5), None);
    }
    assert_eq!(history.observe(Some(100), 1), Some(21));
    for _ in 0..60 {
        assert_eq!(history.observe(Some(21), 0), None);
    }
}

struct Sample {
    elapsed: f64,
    prepare: f64,
    used: u32,
    bytes: u64,
    retry: bool,
}

fn advance(
    app: &mut App,
    [first, second]: [Entity; 2],
    pipelines: &Pipelines,
    pool: &mut ViewPool,
    history: Option<&mut LowDemand>,
    step: u8,
) -> Sample {
    let start = Instant::now();
    animate(app, first, step, 1.);
    animate(app, second, step, -1.);
    app.update();
    let fades = Pipelines::effects(app);
    assert_eq!(fades.len(), 2);
    let frame = pipelines.collect(app, pool, &fades, None);
    let world = app.sub_app(RenderApp).world();
    pipelines.compose(world, &frame.scratch);
    world
        .resource::<RenderDevice>()
        .poll(driver::readback_wait())
        .expect("composition timed out");
    if let Some(history) = history
        && let Some(smaller) =
            history.observe(frame.scratch.pool.as_ref().map(|p| p.capacity), frame.used)
    {
        pool.requested = smaller;
    }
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
    let mut history = match policy {
        "retain" => None,
        "trim" => Some(LowDemand::default()),
        _ => panic!("use overlap,width,height,8,retain|trim"),
    };
    let (mut app, actors, pipelines, mut pool) = opening(case);
    supervision::admit_timing(&mut app, &label);
    // Start the observation window after the 20 verified poses. Keep the
    // same pool for 40 further warm-ups and all 120 timed frames.
    let start = driver::completed(&app);
    for step in 20..60 {
        advance(
            &mut app,
            actors,
            &pipelines,
            &mut pool,
            history.as_mut(),
            step,
        );
    }
    assert_eq!(driver::completed(&app), start + 40);
    let before = pool.retained.as_ref().unwrap().size();
    let allocations = pool.allocations;
    memory_readings(&mut app, "before");
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    let mut samples = Vec::with_capacity(SAMPLES);
    for step in 60..180 {
        samples.push(advance(
            &mut app,
            actors,
            &pipelines,
            &mut pool,
            history.as_mut(),
            step,
        ));
        guard.progress(driver::completed(&app), false);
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
    let after = pool.retained.as_ref().unwrap().size();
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
    let output = &pipelines.tiled.trial.output;
    let last = read(world, output, output.size());
    let reference = pipelines.check(&app, &mut pool, 179);
    identical(&last, &reference);
    driver::summary(&mut app, &label);
}
