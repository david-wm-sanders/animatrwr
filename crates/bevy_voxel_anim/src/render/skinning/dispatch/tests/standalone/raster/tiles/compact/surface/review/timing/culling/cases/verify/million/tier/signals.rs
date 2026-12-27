//! Plan 38, 3B.6a. Collect possible decision inputs outside the clocks.
//! This calibration forces each path. The selector has its own comparison.
use super::*;

// Vary the roster size at the same projection, sampling across the
// original ordering. In the foreground control, move just one draw.
pub(super) fn grid_variant(slots: Option<usize>) -> (Review, Fixture) {
    grid::visit(|id, view, _, points, draws| {
        (id == "full-main").then(|| {
            let draws = if let Some(n) = slots {
                assert!((1..=draws.len()).contains(&n));
                (0..n)
                    .map(|i| draws[i * draws.len() / n].clone())
                    .collect::<Vec<_>>()
            } else {
                let mut draws = draws.to_vec();
                draws[0].world.w_axis =
                    (view.translation + *view.forward() * 160. - Vec3::Y * 28.).extend(1.);
                draws
            };
            (
                Review::Grid {
                    view,
                    poses: vec![draws.iter().map(|d| d.pose).collect()],
                },
                Fixture::from_instances(points, &draws),
            )
        })
    })
    .into_iter()
    .flatten()
    .next()
    .unwrap()
}

// Use two copies of one roster. Only the centre offsets restart
// at zero. The second roster is displaced slightly to expose stale bins.
pub(super) fn switch_pages() -> (Review, Fixture) {
    grid::visit(|id, view, _, points, draws| {
        (id == "full-main").then(|| {
            let mut rows: Vec<_> = (0..32)
                .map(|i| draws[i * draws.len() / 32].clone())
                .collect();
            rows.extend_from_within(..);
            for row in &mut rows[32..] {
                row.world.w_axis.x += 10.;
            }
            let mut fixture = Fixture::from_instances(points, &rows);
            let base = fixture.jobs[32][1];
            for row in &mut fixture.jobs[32..] {
                row[1] -= base;
            }
            (
                Review::Grid {
                    view,
                    poses: vec![rows.iter().map(|d| d.pose).collect()],
                },
                fixture,
            )
        })
    })
    .into_iter()
    .flatten()
    .next()
    .unwrap()
}

pub(super) fn set_camera(tier: &mut Tier, value: &str) {
    if value == "reference" {
        return;
    }
    let scale: f32 = value.parse().unwrap();
    match &mut tier.review {
        Review::Cowboy { distance, .. } if tier.case.name == "near" => {
            assert!((132.0..=2000.0).contains(&scale));
            *distance = scale;
        }
        Review::Cowboy { distance, .. } if tier.case.name == "crowd" => {
            assert!((180.0..=1000.0).contains(&scale));
            *distance = scale;
        }
        // Sweep the same 211 actors. Starting from the partial roster
        // avoids allocating full-view fallback rectangles for offscreen slots.
        Review::Grid { view, .. } if tier.case.name == "partial-main" => {
            assert!((0.3..=1.0).contains(&scale));
            *view = grid::camera(scale);
        }
        _ => panic!("expected the near, crowd or partial-main fixture"),
    }
}

pub(super) fn width_px(camera: &Camera, centre: Vec3, packed: u32) -> Option<f32> {
    let depth = (centre - camera.view.translation).dot(*camera.view.forward());
    let point = half::f16::from_bits(u16::try_from(packed & 0xffff).unwrap()).to_f32() * 0.1;
    let focal = camera.size.as_vec2().y * 0.5 / (camera.projection.fov * 0.5).tan();
    let width = point * focal / depth;
    (depth > camera.projection.near && width.is_finite() && width > 0.).then_some(width)
}

// One row per visible actor so we can change thresholds offline. Count
// all allocated tiles for that actor, including padding and empty cells.
fn report(tier: &Tier, scene: &Scene, step: usize, page: usize) {
    let camera = &scene.views[0].camera;
    let mut visible = 0;
    for (slot, actor) in scene.actors.iter().enumerate() {
        if !scene.visible.has(1, slot) {
            continue;
        }
        visible += 1;
        let request = tier.request(scene, slot);
        let rect = request.pixels;
        let extent = request.tile_span();
        let tiles = extent.element_product();
        let width = actor
            .bounds
            .and_then(|aabb| {
                let centre = actor.world.transform_point(aabb.center.into());
                width_px(camera, centre, scene.draws[slot].widths)
            })
            .unwrap_or_default();
        let clipped = rect.min.x == 0
            || rect.min.y == 0
            || rect.max.x == camera.size.x
            || rect.max.y == camera.size.y;
        let id = page * tier.per_page() + slot;
        eprintln!(
            "signal,{step},{page},{id},{},{tiles},{width},{clipped}",
            request.points
        );
    }
    assert_eq!(visible, scene.counts(0).0);
    eprintln!("visible_page,{step},{page},{visible}");
}

#[test]
fn width_uses_vertical_fov_and_main_layer_in_physical_pixels() {
    let mut camera = Camera::new(UVec2::new(800, 600), Vec3::ZERO, Vec3::Z * 100.);
    camera.projection.fov = std::f32::consts::FRAC_PI_2;
    let packed = u32::from(half::f16::from_f32(10.).to_bits()) | 0xffff_0000;
    assert!((width_px(&camera, Vec3::ZERO, packed).unwrap() - 3.).abs() < 1e-5);
    camera.size *= 2;
    assert!((width_px(&camera, Vec3::ZERO, packed).unwrap() - 6.).abs() < 1e-5);
    assert!(width_px(&camera, camera.view.translation, packed).is_none());
    assert!(width_px(&camera, Vec3::Z * 200., packed).is_none());
    assert!(width_px(&camera, Vec3::ZERO, 0).is_none());
}

#[test]
#[ignore = "Plan 38 supervised three-way comparison for one camera"]
fn profile_wave_signals() {
    for flag in ["RWR_WAVE_COUNT", "RWR_WAVE_AUDIT", "RWR_TIER_PILOT"] {
        assert!(std::env::var_os(flag).is_none());
    }
    assert!(std::env::var_os("RWR_SAMPLE_WORK").is_some());
    profile(|app, pipes| {
        let mut tier = Tier::load();
        let &[trial] = tier.trials.as_slice() else {
            panic!("select one style")
        };
        assert!(trial.breakdown && !trial.fused && trial.style.layers() == 1);
        tier.style = trial.style;
        set_camera(&mut tier, &std::env::var("RWR_WAVE_SIGNALS").unwrap());
        let mut sampler = crate::PoseSampler::default();
        for step in 0..PHASE_COUNT {
            let draws = tier.draws(&tier.poses(&mut sampler, step));
            let scenes = tier.scenes(step, &draws, trial.cull, &mut Cpu::default());
            for (page, scene) in scenes.iter().enumerate() {
                report(&tier, scene, step, page);
            }
        }
        let gpu = &pipes.renderer.gpu;
        let mut runner = Runner::new(&tier, pipes, trial);
        let records = &runner.scratch.records[0];
        let live = &mut runner.stream.live;
        let count = CountVariants::new(gpu, live, records);
        count.select(live, 2);
        let scatter = ScatterVariants::new(gpu, live, records);
        let mut run = |block, path, pilot| {
            let live = &mut runner.stream.live;
            count.select(live, if path == 0 { 0 } else { 2 });
            scatter.select(live, path == 2);
            eprintln!("signal_trial,{block},{path},{pilot}");
            runner.run(app, pipes, &tier, trial, pilot);
        };
        // 0 = direct, 1 = grouped count only, 2 = grouped count and scatter.
        // Check each path against the CPU oracle before starting A/A.
        for path in 0..3 {
            run(0, path, true);
        }
        for _ in 0..8 {
            run(0, 0, false);
        }
        // All permutations balance position and pairwise ordering.
        let orders = [
            [0, 1, 2],
            [2, 1, 0],
            [1, 2, 0],
            [0, 2, 1],
            [2, 0, 1],
            [1, 0, 2],
        ];
        for (i, order) in orders.into_iter().enumerate() {
            for path in order {
                run(i + 1, path, false);
            }
        }
    });
}
