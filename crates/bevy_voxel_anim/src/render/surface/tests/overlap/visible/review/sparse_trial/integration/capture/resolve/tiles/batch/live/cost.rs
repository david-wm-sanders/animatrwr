//! Plan 37 4G. Fixed projected cloud bounds are valid only while both arms
//! and the camera remain stationary. Run each measurement in a fresh process.
use super::*;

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
}

impl Case {
    fn scene(self, size: UVec2, profile: bool) -> (App, Entity) {
        let path = if self == Self::Disabled {
            Path::High
        } else {
            Path::Trial
        };
        let mut app = setup(path, profile);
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

    fn panes(self, app: &mut App, cam: Entity, size: UVec2) {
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
            } else {
                wall_transform().with_scale(Vec3::new(0.09, 0.04, 1.))
            };
            let mut entity = app.world_mut().entity_mut(pane);
            entity.insert(transform);
            if self != Self::Disabled {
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
            Self::Mixed => 0.5,
            Self::Deep => 1. / 4096.,
        };
        assert!(matches_colour(
            centre,
            Vec3::new(0.5, 0.25 * transmittance, 0.25 * transmittance)
        ));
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

fn passes(app: &mut App, label: &str, case: Case) {
    let world = app.sub_app(RenderApp).world();
    if let Some(live) = world.get_resource::<Live>() {
        let mut names = vec!["main_opaque_pass_3d".to_owned()];
        for i in 0..live.layout.pages.len() {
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

#[test]
#[ignore = "Plan 37 4G, one supervised case and measurement per process"]
fn qualify() {
    let label = supervised_case();
    let fields = label.split('-').collect::<Vec<_>>();
    let [scene, height, mode] = fields[..] else {
        panic!("expected scene-height-mode")
    };
    let case = match scene {
        "disabled" => Case::Disabled,
        "clouds" => Case::Clouds,
        "mixed" => Case::Mixed,
        "deep" => Case::Deep,
        _ => panic!("unknown scene"),
    };
    let size = match height {
        "256" => UVec2::splat(SIZE),
        "1080" => UVec2::new(1920, 1080),
        "2160" => uhd::SIZE_4K,
        _ => panic!("unknown resolution"),
    };
    let profile = mode == "gpu";
    assert_eq!(profile, std::env::var_os("RWR_SURFACE_GPU").is_some());
    eprintln!("mesh_path,{:?}", Pathway::selected());
    let (mut app, cam) = case.scene(size, profile);
    if mode == "check" {
        supervision::admit(&mut app, &label).unwrap();
    } else {
        assert!(profile || mode == "serial");
        supervision::admit_timing(&mut app, &label).unwrap();
    }
    if matches!(case, Case::Mixed | Case::Deep) {
        install(&mut app);
    }
    case.panes(&mut app, cam, size);
    for _ in 0..10 {
        app.update();
    }
    case.prepare(&mut app, size);
    for _ in 0..12 {
        app.update();
    }
    driver::summary(&mut app, "warmup").unwrap();
    check_status(&app);
    if mode == "check" {
        case.verify(&mut app, cam, size);
    } else {
        if profile && matches!(case, Case::Mixed | Case::Deep) {
            app.sub_app_mut(RenderApp).init_resource::<Cpu>();
        }
        memory_readings(&mut app, "before");
        if profile {
            passes(&mut app, &label, case);
        } else {
            serial_latency(&mut app, &label, FRAMES);
            driver::summary(&mut app, &label).unwrap();
        }
        memory_readings(&mut app, "after");
        cpu_report(&app, &label);
    }
    check_status(&app);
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
