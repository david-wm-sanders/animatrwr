//! D.6. Fixed poses only. Cache the screen layout, never a visibility result.
//! Run each path in its own release test process on the same idle adapter.
mod camera_colour;
use gpu_benchmark::{self as driver, supervision};
mod occupancy;
mod output;
mod sparse_trial;

use super::*;
use crate::{
    VoxelPath, VoxelRenderStatus,
    render::{
        diagnostics::visibility::VisibilitySweep,
        surface::tests::{headless_path, profile, screenshot},
    },
};
use bevy::{
    core_pipeline::schedule::{Core3d, Core3dSystems},
    diagnostic::DiagnosticsStore,
    render::{
        diagnostic::RenderDiagnosticsPlugin,
        renderer::{RenderAdapterInfo, RenderContext},
    },
};
use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
use profile::report;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Path {
    Medium,
    High,
    Trial,
}

#[derive(Resource)]
struct Fixed {
    recorded: std::sync::atomic::AtomicU32,
    scissor: Option<URect>,
    visibility: Option<Buffer>,
    gather: Gather,
    scan: Scan,
    prep: std::sync::Mutex<Vec<[f64; 2]>>,
    stats: std::sync::OnceLock<GatherStats>,
    layout: Layout,
    scratch: Scratch,
    compositor: Compositor,
    draws: Vec<Entity>,
    fades: Vec<SurfaceFade>,
}

impl Fixed {
    fn new(app: &App, mixed: bool) -> Self {
        // The explicit camera background fixtures read full Lane records.
        Self::with_output(app, mixed, OutputLayout::Padded)
    }

    fn with_output(app: &App, mixed: bool, output: OutputLayout) -> Self {
        // Preserve the historical D.6 dense profiling fixtures.
        let mut fixed = Self::with_storage(app, mixed, output, None);
        fixed.enable_compaction(app);
        fixed
    }

    fn enable_compaction(&mut self, app: &App) {
        self.visibility = Some(Scratch::compaction_buffer(
            app.sub_app(RenderApp).world(),
            &self.layout,
        ));
    }

    fn with_storage(
        app: &App,
        mixed: bool,
        output: OutputLayout,
        tiles: Option<(u32, u32)>,
    ) -> Self {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        let view = world.get::<ExtractedView>(route.view).unwrap();
        let mut layout = route.layout(app.world(), world, view);
        let pool = tiles.map(|(side, capacity)| {
            sparse::Pool::new(world.resource(), &mut layout, side, capacity)
                .expect("unsupported sparse surface budget or device limits")
        });
        let scratch = Scratch::new(world, &layout, pool, None);
        Self::assemble(app, mixed, output, layout, scratch)
    }

    fn assemble(
        app: &App,
        mixed: bool,
        output: OutputLayout,
        layout: Layout,
        scratch: Scratch,
    ) -> Self {
        let route = app.sub_app(RenderApp).world().resource::<Route>();
        let storage_side = scratch.pool.as_ref().map_or(1, |p| p.side);
        let size = layout.size;
        let compositor = Compositor::build(app, Some(size), output, storage_side);
        let draws = route.draws.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        let fades = (0..draws.len())
            .map(|i| SurfaceFade::Uniform(if mixed && i % 2 == 0 { 0.5 } else { 1. }))
            .collect();
        eprintln!(
            "layout,{},{},{},{}",
            draws.len(),
            route.runs,
            layout.pages.len(),
            layout.bytes
        );
        Self {
            recorded: default(),
            scissor: None,
            visibility: None,
            gather: if scratch.pool.is_some() {
                Gather::Batched
            } else {
                Gather::Individual
            },
            scan: Scan::Full,
            prep: default(),
            stats: default(),
            layout,
            scratch,
            compositor,
            draws,
            fades,
        }
    }
}

impl Fixed {
    // Charge every frame for the same work a changed pose would require
    // once the common clipping and atlas layout are available.
    fn candidates(&self, device: &RenderDevice, profile: bool) -> Option<tiles::Uploaded> {
        if self.scan == Scan::Full {
            return None;
        }
        let start = profile.then(Instant::now);
        let directory = self.scan.directory(device, &self.layout)?;
        let upload = profile.then(Instant::now);
        let buffer = directory.upload(device);
        if let (Some(start), Some(upload)) = (start, upload) {
            let times = [upload.duration_since(start), upload.elapsed()];
            self.prep
                .lock()
                .unwrap()
                .push(times.map(|t| t.as_secs_f64() * 1000.));
        }
        Some(buffer)
    }

    fn report_tiles(&self, label: &str, count: usize) {
        let times = self.prep.lock().unwrap();
        if times.is_empty() {
            return;
        }
        for (i, kind) in ["build_cpu", "upload_cpu"].into_iter().enumerate() {
            let mut samples: Vec<_> = times.iter().take(count).map(|t| t[i]).collect();
            assert_eq!(samples.len(), count);
            report(kind, label, &mut samples);
        }
    }
}

// One optimiser pass in the normal camera schedule. No reference replay,
// staging, coverage readback or second queue submission.
fn record(world: &World, mut ctx: RenderContext) {
    let Some(fixed) = world.get_resource::<Fixed>() else {
        return;
    };
    let mask = compose_layers(world, &mut ctx, fixed);
    let recorder = ctx.diagnostic_recorder();
    let encoder = ctx.command_encoder();
    let diag = recorder.as_deref();
    let span = diag.time_span(encoder, "surface_blend");
    let view = world.resource::<Route>().view;
    let split = world.contains_resource::<SplitPasses>();
    fixed
        .compositor
        .trial
        .blend_region(world, view, encoder, fixed.scissor, split, mask.as_ref());
    span.end(encoder);
    if split {
        let span = diag.time_span(encoder, "surface_resolve");
        let target = world.get::<bevy::render::view::ViewTarget>(view).unwrap();
        let colour = target.get_color_attachment();
        assert!(colour.resolve_target.is_some());
        drop(encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("isolated surface resolve"),
            color_attachments: &[Some(colour)],
            ..default()
        }));
        span.end(encoder);
    }
}

fn compose_layers(world: &World, ctx: &mut RenderContext, fixed: &Fixed) -> Option<Buffer> {
    let id = driver::attempted(world);
    assert_ne!(
        fixed
            .recorded
            .swap(id, std::sync::atomic::Ordering::Relaxed),
        id,
        "duplicate trial pass"
    );
    let route = world.resource::<Route>();
    assert!(route.draws.iter().map(|(id, _)| id).eq(&fixed.draws));
    assert_eq!(world.resource::<DrawGroups>().atlas_view, Some(route.view));
    let frame = Frame {
        world,
        layout: &fixed.layout,
        scratch: &fixed.scratch,
        fades: &fixed.fades,
        audit: None,
    };
    let recorder = ctx.diagnostic_recorder();
    let diag = recorder.as_deref();
    let encoder = ctx.command_encoder();
    let comp = &fixed.compositor;
    let capture = world.get_resource::<sparse_trial::BeforeSort>();
    let stats = frame.gather(encoder, comp, fixed.gather, fixed.visibility.as_ref(), diag);
    fixed.stats.get_or_init(|| stats);
    if let Some(reading) = world.get_resource::<sparse_trial::Demand>() {
        reading.record(
            world.resource(),
            encoder,
            fixed.scratch.pool.as_ref().unwrap(),
        );
    }
    // Sorting reuses the owner word for links. Preserve it only in the
    // untimed sparse comparison, after all pages have been gathered.
    if let Some(pass) = capture {
        let copy = &pass.winners;
        encoder.copy_buffer_to_buffer(&fixed.scratch.winners, 0, copy, 0, copy.size());
    }
    let directory = fixed.candidates(world.resource(), diag.is_some());
    assert!(
        !fixed.scan.listed() || directory.is_some(),
        "missing dispatch list"
    );
    comp.compose(
        world,
        encoder,
        &fixed.scratch,
        true,
        directory.as_ref().map(|data| (fixed.scan, data)),
        diag,
    );
    // Keep the exact buffer that drove this dispatch alive for the blend.
    (fixed.scan == Scan::Masked16).then(|| directory.unwrap().buffer)
}

fn verify_trial(world: &World) {
    if let Some(fixed) = world.get_resource::<Fixed>() {
        assert_eq!(
            fixed.recorded.load(std::sync::atomic::Ordering::Relaxed),
            driver::attempted(world),
            "trial pass skipped"
        );
    }
}

fn setup(path: Path, profile: bool) -> App {
    setup_with(path, profile, |_| {})
}

fn setup_with(path: Path, profile: bool, configure: impl FnOnce(&mut App)) -> App {
    let prefs = if path == Path::Medium {
        VoxelRenderPreferences::new(VoxelPath::ComputeIndirect, default())
    } else {
        VoxelRenderPreferences::compacted()
    };
    let mut app = headless_path(prefs, |app| {
        configure(app);
        driver::install(app, profile);
        if profile {
            app.add_plugins(RenderDiagnosticsPlugin);
            app.sub_app_mut(RenderApp).insert_resource(VisibilitySweep {
                cutoff_px: 16,
                count_work: false,
            });
        }
        if path == Path::Trial {
            let render = app.sub_app_mut(RenderApp);
            render.init_resource::<sparse_trial::SharedBudget>();
            hybrid::before_compaction(render, redirect);
            render.add_systems(
                bevy::render::renderer::RenderGraph,
                verify_trial.after(bevy::render::renderer::RenderGraphSystems::Submit),
            );
            render.add_systems(
                Core3d,
                record
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::EarlyPostProcess),
            );
        }
    });
    supervision::admit(&mut app, "startup").unwrap();
    app
}

fn single(app: &mut App) -> Entity {
    let model = parse_voxel_model(&owners::vanilla("soldier_cowboy_pink.xml")).unwrap();
    let clips = parse_animation_asset(&owners::vanilla("soldier_animations.xml")).unwrap();
    let model = app.world_mut().resource_mut::<Assets<_>>().add(model);
    let clips = app.world_mut().resource_mut::<Assets<_>>().add(clips);
    owners::spawn(app, model, clips, "running", 0.)
}

fn ready(app: &mut App, path: Path, camera: Entity, count: usize) {
    update_until(app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .is_some_and(|r| {
                r.active() == Some(VoxelPath::ComputeIndirect)
                    && r.submitted() == count
                    && r.compacted as usize == if path == Path::Medium { 0 } else { count }
            })
    });
    if path == Path::Trial {
        let view = app.world().get::<RenderEntity>(camera).unwrap().id();
        app.sub_app_mut(RenderApp).insert_resource(Route {
            view,
            runs: 0,
            members: Vec::new(),
            compact: None,
            draws: Vec::new(),
        });
        wait(app, count);
    }
}

const SAMPLES: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scene {
    Single,
    Full,
    Partial,
}

fn scene(path: Path, profile: bool, scene: Scene) -> (App, Entity, usize) {
    scene_with_grid(path, profile, scene, spawn_grid)
}

// Untimed parity checks cover additions to the original roster. Keep the
// fixed-grid requirement for timing and the historical sparse comparisons.
fn review_scene(path: Path, scene: Scene) -> (App, Entity, usize) {
    scene_with_grid(path, false, scene, |app| {
        let actors = installed_grid(app);
        assert!(actors.len() >= 266);
        eprintln!("review grid: {} actors", actors.len());
        actors
    })
}

fn scene_with_grid(
    path: Path,
    profile: bool,
    scene: Scene,
    spawn_grid: fn(&mut App) -> Vec<Entity>,
) -> (App, Entity, usize) {
    let mut app = setup(path, profile);
    let grid = scene != Scene::Single;
    let camera = camera(
        &mut app,
        Transform::from_xyz(0., 28., if grid { 1250. } else { 100. }),
    );
    // Keep D.6's sRGB fixture reproducible alongside the viewer's linear target.
    if std::env::var_os("RWR_CAMERA_HDR").is_some() {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    let count = if grid {
        spawn_grid(&mut app).len()
    } else {
        single(&mut app);
        1
    };
    let count = if scene == Scene::Partial {
        ready(
            &mut app,
            if path == Path::Trial {
                Path::High
            } else {
                path
            },
            camera,
            count,
        );
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation
            .z = 375.;
        update_until(&mut app, |a| {
            a.world()
                .resource::<VoxelRenderStatus>()
                .view(camera)
                .is_some_and(|r| (1..count).contains(&r.expected) && r.submitted() == r.expected)
        });
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .unwrap()
            .expected
    } else {
        count
    };
    ready(&mut app, path, camera, count);
    (app, camera, count)
}

fn resize(app: &mut App, camera: Entity, side: u32) {
    resize_view(app, camera, UVec2::splat(side));
}

fn resize_view(app: &mut App, camera: Entity, size: UVec2) {
    replace_target(app, camera, size);
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    let world = app.sub_app(RenderApp).world();
    assert_eq!(
        world.get::<ExtractedView>(view).unwrap().viewport.zw(),
        size
    );
}

fn replace_target(app: &mut App, camera: Entity, size: UVec2) {
    supervision::admit(app, &format!("resize {}x{}", size.x, size.y)).unwrap();
    let start = driver::completed(app);
    let image = target(app, size.x, size.y);
    app.world_mut().entity_mut(camera).insert(image);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(driver::completed(app), start + 10);
}

fn run(path: Path, profile: bool, grid: Scene) {
    let output = match std::env::var("RWR_SURFACE_OUTPUT").as_deref() {
        Err(_) | Ok("compact") => OutputLayout::Compact,
        Ok("padded") => OutputLayout::Padded,
        Ok("packed") => OutputLayout::Packed,
        _ => panic!("use compact, padded or packed for RWR_SURFACE_OUTPUT"),
    };
    let gather = match std::env::var("RWR_SURFACE_GATHER").as_deref() {
        Err(_) | Ok("individual") => Gather::Individual,
        Ok("batched") => Gather::Batched,
        _ => panic!("use individual or batched for RWR_SURFACE_GATHER"),
    };
    let scan = match std::env::var("RWR_SURFACE_TILES").as_deref() {
        Err(_) | Ok("full") => Scan::Full,
        Ok("8") => Scan::Tile8,
        Ok("16") => Scan::Tile16,
        _ => panic!("use full, 8 or 16 for RWR_SURFACE_TILES"),
    };
    let (mut app, camera, count) = scene(path, profile, grid);
    let adapter = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderAdapterInfo>();
    eprintln!(
        "adapter,{}, {:?},profile={profile}",
        adapter.name, adapter.backend
    );
    for side in [SIZE, 512] {
        resize(&mut app, camera, side);
        for mixed in [false, true] {
            if mixed && path != Path::Trial {
                continue;
            }
            if path == Path::Trial {
                let mut fixed = Fixed::with_output(&app, mixed, output);
                eprintln!("output,{output:?},{}", fixed.compositor.trial.output.size());
                fixed.gather = gather;
                fixed.scan = scan;
                eprintln!("scan,{scan:?}");
                if scan != Scan::Full {
                    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
                    // Do not publish full-scan timings under a tile label.
                    scan.directory(device, &fixed.layout)
                        .expect("directory must fit benchmark")
                        .report();
                }
                app.sub_app_mut(RenderApp).insert_resource(fixed);
            }
            let label = format!("{path:?},{count},{side},{mixed}");
            for _ in 0..60 {
                app.update();
            }
            if profile {
                gpu(&mut app, &label, path, SAMPLES);
            } else {
                wall(&mut app, &label);
            }
            let render = app.sub_app_mut(RenderApp);
            if let Some(fixed) = render.world_mut().remove_resource::<Fixed>() {
                fixed.report_tiles(&label, SAMPLES);
                let stats = fixed.stats.get().unwrap();
                eprintln!(
                    "gather,{label},{gather:?},{},{}",
                    stats.dispatches, stats.bytes
                );
            }
            if path != Path::Trial {
                ready(&mut app, path, camera, count);
            }
        }
    }
}

fn serial_latency(app: &mut App, label: &str, samples: usize) {
    let start = driver::completed(app);
    // Keep the supervisor's file I/O outside the measured interval.
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>();
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        let now = Instant::now();
        app.update();
        times.push(now.elapsed().as_secs_f64() * 1000.);
        if let Some(guard) = &mut guard {
            guard.progress(driver::completed(app), false).unwrap();
        }
    }
    if let Some(guard) = guard {
        app.sub_app_mut(RenderApp).insert_resource(guard);
    }
    assert_eq!(
        usize::try_from(driver::completed(app) - start).unwrap(),
        samples
    );
    report("serial_frame_ms", label, &mut times);
}

fn wall(app: &mut App, label: &str) {
    serial_latency(app, label, SAMPLES);
    // Collect allocator peaks outside both timing loops.
    let mut peak = None;
    for _ in 0..16 {
        app.update();
        let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
        if let Some(r) = device.wgpu_device().generate_allocator_report() {
            peak = peak.max(Some(r.total_allocated_bytes));
        }
    }
    eprintln!("memory,{label},{peak:?}");
    driver::summary(app, label).unwrap();
}

fn gpu(app: &mut App, label: &str, path: Path, samples: usize) {
    // Ignore stale High spans left in the store after the trial took over.
    let mut names = vec!["main_opaque_pass_3d".to_owned()];
    if path == Path::High {
        names.extend(["voxel_clear", "voxel_depth", "voxel_mask", "voxel_scan"].map(str::to_owned));
    } else if path == Path::Trial {
        let fixed = app.sub_app(RenderApp).world().resource::<Fixed>();
        for i in 0..fixed.layout.pages.len() {
            if fixed.visibility.is_some() {
                names.push(format!("page{i}_compact"));
            }
            names.extend(["raster", "gather"].map(|pass| format!("page{i}_{pass}")));
        }
        if fixed.scan == Scan::Listed16 {
            names.push("output_clear".into());
        }
        names.extend(["rectangle_scan", "surface_blend"].map(str::to_owned));
        if app
            .sub_app(RenderApp)
            .world()
            .contains_resource::<SplitPasses>()
        {
            names.extend((0..fixed.layout.pages.len()).map(|i| format!("page{i}_clear")));
            names.push("surface_resolve".into());
        }
    }
    gpu_spans(app, label, &names, samples);
}

fn gpu_spans(app: &mut App, label: &str, names: &[String], samples: usize) {
    let pages = app
        .sub_app(RenderApp)
        .world()
        .get_resource::<Fixed>()
        .map_or(0, |fixed| {
            // Exclude warm-up. Only the requested frames count, before drain.
            fixed.prep.lock().unwrap().clear();
            fixed.layout.pages.len()
        });
    let first = driver::completed(app) + 1;
    let mut batch = profile::Batch::new(first, samples, names, pages);
    for _ in 0..samples + profile::DRAIN {
        app.update();
        batch.observe(
            app.world().resource::<DiagnosticsStore>(),
            driver::completed(app),
        );
        if batch.complete() {
            break;
        }
    }
    driver::summary(app, label).unwrap();
    batch.report(label);
}

// Exercise the exact in-schedule path used by the timing fixture, including
// the shader variant without audit writes. Compare final resolved images.
fn images(path: Path, grid: Scene) -> [Vec<u8>; 2] {
    let (mut app, camera, _) = review_scene(path, grid);
    [SIZE, 512].map(|side| {
        resize(&mut app, camera, side);
        if path == Path::Trial {
            let fixed = Fixed::with_output(&app, false, OutputLayout::Padded);
            app.sub_app_mut(RenderApp).insert_resource(fixed);
        }
        let opaque = screenshot(&mut app, camera);
        assert_eq!(opaque.len(), (side * side * 4) as usize);
        assert!(
            opaque
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| *p != [0, 255, 0, 255])
        );
        if path == Path::Trial {
            // Isolate the stride change before comparing against the opaque
            // renderer, which has a different blend and resolve path.
            app.sub_app_mut(RenderApp)
                .world_mut()
                .remove_resource::<Fixed>();
            let compact = Fixed::with_output(&app, false, OutputLayout::Compact);
            app.sub_app_mut(RenderApp).insert_resource(compact);
            identical(&opaque, &screenshot(&mut app, camera));
            let compare = |app: &mut App, expected: &[u8]| {
                for scan in [Scan::Full, Scan::Tile8, Scan::Tile16] {
                    {
                        let world = app.sub_app_mut(RenderApp).world_mut();
                        let mut fixed = world.resource_mut::<Fixed>();
                        fixed.gather = Gather::Batched;
                        fixed.scan = scan;
                    }
                    identical(expected, &screenshot(app, camera));
                }
            };
            compare(&mut app, &opaque);
            {
                let mut fixed = app
                    .sub_app_mut(RenderApp)
                    .world_mut()
                    .resource_mut::<Fixed>();
                fixed.scan = Scan::Full;
                fixed.gather = Gather::Individual;
            }
            for fade in app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<Fixed>()
                .fades
                .iter_mut()
                .step_by(2)
            {
                *fade = SurfaceFade::Uniform(0.5);
            }
            let fade = screenshot(&mut app, camera);
            assert_ne!(opaque, fade);
            compare(&mut app, &fade);
            app.sub_app_mut(RenderApp)
                .world_mut()
                .remove_resource::<Fixed>();
        }
        opaque
    })
}

#[test]
#[ignore = "requires the installed vanilla models and High with 4x MSAA"]
fn scheduled_opaque_parity() {
    let mut mismatches = 0;
    for grid in [Scene::Single, Scene::Full, Scene::Partial] {
        let reference = images(Path::Medium, grid);
        for path in [Path::High, Path::Trial] {
            let rendered = images(path, grid);
            for ((a, b), side) in reference.iter().zip(rendered).zip([SIZE, 512]) {
                assert_eq!(a.len(), b.len());
                if let Some(i) = a.iter().zip(&b).position(|(x, y)| x != y) {
                    let differences = a
                        .iter()
                        .zip(&b)
                        .map(|(x, y)| x.abs_diff(*y))
                        .filter(|&d| d != 0);
                    eprintln!(
                        "{grid:?} {side} Medium vs {path:?}: {} changed bytes, max delta {}, first byte {i}: {} vs {}",
                        differences.clone().count(),
                        differences.max().unwrap(),
                        a[i],
                        b[i]
                    );
                    mismatches += 1;
                }
            }
        }
    }
    assert_eq!(mismatches, 0, "opaque renderer comparisons failed");
}

#[test]
#[ignore = "requires the installed vanilla models and High with 4x MSAA"]
fn trial_releases_the_whole_view_and_recovers() {
    let mut app = setup(Path::Trial, false);
    let eye = Transform::from_xyz(0., 28., 100.);
    let first = camera(&mut app, eye);
    let actor = single(&mut app);
    let baseline = begin(&mut app, first, 1);
    let original = app.sub_app(RenderApp).world().resource::<Route>().draws[0].0;
    let slot = app
        .sub_app(RenderApp)
        .world()
        .resource::<CharacterTable>()
        .slot(original)
        .unwrap();
    let bypassed = |a: &App| {
        let world = a.sub_app(RenderApp).world();
        world.resource::<Route>().draws.is_empty()
            && world.resource::<DrawGroups>().atlas_view.is_none()
    };
    // No trial resources may be used by an unsupported or different camera.
    app.world_mut().entity_mut(first).insert(Msaa::Off);
    update_until(&mut app, bypassed);
    app.world_mut().entity_mut(first).insert(Msaa::Sample4);
    wait(&mut app, 1);
    app.world_mut().get_mut::<Camera>(first).unwrap().is_active = false;
    let other = camera(&mut app, eye);
    ready(&mut app, Path::High, other, 1);
    assert!(bypassed(&app));
    let reference = screenshot(&mut app, other);
    app.world_mut().despawn(actor);
    app.update();
    single(&mut app);
    app.world_mut().despawn(other);
    app.world_mut().get_mut::<Camera>(first).unwrap().is_active = true;
    wait(&mut app, 1);
    let world = app.sub_app(RenderApp).world();
    let replacement = world.resource::<Route>().draws[0].0;
    assert_ne!(original, replacement);
    let table = world.resource::<CharacterTable>();
    assert_eq!(table.slot(original), None);
    assert_eq!(table.slot(replacement), Some(slot));
    let compositor = Compositor::new(&app);
    identical(&baseline, &compositor.render(&app, false, |_| {}));
    let mut fixed = Fixed::new(&app, false);
    fixed.gather = Gather::Batched;
    app.sub_app_mut(RenderApp).insert_resource(fixed);
    identical(&reference, &screenshot(&mut app, first));
}

#[test]
#[ignore = "matched release comparison with vanilla models, an idle GPU and timestamps"]
fn surface_cost() {
    let path = match std::env::var("RWR_SURFACE_PATH").as_deref() {
        Ok("medium") => Path::Medium,
        Ok("high") => Path::High,
        Ok("trial") => Path::Trial,
        _ => panic!("set RWR_SURFACE_PATH to medium, high or trial"),
    };
    let profile = std::env::var_os("RWR_SURFACE_GPU").is_some();
    let scene = match std::env::var("RWR_SURFACE_GRID").as_deref() {
        Ok("partial") => Scene::Partial,
        Ok("1") => Scene::Full,
        Err(_) => Scene::Single,
        _ => panic!("use 1 or partial for RWR_SURFACE_GRID"),
    };
    run(path, profile, scene);
}
