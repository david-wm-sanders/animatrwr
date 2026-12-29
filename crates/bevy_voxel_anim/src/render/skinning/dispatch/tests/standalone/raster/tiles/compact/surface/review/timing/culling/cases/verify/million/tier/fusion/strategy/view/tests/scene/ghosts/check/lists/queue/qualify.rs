//! D.6–7. One route per supervised process. Rebuild lists on every update.
#[path = "stacks.rs"]
mod stacks;
use super::*;
use bevy_msaa_oit::experimental::TileBatching;
use std::time::Instant;

const N: usize = 32;

#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) enum Route {
    Cpu,
    Batched,
    Queued,
    Reuse,
    Inline,
    Both,
    Demand,
    Masked,
    Rectangles,
    Occupancy,
}

impl Route {
    pub(super) fn selected() -> Self {
        match std::env::var("RWR_QUALIFY").as_deref() {
            Ok("cpu") => Self::Cpu,
            Ok("batched") => Self::Batched,
            Ok("queued") | Err(std::env::VarError::NotPresent) => Self::Queued,
            Ok("reuse") => Self::Reuse,
            Ok("inline") => Self::Inline,
            Ok("both") => Self::Both,
            Ok("demand") => Self::Demand,
            Ok("masked") => Self::Masked,
            Ok("rectangles") => Self::Rectangles,
            Ok("occupancy") => Self::Occupancy,
            _ => panic!("unknown qualification route"),
        }
    }

    fn queued(self) -> bool {
        !matches!(self, Self::Cpu | Self::Batched)
    }

    pub(super) fn deferred(self) -> bool {
        matches!(self, Self::Demand | Self::Masked) || self.rectangular()
    }

    pub(super) fn rectangular(self) -> bool {
        matches!(self, Self::Rectangles | Self::Occupancy)
    }

    pub(super) fn configure_capture(self, provider: &mut ProviderView) {
        if let Some(strategy) = replay::selected() {
            assert!(
                self.rectangular(),
                "grouped replay requires rectangular capture"
            );
            provider.set_queue_replay(strategy);
            if let Some(config) = replay::queue() {
                provider.set_deep_queue(config);
            }
        }
        if self.rectangular() {
            provider.set_rectangular_capture();
        } else {
            provider.set_capture_mask(self == Self::Masked);
        }
    }

    pub(super) fn configure(self, scheduler: &mut Scheduler) {
        scheduler.persistent = self.deferred() || matches!(self, Self::Reuse | Self::Both);
        scheduler.inline = self.deferred() || matches!(self, Self::Inline | Self::Both);
    }
}

fn install_queue(
    renderer: &Rasteriser,
    route: Route,
    provider: &mut ProviderView,
) -> Option<Arc<Scheduler>> {
    if !route.queued() {
        return None;
    }
    let mut scheduler = Scheduler::for_capture(renderer, route);
    route.configure(&mut scheduler);
    let scheduler = Arc::new(scheduler);
    let monitor = scheduler.clone();
    route.configure_capture(provider);
    provider.set_queue_preparation(
        scheduler.width,
        route.deferred(),
        Box::new(move |grid, spans| scheduler.prepare(grid, spans, 32, false)),
    );
    Some(monitor)
}

fn exercise(app: &mut App) {
    let route = Route::selected();
    let cam = camera_pair(app);
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: POOL_BYTES,
    });
    let id = render_id(app, cam);
    let glass = pane(app, Transform::IDENTITY, AlphaMode::Blend);
    wait_mixed(app, cam);
    let w = app.sub_app_mut(RenderApp).world_mut();
    let renderer = &w.resource::<Host>().pipes.renderer;
    let mut provider = ProviderView::new::<Ghosts>(w.resource::<RenderDevice>()).unwrap();
    let monitor = install_queue(renderer, route, &mut provider);
    let builds = monitor
        .as_ref()
        .map_or_else(Arc::default, |s| s.records.clone());
    for case in [
        bins::Case::Sparse,
        bins::Case::Edge,
        bins::Case::Crossing,
        bins::Case::Tilted,
        bins::Case::Full,
    ] {
        case.apply(app, cam, glass);
        change(app, cam).bounded = false;
        let reference = shot(app, cam, true);
        change(app, cam).bounded = true;
        let w = app.sub_app_mut(RenderApp).world_mut();
        std::mem::swap(&mut *w.get_mut::<ProviderView>(id).unwrap(), &mut provider);
        if route == Route::Batched {
            w.entity_mut(id).insert(TileBatching::default());
        }
        assert!(
            reference == shot(app, cam, true),
            "D.1 mismatch for {route:?} {case:?}"
        );
        let label = format!("{case:?},{route:?}");
        for _ in 0..8 {
            app.update();
        }
        let before = builds.load(Ordering::Relaxed);
        let first = gpu_benchmark::completed(app);
        serial(app, &label);
        let frames = gpu_benchmark::completed(app) - first;
        let expected = if route.queued() { frames as usize } else { 0 };
        assert_eq!(builds.load(Ordering::Relaxed) - before, expected);
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
            Some(Ok(()))
        );
        assert!(ghosts(app, cam).mixed.load(Ordering::Relaxed));
        let w = app.sub_app_mut(RenderApp).world_mut();
        if route == Route::Batched {
            let batching = w.entity_mut(id).take::<TileBatching>().unwrap();
            let (tiles, batches) = batching.counts();
            assert!(tiles > 0 && batches == tiles.div_ceil(128));
            eprintln!(
                "batches,{label},{tiles},{batches},{:?}",
                batching.capture_counts()
            );
        }
        std::mem::swap(&mut *w.get_mut::<ProviderView>(id).unwrap(), &mut provider);
        if let Some(scheduler) = &monitor {
            check_resources(scheduler, builds.load(Ordering::Relaxed), &label);
        }
        eprintln!("qualified,{label},{frames},{expected}");
    }
}

fn check_resources(scheduler: &Scheduler, n: usize, label: &str) {
    let cache = scheduler.cache.lock().unwrap();
    let allocations = if scheduler.persistent { 1 } else { n };
    let occupancy = scheduler.route == Route::Occupancy;
    assert_eq!(
        cache.allocations,
        allocations * if occupancy { 5 } else { 8 }
    );
    assert_eq!(cache.groups, allocations * if occupancy { 1 } else { 2 });
    assert_eq!(cache.submissions, if scheduler.inline { 0 } else { n });
    assert_eq!(
        (cache.uploads, cache.clears),
        (n, if occupancy { 0 } else { 2 * n })
    );
    eprintln!(
        "resources,{label},{n},{},{},{},{},{},{}",
        cache.allocations, cache.groups, cache.uploads, cache.clears, cache.submissions, cache.peak
    );
}

fn serial(app: &mut App, label: &str) {
    let mut rows = Vec::with_capacity(2 * N);
    let start = gpu_benchmark::completed(app);
    for _ in 0..2 * N {
        let t = Instant::now();
        app.update();
        rows.push((t.elapsed(), gpu_benchmark::serial_wait(app)));
    }
    assert_eq!(gpu_benchmark::completed(app) - start, count(2 * N));
    for (wall, wait) in rows {
        assert!(wall >= wait);
        eprintln!(
            "serial_us,{label},{:.4},{:.4}",
            wall.as_secs_f64() * 1e6,
            wait.as_secs_f64() * 1e6
        );
    }
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn qualify_bevy_queue() {
    configured_case(setup, exercise);
}
