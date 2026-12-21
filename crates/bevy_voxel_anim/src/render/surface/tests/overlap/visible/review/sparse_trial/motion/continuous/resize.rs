//! 3E.5B. Keep one view and its hybrid history across both resize directions.
//! Rebuild the size-specific packed output, and compare each pose against
//! an unfiltered dense gather before another animation update can occur.
use super::*;
use returns::Shot;

const ODD: UVec2 = UVec2::new(513, 387);
const HD: UVec2 = UVec2::new(1920, 1080);

fn allocated(app: &App, size: UVec2, phase: &str) {
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let bytes = device
        .wgpu_device()
        .generate_allocator_report()
        .map(|r| r.total_allocated_bytes);
    eprintln!("resize_allocator,{}x{},{phase},{bytes:?}", size.x, size.y);
}

fn replace(
    app: &mut App,
    camera: Entity,
    size: UVec2,
    pool: &mut ViewPool,
    label: &str,
) -> Pipelines {
    allocated(app, size, "before");
    if size == uhd::SIZE_4K {
        uhd::preflight(app, label.starts_with("masked,"));
    }
    pool.resize(app, camera, size);
    supervision::admit(app, label).unwrap();
    assert_eq!(
        app.sub_app(RenderApp).world().resource::<Route>().view,
        pool.view
    );
    let mut pipes = Pipelines::new(app, size, pool.side);
    pipes.regional = label.starts_with("region,");
    pipes.list_scan = match label.split_once(',') {
        Some(("listed", _)) => Some(Scan::Listed16),
        Some(("masked", _)) => Some(Scan::Masked16),
        _ => None,
    };
    allocated(app, size, "ready");
    pipes
}

// Verify the next frame at the same pose after either kind of replay.
// A dense-vs-dense match alone cannot verify the grown sparse pool.
fn verify_pose(pool: &mut ViewPool, mut check: impl FnMut(&mut ViewPool) -> blake3::Hash) {
    let retries = pool.retries;
    let first = check(pool);
    if pool.retries != retries {
        assert_eq!(pool.retries, retries + 1);
        let repeated = check(pool);
        assert_eq!(first, repeated);
        assert_eq!(pool.retries, retries + 1);
    }
    assert!(pool.retained.is_some());
}

fn report(app: &App, pool: &ViewPool, size: UVec2, poses: usize) {
    allocated(app, size, "checked");
    eprintln!(
        "resize_checked,{}x{},{poses},{},{}",
        size.x, size.y, pool.retries, pool.allocations
    );
    assert!(pool.retries > 0);
}

// The caller validates case names. Legacy resize labels can omit the scan prefix.
fn resize_trial(label: &str) -> (BudgetPolicy, [UVec2; 3]) {
    match label.split(',').nth(1) {
        Some("tiered4k") => (BudgetPolicy::ResolutionAware, [HD, uhd::SIZE_4K, HD]),
        Some("resize4k") => (BudgetPolicy::Fixed, [HD, uhd::SIZE_4K, HD]),
        _ => (BudgetPolicy::Fixed, [ODD, HD, ODD]),
    }
}

#[test]
fn larger_budget_requires_explicit_opt_in() {
    for label in ["resize,single,8", "masked,resize,full,4"] {
        let (policy, sizes) = resize_trial(label);
        assert_eq!(sizes, [ODD, HD, ODD]);
        assert_eq!(policy.pool_bytes(uhd::SIZE_4K), FIXED_POOL_BYTES);
    }
    let (control, sizes) = resize_trial("region,resize4k,single,8");
    let (tiered, trial) = resize_trial("region,tiered4k,single,8");
    assert_eq!(sizes, [HD, uhd::SIZE_4K, HD]);
    assert_eq!(trial, sizes);
    assert_eq!(control.pool_bytes(sizes[1]), FIXED_POOL_BYTES);
    assert_eq!(tiered.pool_bytes(trial[1]), 4 * FIXED_POOL_BYTES);
}

fn grid(label: &str, scene_kind: Scene, side: u32) {
    let (mut app, camera, _) = scene(Path::Trial, false, scene_kind);
    let mut pool = ViewPool::new(&app, side);
    let mut players = app.world_mut().query::<&mut AnimationPlayer>();
    let (budget, sizes) = resize_trial(label);
    pool.budget = budget;
    for size in sizes {
        let pipes = replace(&mut app, camera, size, &mut pool, label);
        let poses: u8 = if size == uhd::SIZE_4K && scene_kind == Scene::Partial {
            12
        } else {
            3
        };
        for step in 0..poses {
            let time = f32::from(step) * 0.1;
            for mut player in players.iter_mut(app.world_mut()) {
                assert!(!player.playing);
                player.time = time;
            }
            app.update();
            let route = app.sub_app(RenderApp).world().resource::<Route>();
            assert!(!route.draws.is_empty());
            let fades: Vec<_> = (0..route.draws.len())
                .map(|i| SurfaceFade::Uniform(if i % 2 == 0 { 0.5 } else { 1. }))
                .collect();
            verify_pose(&mut pool, |pool| {
                pipes.compare(&app, pool, &fades, None, scene_scan(scene_kind))
            });
        }
        report(&app, &pool, size, usize::from(poses));
    }
    driver::summary(&mut app, label).unwrap();
}

fn overlap(label: &str) {
    let (mut app, actors, first, mut pool, zoom) = opening("overlap,513,387,8");
    drop(first);
    report(&app, &pool, ODD, 20);
    for size in [HD, ODD] {
        let pipes = replace(&mut app, zoom.camera, size, &mut pool, label);
        // The second actor was replaced in the opening. Synchronise it for
        // the equal-depth crossing, then hide it during each near-plane cut.
        for actor in actors {
            app.world_mut()
                .get_mut::<AnimationPlayer>(actor)
                .unwrap()
                .time = 0.;
        }
        for step in 0..8 {
            Shot::Far(step).update(&mut app, actors, &zoom);
            verify_pose(&mut pool, |pool| pipes.check(&app, pool, step));
        }
        for _ in 0..2 {
            for step in 8..12 {
                Shot::Near(step).update(&mut app, actors, &zoom);
                verify_pose(&mut pool, |pool| pipes.check(&app, pool, step));
            }
            Shot::Far(20).update(&mut app, actors, &zoom);
            verify_pose(&mut pool, |pool| pipes.check(&app, pool, 20));
        }
        report(&app, &pool, size, 18);
    }
    driver::summary(&mut app, label).unwrap();
}

#[test]
#[ignore = "supervised round-trip resize through 1080p or 4K with vanilla assets"]
fn resize_parity() {
    let label = supervised_case();
    match label.as_str() {
        "region,resize4k,single,8" | "region,tiered4k,single,8" => {
            return grid(&label, Scene::Single, 8);
        }
        "masked,resize4k,full,4" | "masked,tiered4k,full,4" => return grid(&label, Scene::Full, 4),
        "masked,resize4k,partial,8" | "masked,tiered4k,partial,8" => {
            return grid(&label, Scene::Partial, 8);
        }
        _ => {}
    }
    match label
        .strip_prefix("region,")
        .or_else(|| label.strip_prefix("listed,"))
        .or_else(|| label.strip_prefix("masked,"))
        .unwrap_or(&label)
    {
        "resize,single,8" => grid(&label, Scene::Single, 8),
        "resize,partial,8" => grid(&label, Scene::Partial, 8),
        "resize,full,4" => grid(&label, Scene::Full, 4),
        "resize,overlap,8" => overlap(&label),
        _ => panic!("expected a 3E.5B resize case"),
    }
}
