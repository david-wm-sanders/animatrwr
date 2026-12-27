//! D.6–7. One route per supervised process. Rebuild lists on every update.
#[path = "stacks.rs"]
mod stacks;
use super::*;
use bevy::{diagnostic::DiagnosticPath, render::diagnostic::RenderDiagnosticsPlugin};
use bevy_msaa_oit::experimental::{CpuProfile, TileBatching};
use gpu_benchmark::timestamps::{DRAIN, Samples};
use std::time::Instant;

const N: usize = 32;

// Measure the builder on either encoder. Use its own query pair per
// frame and resolve the whole set only after the last diagnostic update.
pub(super) struct QueueClock {
    queries: wgpu::QuerySet,
    next: AtomicUsize,
}

impl QueueClock {
    fn new(gpu: &RenderResources) -> Self {
        Self {
            queries: gpu
                .0
                .wgpu_device()
                .create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("D.6 queue build"),
                    ty: wgpu::QueryType::Timestamp,
                    count: count(2 * N),
                }),
            next: AtomicUsize::new(N),
        }
    }

    pub(super) fn begin(&self, e: &mut CommandEncoder) -> Option<(&wgpu::QuerySet, u32)> {
        let i = self
            .next
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |i| {
                (i < N).then_some(i + 1)
            })
            .ok()?;
        let start = count(2 * i);
        e.write_timestamp(&self.queries, start);
        Some((&self.queries, start + 1))
    }

    fn report(&self, gpu: &RenderResources, label: &str) {
        assert_eq!(self.next.load(Ordering::Relaxed), N);
        let ticks = timing::clock::read_ticks(gpu, &self.queries);
        let scale = f64::from(gpu.1.get_timestamp_period()) / 1000.;
        let (pairs, remainder) = ticks.as_chunks::<2>();
        assert!(remainder.is_empty() && pairs.len() == N);
        for pair in pairs {
            assert!(pair[1] > pair[0]);
            let us = f64::from(u32::try_from(pair[1] - pair[0]).unwrap()) * scale;
            eprintln!("queue_build_us,{label},{us:.4}");
        }
    }
}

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
    clock: Option<Arc<QueueClock>>,
) -> Option<Arc<Scheduler>> {
    if !route.queued() {
        return None;
    }
    let mut scheduler = Scheduler::for_capture(renderer, route);
    route.configure(&mut scheduler);
    scheduler.clock = clock;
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
    let detailed = app.is_plugin_added::<RenderDiagnosticsPlugin>();
    let cam = camera_pair(app);
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: POOL_BYTES,
    });
    let id = render_id(app, cam);
    let glass = pane(app, Transform::IDENTITY, AlphaMode::Blend);
    wait_mixed(app, cam);
    let w = app.sub_app_mut(RenderApp).world_mut();
    let renderer = &w.resource::<Host>().pipes.renderer;
    let gpu = renderer.gpu.clone();
    let clock = (detailed && route.queued()).then(|| Arc::new(QueueClock::new(&gpu)));
    let mut provider = ProviderView::new::<Ghosts>(w.resource::<RenderDevice>()).unwrap();
    let monitor = install_queue(renderer, route, &mut provider, clock.clone());
    let builds = monitor
        .as_ref()
        .map_or_else(Arc::default, |s| s.records.clone());
    if detailed {
        w.init_resource::<CpuProfile>();
    }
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
        if detailed {
            if let Some(timer) = &clock {
                timer.next.store(0, Ordering::Relaxed);
            }
            diagnostics(app, &label, route);
            check_draws(app, case, route);
            if let Some(timer) = &clock {
                timer.report(&gpu, &label);
            }
        } else {
            serial(app, &label);
        }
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

fn check_draws(app: &App, case: bins::Case, route: Route) {
    if !route.queued() {
        return;
    }
    let profile = app.sub_app(RenderApp).world().resource::<CpuProfile>();
    let counts = profile.last_bins().unwrap();
    let mesh = match case {
        bins::Case::Sparse => 8,
        bins::Case::Edge | bins::Case::Crossing => 32,
        bins::Case::Tilted | bins::Case::Full => 256,
    };
    let draws = profile.queued_draws();
    assert_eq!(counts.mesh, mesh as usize);
    if route.rectangular() {
        let batches = 256u32.div_ceil(trial_width());
        assert_eq!(draws, batches);
        assert_eq!(profile.batch_instances(), 2 * u64::from(batches));
        eprintln!("instances,{case:?},{route:?},{}", profile.batch_instances());
    } else {
        assert_eq!(draws, if route == Route::Masked { mesh } else { 256 });
    }
    eprintln!("draws,{case:?},{route:?},{draws},{counts:?}");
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

fn diagnostic_paths() -> Vec<DiagnosticPath> {
    let mut paths = vec![
        DiagnosticPath::const_new("render/mesh_batches/elapsed_gpu"),
        DiagnosticPath::const_new("render/surface_blend/elapsed_gpu"),
    ];
    if replay::selected().is_some() && trial_width() == 256 {
        paths.push(DiagnosticPath::const_new(
            "render/mesh_batches/ordinary/elapsed_gpu",
        ));
        if replay::queue().is_some() {
            paths.push(DiagnosticPath::const_new(
                "render/mesh_batches/deep_arguments/elapsed_gpu",
            ));
            paths.push(DiagnosticPath::const_new(
                "render/mesh_batches/deep_consume/elapsed_gpu",
            ));
        }
    }
    paths
}

fn diagnostics(app: &mut App, label: &str, route: Route) {
    let profile = |app: &App| {
        app.sub_app(RenderApp)
            .world()
            .resource::<CpuProfile>()
            .take()
    };
    profile(app);
    let mut samples = Samples::next(app, N, diagnostic_paths());
    let mut gpu_rows = Vec::new();
    for _ in 0..N + DRAIN {
        app.update();
        if let Some(times) = samples.read(app) {
            gpu_rows.push(times);
        }
        if samples.complete() {
            break;
        }
    }
    samples.verify(label);
    for row in gpu_rows {
        if let [_, _, ordinary, rest @ ..] = row.as_slice() {
            let (arguments, consume) = match rest {
                [] => (0., 0.),
                [a, c] => (*a, *c),
                _ => unreachable!(),
            };
            eprintln!(
                "deep_us,{label},{:.4},{:.4},{:.4}",
                ordinary * 1000.,
                arguments * 1000.,
                consume * 1000.
            );
        }
        eprintln!(
            "passes_us,{label},{:.4},{:.4}",
            row[0] * 1000.,
            row[1] * 1000.
        );
    }
    // Header creation already includes batch planning. Exclude the profiling
    // replay and the drain frames. Cloud projection runs twice per update.
    let rows = profile(app);
    let column = |key| {
        rows.iter()
            .filter_map(|&(k, v)| (key == k).then_some(v * 1000.))
            .collect::<Vec<_>>()
    };
    let [project, include, headers, geometry, bind, encode, status] = [
        "cpu_project_bins",
        "cpu_include_clouds",
        "cpu_headers",
        "cpu_geometry",
        "cpu_scratch_bind",
        "cpu_encode",
        "cpu_status",
    ]
    .map(column);
    for stage in [&include, &headers, &geometry, &bind, &encode, &status] {
        assert_eq!(stage.len(), project.len());
    }
    let build = column("cpu_build_queue");
    let record = column("cpu_record_queue");
    assert_eq!(
        record.len(),
        if route.deferred() || matches!(route, Route::Inline | Route::Both) {
            project.len()
        } else {
            0
        }
    );
    let clouds = column("cpu_project_cloud");
    assert_eq!(build.len(), if route.queued() { project.len() } else { 0 });
    assert_eq!(clouds.len(), 2 * project.len());
    for i in 0..N {
        let prep = project[i]
            + include[i]
            + clouds[i * 2]
            + clouds[i * 2 + 1]
            + headers[i]
            + geometry[i]
            + bind[i];
        eprintln!(
            "host_us,{label},{prep:.4},{:.4},{:.4},{:.4}",
            build.get(i).copied().unwrap_or_default() + record.get(i).copied().unwrap_or_default(),
            encode[i],
            status[i]
        );
    }
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn qualify_bevy_queue() {
    configured_case(setup, exercise);
}

#[test]
#[ignore = "Requires the supervised GPU harness and GPU timestamps"]
fn diagnose_bevy_queue() {
    configured_case(
        |app| {
            app.add_plugins(RenderDiagnosticsPlugin);
            setup(app);
        },
        exercise,
    );
}
