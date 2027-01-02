//! Revisit the verified near-plane sequence with short and sustained holds.
//! Use separate supervised processes for image checks and wall timings.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Shot {
    Far(u8),
    Near(u8),
}

// A direct cut to step 11 exercises a large bound with no occupied samples.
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

fn capacity(pool: &ViewPool) -> u64 {
    pool.retained.as_ref().map_or(0, |held| held.buffer.size())
}

struct Sample {
    elapsed: f64,
    prepare: f64,
    used: u32,
    bytes: u64,
    retry: bool,
}

fn render(app: &App, pipelines: &Pipelines, pool: &mut ViewPool, start: Instant) -> Sample {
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
#[ignore = "supervised repeated close-ups on a linear High camera"]
fn repeated_zoom() {
    let label = supervised_case();
    assert!(std::env::var_os("RWR_SURFACE_GPU").is_none());
    let (case, mode) = label.rsplit_once(',').unwrap();
    let (case, name) = case.rsplit_once(',').unwrap();
    assert_eq!(name, "hybrid", "use the basic hybrid policy");
    let verify = match mode {
        "verify" => true,
        "time" => false,
        _ => panic!("use verify or time"),
    };
    let (mut app, actors, mut pipelines, mut pool, zoom) = opening(case);
    if !verify {
        pipelines.reader.take();
    }
    pool.history.reset_window();
    if verify {
        supervision::admit(&mut app, &label).unwrap();
    } else {
        supervision::admit_timing(&mut app, &label).unwrap();
    }
    let shots = sequence();
    let (warmup, measured) = shots.split_at(40);
    for &shot in warmup {
        shot.update(&mut app, actors, &zoom);
        render(&app, &pipelines, &mut pool, Instant::now());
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
            let sample = render(&app, &pipelines, &mut pool, start);
            rows.push((
                i,
                sample,
                before,
                capacity(&pool),
                pool.allocations - allocations,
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
        for (i, s, before, after, allocations) in rows {
            let step = match measured[i] {
                Shot::Far(_) => 0,
                Shot::Near(step) => step,
            };
            // The historical prediction column is always zero for hybrid.
            eprintln!(
                "zoom,{i},{step},{before},{after},{allocations},{},{},{},{},{},0",
                s.used, s.retry, s.bytes, s.elapsed, s.prepare
            );
        }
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
        let step = match *measured.last().unwrap() {
            Shot::Far(step) | Shot::Near(step) => step,
        };
        let reference = pipelines.check(&app, &mut pool, step);
        assert_eq!(last, reference);
    }
    driver::summary(&mut app, &label).unwrap();
}
