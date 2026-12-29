//! Plan 37 4G. Fixed projected cloud bounds are valid only while both arms
//! and the camera remain stationary. Run each measurement in a fresh process.
use super::*;
use bevy_msaa_oit::{MsaaOit, experimental::TileBatching};

const EYE: f32 = 60.;
const FRAMES: usize = 60;

pub(super) fn capacity(layout: &CloudLayout) -> u32 {
    layout
        .words
        .iter()
        .map(|r| sparse::extent(*r, SIDE).element_product())
        .sum()
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Disabled,
    Clouds,
    Mixed,
    Deep,
    Moving,
    Wide,
}

#[derive(Component)]
struct MovingPane;

fn animate_pane(mut pane: Single<&mut Transform, With<MovingPane>>, mut frame: Local<u16>) {
    *frame = (*frame + 1) % 60;
    pane.translation.y = 1. + 1.5 * (std::f32::consts::TAU * f32::from(*frame) / 60.).sin();
}

impl Case {
    fn scene(self, size: UVec2, profile: bool, plugin: bool) -> (App, Entity) {
        let path = if self == Self::Disabled {
            Path::High
        } else {
            Path::Trial
        };
        let mut app = setup_with(path, profile, |a| {
            if plugin {
                a.add_plugins(bevy_msaa_oit::MsaaOitPlugin);
            }
        });
        let cam = camera(&mut app, Transform::from_xyz(0., 1., EYE));
        app.world_mut().entity_mut(cam).insert(bevy::camera::Hdr);
        let clips = app
            .world_mut()
            .resource_mut::<Assets<_>>()
            .add(crate::plugin_tests::clips());
        let actors = [LinearRgba::RED, LinearRgba::BLUE].map(|colour| {
            let mut arm = crate::plugin_tests::arm();
            for p in &mut arm.points {
                p.color = colour;
            }
            let model = app.world_mut().resource_mut::<Assets<_>>().add(arm);
            owners::spawn(&mut app, model, clips.clone(), "swing", 0.)
        });
        ready(&mut app, path, cam, 2);
        for (actor, z) in actors.into_iter().zip([2., -2.]) {
            app.world_mut()
                .get_mut::<Transform>(actor)
                .unwrap()
                .translation
                .z = z;
        }
        resize_view(&mut app, cam, size);
        (app, cam)
    }

    fn panes(self, app: &mut App, cam: Entity, size: UVec2, plugin: bool) {
        if self == Self::Clouds {
            return;
        }
        let projection = app.world().get::<Camera>(cam).unwrap().clip_from_view();
        // Twelve layers beat the eight-key fast path. Limit their projected
        // width to six pixels to keep even a single 16x16 bin within budget.
        let width = 12. * EYE / (projection.x_axis.x * size.as_vec2().x);
        let layers: u16 = if self == Self::Deep { 12 } else { 1 };
        for i in 0..layers {
            let pane = sloping_wall(app, AlphaMode::Blend);
            let transform = if self == Self::Deep {
                Transform::from_xyz(0., 1., (f32::from(i) - 5.5) * 0.1).with_scale(Vec3::new(
                    width / 100.,
                    0.04,
                    1.,
                ))
            } else if self == Self::Wide {
                // A front-facing rectangle covering half of each viewport dimension.
                Transform::from_xyz(0., 1., 0.).with_scale(Vec3::new(
                    EYE / (projection.x_axis.x * 100.),
                    EYE / (projection.y_axis.y * 100.),
                    1.,
                ))
            } else {
                wall_transform().with_scale(Vec3::new(0.09, 0.04, 1.))
            };
            let mut entity = app.world_mut().entity_mut(pane);
            entity.insert(transform);
            if self == Self::Moving {
                entity.insert(MovingPane);
            }
            if plugin && self != Self::Disabled {
                entity.insert(bevy_msaa_oit::MsaaOitParticipant);
            } else if self != Self::Disabled {
                entity.insert((Participant(u32::from(i)), RenderLayers::layer(LAYER)));
            }
        }
    }

    fn prepare(self, app: &mut App, size: UVec2) {
        if self == Self::Disabled {
            return;
        }
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        let view = world.get::<ExtractedView>(route.view).unwrap();
        let limits = world.resource::<RenderDevice>().limits();
        assert_eq!(world.get::<Msaa>(route.view), Some(&Msaa::Sample4));
        assert_eq!(
            world
                .get::<ViewTarget>(route.view)
                .unwrap()
                .main_texture_format(),
            TextureFormat::Rgba16Float
        );
        let layout = route
            .try_layout(
                app.world(),
                world,
                view,
                WinnerFormat::DepthOwner,
                limits
                    .max_buffer_size
                    .min(limits.max_storage_buffer_binding_size),
            )
            .unwrap();
        assert_eq!(layout.size, size);
        let grid = Grid::new(size.x, size.y);
        let clouds = self == Self::Clouds;
        let mesh = if clouds {
            0
        } else {
            let (panes, tiles) = project(world.resource(), view, false, Pathway::selected());
            let bins = tiles.iter().filter(|t| !t.draws.is_empty()).count();
            assert!(bins > 0);
            eprintln!("bins,{bins},{}", panes.len());
            BUDGET
                + HEADER
                + (2 * 4 * u64::from(TILE * TILE) + 2) * 4
                + grid.count as u64 * 4
                + bins as u64 * HEADER
                + size_of_val(panes.as_slice()) as u64
                + 32
        };
        // Admit both full-screen clouds before allocating the smaller projected
        // pool. The historical cloud-only control uses shaded winners.
        let format = if clouds {
            WinnerFormat::Shaded
        } else {
            WinnerFormat::DepthOwner
        };
        let account = SharedBudget::mixed();
        let _grant = account
            .mixed_view(size, format, mesh, &limits)
            .expect("4B budget");
        let (dense, total) = account.trial_peak();
        let tiles = capacity(&layout);
        // SharedBudget includes the slot directory and reservation counter
        // in its winner charge. Only the sample data lives in the winner buffer.
        let winners = u64::from(tiles * SIDE * SIDE * 4) * format.stride();
        let slots = (u64::from(tiles) + 1) * 4;
        eprintln!(
            "budget,{dense},{total},{mesh},{winners},{}",
            total - dense + winners + slots
        );
        if clouds {
            let mut fixed = fixture(app, Scan::Full, Some((SIDE, tiles)));
            fixed.fades.fill(SurfaceFade::Uniform(0.5));
            assert_eq!(fixed.scratch.winners.size(), winners);
            assert_eq!(fixed.scratch.pool.as_ref().unwrap().slots.size(), slots);
            app.sub_app_mut(RenderApp).insert_resource(fixed);
        } else {
            let live = Live::allocate(world, 0.5, layout);
            assert_eq!(live.scratch.winners.size(), winners);
            assert_eq!(live.scratch.pool.as_ref().unwrap().slots.size(), slots);
            app.sub_app_mut(RenderApp).insert_resource(live);
        }
    }

    fn verify(self, app: &mut App, cam: Entity, size: UVec2) {
        let image = screenshot(app, cam);
        // Keep replay evidence only when investigating a hash mismatch.
        if std::env::var_os("RWR_SURFACE_DUMP").is_some() {
            let dir = std::path::PathBuf::from(std::env::var_os("RWR_GPU_GUARD").unwrap());
            std::fs::write(dir.join("capture.rgba"), &image).unwrap();
        }
        let centre = checks::pixel(&image, size.x, size.x / 2, size.y / 2);
        eprintln!("proof,{centre:?},{}", blake3::hash(&image));
        // Front red, optional black glass, rear blue, green background.
        let transmittance = match self {
            Self::Disabled => {
                assert!(matches_colour(centre, Vec3::X));
                return;
            }
            Self::Clouds => 1.,
            Self::Mixed | Self::Moving | Self::Wide => 0.5,
            Self::Deep => 1. / 4096.,
        };
        assert!(matches_colour(
            centre,
            Vec3::new(0.5, 0.25 * transmittance, 0.25 * transmittance)
        ));
    }
}

// Keep the conservative two-cloud memory reservation through verification or timing.
// The test uses the same projected layout on both paths.
fn prepare_plugin(
    app: &mut App,
    cam: Entity,
    size: UVec2,
    case: Case,
    pool: u32,
) -> Option<visibility::admission::mixed::MixedView> {
    let account = SharedBudget::mixed();
    if case == Case::Disabled {
        return None;
    }
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let view = world.get::<ExtractedView>(route.view).unwrap();
    let limits = world.resource::<RenderDevice>().limits();
    // Reserve the pool, 4 KiB per concurrent tile and 20 KiB for the
    // origin table, status, fixture triangles and padding. Charge the
    // upload separately at one spill cursor plus one origin per tile.
    let headroom = 20 * 1024 + u64::from(tile_limit(pool)) * 4096;
    let mesh =
        u64::from(pool) + headroom + 12 * u64::from(size.x.div_ceil(TILE) * size.y.div_ceil(TILE));
    let format = WinnerFormat::DepthOwner;
    let grant = account
        .mixed_view(size, format, mesh, &limits)
        .expect("4B budget");
    let limit = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size);
    let bytes = 8 * (1 + u64::from(size.x) * u64::from(size.y) * 4);
    eprintln!(
        "oit_budget,{:?},output={bytes},limit={limit}",
        account.trial_peak()
    );
    assert!(bytes <= limit);
    let layout = route
        .try_layout(app.world(), world, view, format, limit)
        .unwrap();
    assert_eq!(layout.size, size);
    oit::connect_fixed(app, cam, layout);
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: pool,
    });
    eprintln!("fragment_pool,{pool},{}", tile_limit(pool));
    Some(grant)
}

fn check_route(app: &App, cam: Entity, case: Case, plugin: bool) {
    if plugin && case != Case::Disabled {
        oit::check_fixed(app, cam, case != Case::Clouds);
    } else {
        check_status(app);
    }
}

fn check_status(app: &App) {
    let world = app.sub_app(RenderApp).world();
    if let Some(live) = world.get_resource::<Live>() {
        assert_eq!(
            live.recorded.load(Ordering::Relaxed),
            driver::completed(app)
        );
        check_uploads(live);
        let heads = &live.batch.heads;
        assert_eq!(read::<u32>(world, heads, heads.size()).last(), Some(&0));
        let pool = live.scratch.pool.as_ref().unwrap();
        assert!((1..=pool.capacity).contains(&count(world, pool)));
    } else if let Some(fixed) = world.get_resource::<Fixed>() {
        check_pool(world, fixed);
    }
}

fn passes(app: &mut App, label: &str, case: Case, plugin: bool) {
    let world = app.sub_app(RenderApp).world();
    let pages = if plugin {
        Some(oit::page_count(world))
    } else {
        world
            .get_resource::<Live>()
            .map(|live| live.layout.pages.len())
    };
    if let Some(pages) = pages {
        let mut names = vec!["main_opaque_pass_3d".to_owned()];
        for i in 0..pages {
            names.extend(["raster", "gather"].map(|pass| format!("page{i}_{pass}")));
        }
        names.extend(["mesh_batches", "surface_blend"].map(str::to_owned));
        gpu_spans(app, label, &names, FRAMES);
    } else if case == Case::Disabled {
        let names = [
            "main_opaque_pass_3d",
            "main_transparent_pass_3d",
            "voxel_clear",
            "voxel_depth",
            "voxel_mask",
            "voxel_scan",
        ]
        .map(str::to_owned);
        gpu_spans(app, label, &names, FRAMES);
    } else {
        gpu(app, label, Path::Trial, FRAMES);
    }
}

fn tile_limit(pool: u32) -> u32 {
    (pool / MsaaOit::MIN_FRAGMENT_POOL_BYTES).min(128)
}

fn workload(label: &str) -> (Case, UVec2, &str, u32) {
    let fields = label.split('-').collect::<Vec<_>>();
    let [scene, height, mode, ref suffix @ ..] = fields[..] else {
        panic!("expected scene-height-mode[-pool_kib]")
    };
    let pool = match suffix {
        [] => MsaaOit::default().fragment_pool_bytes,
        [kib] => {
            let value = kib.parse::<u32>().unwrap();
            assert!(value.is_power_of_two() && (256..=8192).contains(&value));
            value * 1024
        }
        _ => panic!("unexpected pool suffix"),
    };
    let case = match scene {
        "disabled" => Case::Disabled,
        "clouds" => Case::Clouds,
        "mixed" => Case::Mixed,
        "deep" => Case::Deep,
        "moving" => Case::Moving,
        "wide" => Case::Wide,
        _ => panic!("unknown scene"),
    };
    let size = match height {
        "256" => UVec2::splat(SIZE),
        "1080" => UVec2::new(1920, 1080),
        "2160" => uhd::SIZE_4K,
        _ => panic!("unknown resolution"),
    };
    (case, size, mode, pool)
}

#[derive(Clone, Copy, PartialEq)]
enum Capture {
    Tiles,
    Runs,
    Instanced,
}

fn capture_mode(path: &str, verify: bool) -> Option<Capture> {
    match path {
        "tiles" if verify => Some(Capture::Tiles),
        "tile" if !verify => Some(Capture::Tiles),
        "runs" if verify => Some(Capture::Runs),
        "run" if !verify => Some(Capture::Runs),
        "inst" => Some(Capture::Instanced),
        "batch" | "oit" => None,
        "check" if verify => None,
        "" if !verify => None,
        _ => panic!("unknown measurement mode"),
    }
}

fn install_tile_schedule(app: &mut App, capture: Capture) {
    let world = app.sub_app_mut(RenderApp).world_mut();
    let view = world.resource::<Route>().view;
    let schedule = match capture {
        Capture::Tiles => TileBatching::default(),
        Capture::Runs => TileBatching::horizontal_runs(),
        Capture::Instanced => TileBatching::instanced_runs(),
    };
    world.entity_mut(view).insert(schedule);
}

fn check_tile_schedule(app: &App, case: Case, capture: Capture, pool: u32) {
    let world = app.sub_app(RenderApp).world();
    let trial = world
        .get::<bevy_msaa_oit::experimental::TileBatching>(world.resource::<Route>().view)
        .unwrap();
    let (tiles, batches) = trial.counts();
    let (runs, scissors, draws) = trial.capture_counts();
    eprintln!("tile_schedule,{tiles},{batches}");
    eprintln!("capture_counts,{runs},{scissors},{draws}");
    assert!(runs > 0 && runs <= scissors && scissors <= tiles && draws >= runs);
    if capture != Capture::Tiles {
        assert_eq!(scissors, runs);
        if case == Case::Wide {
            assert!(runs < tiles);
        }
    }
    let limit = tile_limit(pool) as usize;
    assert!((tiles.div_ceil(limit)..=tiles).contains(&batches) && batches > 0);
    if case == Case::Wide && capture == Capture::Instanced {
        assert_eq!(draws, runs);
    }
    if case == Case::Wide {
        assert!(batches < tiles);
    }
}

#[test]
#[ignore = "Plan 37 4G, one supervised case and measurement per process"]
fn qualify() {
    let label = supervised_case();
    let (case, size, mode, pool) = workload(&label);
    let profile = mode.ends_with("gpu");
    let verify = !profile && !mode.ends_with("serial");
    let path = mode
        .strip_suffix("gpu")
        .or_else(|| mode.strip_suffix("serial"))
        .unwrap_or(mode);
    let capture = capture_mode(path, verify);
    let deferred = path == "batch";
    let tiled = capture.is_some();
    assert!(tiled || u64::from(pool) == BUDGET);
    assert_eq!(profile, std::env::var_os("RWR_SURFACE_GPU").is_some());
    eprintln!("mesh_path,{:?}", Pathway::selected());
    let plugin = tiled || deferred || path == "oit";
    let mixed = !matches!(case, Case::Clouds | Case::Disabled);
    assert!(
        mixed || !plugin || (verify && !deferred && !tiled),
        "provider timings require participating glass"
    );
    let (mut app, cam) = case.scene(size, profile, plugin);
    if verify {
        supervision::admit(&mut app, &label).unwrap();
    } else {
        supervision::admit_timing(&mut app, &label).unwrap();
    }
    if !plugin && mixed {
        install(&mut app);
    }
    case.panes(&mut app, cam, size, plugin);
    for _ in 0..10 {
        app.update();
    }
    let _grant = if plugin {
        prepare_plugin(&mut app, cam, size, case, pool)
    } else {
        case.prepare(&mut app, size);
        None
    };
    if let Some(schedule) = capture {
        install_tile_schedule(&mut app, schedule);
    }
    for _ in 0..12 {
        app.update();
    }
    driver::summary(&mut app, "warmup").unwrap();
    check_route(&app, cam, case, plugin);
    if let Some(schedule) = capture {
        check_tile_schedule(&app, case, schedule, pool);
    }
    let first = deferred.then(|| oit::status::begin(&mut app));
    if verify {
        case.verify(&mut app, cam, size);
        if case == Case::Moving {
            // Capture the centre and both extremes without racing screenshot latency.
            for delta in [1.5, -1.5] {
                let world = app.world_mut();
                world
                    .query_filtered::<&mut Transform, With<MovingPane>>()
                    .single_mut(world)
                    .unwrap()
                    .translation
                    .y = 1. + delta;
                app.update();
                case.verify(&mut app, cam, size);
            }
        }
        driver::summary(&mut app, &label).unwrap();
    } else {
        if case == Case::Moving {
            app.add_systems(Update, animate_pane);
        }
        if profile && mixed {
            if plugin {
                app.sub_app_mut(RenderApp)
                    .init_resource::<bevy_msaa_oit::experimental::CpuProfile>();
            } else {
                app.sub_app_mut(RenderApp).init_resource::<Cpu>();
            }
        }
        memory_readings(&mut app, "before");
        if profile {
            passes(&mut app, &label, case, plugin);
        } else {
            serial_latency(&mut app, &label, FRAMES);
            driver::summary(&mut app, &label).unwrap();
        }
        memory_readings(&mut app, "after");
        cpu_report(&app, &label);
    }
    if let Some(first) = first {
        let flags = oit::status::finish(&mut app, first);
        assert!(flags.iter().all(|&v| v == 0));
    }
    check_route(&app, cam, case, plugin);
}

// Keep CPU instrumentation out of serial and screenshot runs. Exclude
// warm-up and the extra frames needed to drain GPU timestamp queries.
#[derive(Resource, Default)]
struct Cpu(std::sync::Mutex<Vec<[f64; 4]>>);

pub(super) struct Clock<'a> {
    samples: Option<&'a Cpu>,
    start: Option<Instant>,
}

impl<'a> Clock<'a> {
    pub(super) fn new(world: &'a World) -> Self {
        let samples = world.get_resource::<Cpu>();
        Self {
            samples,
            start: samples.map(|_| Instant::now()),
        }
    }
    pub(super) fn lap(&mut self) -> f64 {
        self.start.as_mut().map_or(0., |start| {
            let now = Instant::now();
            let elapsed = now.duration_since(*start);
            *start = now;
            elapsed.as_secs_f64() * 1000.
        })
    }
    pub(super) fn record(mut self, project: f64, geometry: f64, bind: f64) {
        if let Some(samples) = self.samples {
            let encode = self.lap();
            samples
                .0
                .lock()
                .unwrap()
                .push([project, geometry, bind, encode]);
        }
    }
}

fn cpu_report(app: &App, label: &str) {
    let world = app.sub_app(RenderApp).world();
    if let Some(profile) = world.get_resource::<bevy_msaa_oit::experimental::CpuProfile>() {
        let mut groups = std::collections::BTreeMap::<_, Vec<_>>::new();
        for (name, time) in profile.take() {
            groups.entry(name).or_default().push(time);
        }
        for name in [
            "cpu_project_bins",
            "cpu_batch_plan",
            "cpu_headers",
            "cpu_group_replay",
            "cpu_geometry",
            "cpu_scratch_bind",
            "cpu_status",
            "cpu_jobs",
            "cpu_encode",
        ] {
            let times = groups.get_mut(name).expect("missing CPU interval");
            report(name, label, &mut times[..FRAMES]);
        }
        return;
    }
    let Some(cpu) = world.get_resource::<Cpu>() else {
        return;
    };
    let rows = cpu.0.lock().unwrap();
    for (i, name) in ["cpu_project_bins", "cpu_geometry", "cpu_bind", "cpu_encode"]
        .into_iter()
        .enumerate()
    {
        let mut times: Vec<_> = rows[..FRAMES].iter().map(|row| row[i]).collect();
        report(name, label, &mut times);
    }
}

fn check_uploads(live: &Live) {
    if let Some(cache) = &live.uploads {
        let cache = cache.lock().unwrap();
        for slot in [&cache.geometry, &cache.headers, &cache.directory] {
            assert_eq!(slot.allocations, 1);
            assert_eq!(slot.writes, 0);
            assert!(slot.skipped > 0);
        }
    }
}
