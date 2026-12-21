//! Revisit the verified near-plane sequence with short and sustained holds.
//! Use separate supervised processes for image checks and wall timings.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Shot {
    Far(u8),
    Near(u8),
}

// Use the same motion and timestep as the retention test. A direct cut
// to step 11 exercises a large bound with no occupied samples.
fn sequence() -> Vec<Shot> {
    let mut shots = Vec::new();
    for (hold, first) in [(120, 8), (12, 8), (72, 8), (132, 11), (128, 8), (130, 12)] {
        shots.extend((0..hold).map(|i| Shot::Far(20 + i)));
        shots.extend((first..12).map(Shot::Near));
    }
    shots
}

impl Shot {
    pub(super) fn update(self, app: &mut App, [first, second]: [Entity; 2], zoom: &Zoom) {
        let visibility = match self {
            Self::Far(step) => {
                zoom.position(app, step);
                animate(app, first, step, 1.);
                animate(app, second, step, -1.);
                Visibility::Inherited
            }
            Self::Near(step) => {
                zoom.position(app, step);
                animate(app, first, step, 1.);
                app.world_mut()
                    .get_mut::<AnimationPlayer>(first)
                    .unwrap()
                    .time = zoom.times[usize::from(step - 8)];
                Visibility::Hidden
            }
        };
        app.world_mut()
            .get_mut::<Visibility>(second)
            .unwrap()
            .set_if_neq(visibility);
        app.update();
        let draws = &app.sub_app(RenderApp).world().resource::<Route>().draws;
        assert_eq!(draws.len(), 1 + usize::from(matches!(self, Self::Far(_))));
    }
}

fn capacity(pool: &ViewPool) -> u64 {
    pool.retained.as_ref().map_or(0, |held| held.buffer.size())
}

impl Shot {
    fn inspection(self, pool: &ViewPool, first_or_last: bool) -> Option<u8> {
        let pending_bytes = u64::from(pool.requested) * u64::from(pool.side).pow(2) * 4 * 16;
        match self {
            Self::Near(step) => Some(step),
            Self::Far(step) if first_or_last || step == 20 || capacity(pool) != pending_bytes => {
                Some(step)
            }
            Self::Far(_) => None,
        }
    }
}

#[test]
#[ignore = "supervised repeated close-ups on a linear High camera"]
fn repeated_zoom() {
    let label = supervised_case();
    assert!(std::env::var_os("RWR_SURFACE_GPU").is_none());
    let (case, mode) = label.rsplit_once(',').unwrap();
    let (case, name) = case.rsplit_once(',').unwrap();
    let policy = match name {
        "retain" => Policy::Retain,
        "trim" => Policy::Trim,
        "hybrid" => Policy::Hybrid,
        "cooldown" => Policy::Cooldown,
        "predict" => Policy::Predictive,
        _ => panic!("invalid return policy"),
    };
    let verify = match mode {
        "verify" => true,
        "time" => false,
        _ => panic!("use verify or time"),
    };
    let (mut app, actors, mut pipelines, mut pool, zoom) = opening(case);
    if !verify {
        pipelines.reader.take();
    }
    pool.history.begin_comparison(policy);
    if verify {
        supervision::admit(&mut app, &label).unwrap();
    } else {
        supervision::admit_timing(&mut app, &label).unwrap();
    }
    let shots = sequence();
    let (warmup, measured) = shots.split_at(40);
    for &shot in warmup {
        shot.update(&mut app, actors, &zoom);
        retention::render(&app, &pipelines, &mut pool, Instant::now());
    }
    if !verify {
        memory_readings(&mut app, "before");
    }
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    let first = driver::completed(&app);
    let mut rows = Vec::with_capacity(measured.len());
    for (i, &shot) in measured.iter().enumerate() {
        let before = capacity(&pool);
        let allocations = pool.allocations;
        let start = Instant::now();
        shot.update(&mut app, actors, &zoom);
        // Inspect the transition frames, the empty cut and both ends of a
        // shrink. No image readback or guard handshake inside timed samples.
        if verify && let Some(step) = shot.inspection(&pool, i == 0 || i + 1 == measured.len()) {
            pipelines.check(&app, &mut pool, step);
        } else {
            let sample = retention::render(&app, &pipelines, &mut pool, start);
            rows.push((
                i,
                sample,
                before,
                capacity(&pool),
                pool.allocations - allocations,
                pool.history.predicted_from.unwrap_or(0),
            ));
        }
        guard.progress(driver::completed(&app), false).unwrap();
    }
    app.sub_app_mut(RenderApp).insert_resource(guard);
    assert_eq!(
        driver::completed(&app) - first,
        u32::try_from(measured.len()).unwrap()
    );
    if !verify {
        memory_readings(&mut app, "after");
        for (i, s, before, after, allocations, predicted_from) in rows {
            let step = match measured[i] {
                Shot::Far(_) => 0,
                Shot::Near(step) => step,
            };
            eprintln!(
                "zoom,{i},{step},{before},{after},{allocations},{},{},{},{},{},{predicted_from}",
                s.used, s.retry, s.bytes, s.elapsed, s.prepare
            );
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
