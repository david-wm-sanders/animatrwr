//! 6D. Qualify one workload and physical size per supervised process.
//! Compare full packed overlays before taking any wall-clock samples.
use super::*;
mod handover;
mod order;

const MIB: u64 = 1 << 20;
// Checkpoint D: use compact storage in new offscreen trials. Keep the
// shaded path explicit in controls and matched comparison schedules.
const PREFERRED: WinnerFormat = WinnerFormat::DepthOwner;
const SIDE: u32 = 8;
const SCAN: Scan = Scan::Tile16;
const SMALL: UVec2 = UVec2::new(513, 387);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Workload {
    Grid,
    Single,
    Full,
    Layers,
    Stack,
}

fn case(label: &str) -> Option<(Workload, UVec2)> {
    let (subject, size) = label.strip_prefix("budget,")?.split_once(',')?;
    workload(subject, size).filter(|(w, _)| !matches!(w, Workload::Single | Workload::Full))
}

fn workload(subject: &str, size: &str) -> Option<(Workload, UVec2)> {
    let size = match size {
        "small" => SMALL,
        "1080" => UVec2::new(1920, 1080),
        "1440" => UVec2::new(2560, 1440),
        "4k" => uhd::SIZE_4K,
        _ => return None,
    };
    let scene = match subject {
        "grid" => Workload::Grid,
        "single" => Workload::Single,
        "full" => Workload::Full,
        "layers" => Workload::Layers,
        "stack" if size == SMALL => Workload::Stack,
        _ => return None,
    };
    Some((scene, size))
}

#[derive(Clone, Copy)]
struct Variant {
    name: &'static str,
    policy: BudgetPolicy,
    winners: u64,
    total: u64,
}

// Checkpoint C selected this single-view budget for 7C. Keep the original
// case labels and run order so the 6D measurements remain comparable.
const APPROVED: Variant = Variant {
    name: "middle",
    policy: BudgetPolicy::ResolutionAware,
    winners: mixed::WINNER_MIB,
    total: mixed::TOTAL_MIB,
};

const VARIANTS: [Variant; 4] = [
    Variant {
        name: "fixed",
        policy: BudgetPolicy::Fixed,
        winners: 3072,
        total: 4608,
    },
    Variant {
        name: "tiered",
        policy: BudgetPolicy::ResolutionAware,
        winners: 3072,
        total: 4608,
    },
    APPROVED,
    Variant {
        name: "lower",
        policy: BudgetPolicy::ResolutionAware,
        winners: 768,
        total: 2304,
    },
];

impl Variant {
    fn pool(self, app: &mut App, format: WinnerFormat) -> ViewPool {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<SharedBudget>()
            .trial_limits(self.winners * MIB, self.total * MIB);
        let mut view = ViewPool::new(app, SIDE);
        view.format = format;
        view.budget = self.policy;
        view
    }
}

#[derive(Clone, Copy, Default)]
enum AttachmentMode {
    #[default]
    Reuse,
    // Reproduce the original per-frame allocation cost in the order probe.
    Fresh,
}

#[derive(Debug)]
struct TrialFrame {
    hash: Option<blake3::Hash>,
    // Occupied and allocated 8x8 tiles from the existing demand readback.
    tiles: Option<(u32, u32)>,
}

struct ComparisonPipelines {
    retained: Option<(Attachments, shared::Lease)>,
    control: Pipelines,
    dense: compact::Kernels,
    tiled: compact::Kernels,
}

impl ComparisonPipelines {
    fn new(app: &App, size: UVec2) -> Self {
        Self::with_options(app, size, true, AttachmentMode::default())
    }

    fn with_options(app: &App, size: UVec2, local: bool, mode: AttachmentMode) -> Self {
        let world = app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        // Only serial trials share this pair. Both GPU waits finish before
        // reuse. The pair and its single budget lease expire on resize.
        let retained = match mode {
            AttachmentMode::Reuse => {
                let lease = world
                    .resource::<SharedBudget>()
                    .auxiliary(shared::attachment_bytes(size).unwrap())
                    .unwrap();
                let extent = Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                };
                Some((Attachments::new(device, extent), lease))
            }
            AttachmentMode::Fresh => None,
        };
        Self {
            retained,
            control: Pipelines::new(app, size, SIDE),
            dense: compact::Kernels::new(device, 1, SCAN, local),
            tiled: compact::Kernels::new(device, SIDE, SCAN, local),
        }
    }

    fn work(&self) -> Work<'_> {
        self.retained
            .as_ref()
            .map_or(Work::Readback(SCAN), |(a, _)| Work::Retained(SCAN, a))
    }

    // A gather must finish and report demand before composing. On overflow
    // release that attempt and replay the same extraction at most once.
    fn render(
        &self,
        app: &App,
        view: &mut ViewPool,
        fades: &[SurfaceFade],
        verify: bool,
        marks: Option<&order::Markers<'_>>,
    ) -> Result<TrialFrame, FrameError> {
        let world = app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let queue = world.resource::<RenderQueue>();
        let reader = verify.then(|| self.control.reader(world));
        view.recover(|view, attempt| {
            let work = self.work();
            let (layout, scratch, grant) = view.prepare_storage(app, attempt, work)?;
            if let Some(m) = marks {
                m.split(0);
            }
            let frame = Frame {
                world,
                layout: &layout,
                scratch: &scratch,
                fades,
                audit: None,
            };
            let kernels = if scratch.pool.is_some() {
                &self.tiled
            } else {
                &self.dense
            };
            let pipeline = self.control.for_scratch(&scratch);
            let mut encoder = device.create_command_encoder(&default());
            if let Some(m) = marks {
                m.write(&mut encoder, 0);
            }
            match view.format {
                WinnerFormat::Shaded => {
                    frame.gather(&mut encoder, pipeline, Gather::Batched, None, None);
                }
                WinnerFormat::DepthOwner => {
                    frame.gather_with(&mut encoder, &kernels.gather, Gather::Batched, None, None);
                }
            }
            if let Some(m) = marks {
                m.write(&mut encoder, 1);
            }
            let demand = Demand::default();
            if let Some(pool) = &scratch.pool {
                demand.record(device, &mut encoder, pool);
            }
            queue.submit([encoder.finish()]);
            device
                .poll(driver::readback_wait())
                .expect("budget gather timeout");
            let tiles = if let Some(pool) = &scratch.pool {
                let used = demand
                    .0
                    .get()
                    .copied()
                    .flatten()
                    .ok_or(FrameError::MissingCount)?;
                view.accept(attempt, pool, &scratch.winners, used, &grant)?;
                Some((used, pool.capacity))
            } else {
                None
            };
            if let Some(m) = marks {
                m.split(1);
            }
            let bins = SCAN
                .directory(device, &layout)
                .expect("missing screen tile directory")
                .upload(device);
            let output = self.control.output();
            let mut encoder = device.create_command_encoder(&default());
            if let Some(m) = marks {
                m.write(&mut encoder, 2);
            }
            match view.format {
                WinnerFormat::Shaded => pipeline.compose(
                    world,
                    &mut encoder,
                    &scratch,
                    true,
                    Some((SCAN, &bins)),
                    None,
                ),
                WinnerFormat::DepthOwner => {
                    frame.order_compact(&mut encoder, output, kernels, Some(&bins));
                }
            }
            if let Some(m) = marks {
                m.write(&mut encoder, 3);
            }
            queue.submit([encoder.finish()]);
            device
                .poll(driver::readback_wait())
                .expect("budget composition timeout");
            if let Some(m) = marks {
                m.split(2);
            }
            Ok(TrialFrame {
                hash: reader.map(|r| stream::overlay(r, world, output, layout.size, None, None)),
                tiles,
            })
        })
    }
}

// Reuse the dense capture from the grazing and wall tests. Keep its
// original camera, draw order and pose until the packed samples agree.
pub(in super::super::super) fn compare_overlay(app: &mut App, reference: &Evidence) {
    let trial = ComparisonPipelines::new(app, reference.layout.size);
    let fades = [SurfaceFade::Uniform(0.5); 2];
    let expected = blake3::hash(&reference.overlay);
    for format in [WinnerFormat::Shaded, WinnerFormat::DepthOwner] {
        let mut view = APPROVED.pool(app, format);
        let actual = trial.render(app, &mut view, &fades, true, None).unwrap();
        assert_eq!(actual.hash, Some(expected));
    }
    eprintln!("matched_overlay,{expected}");
}

fn scenario(subject: Workload) -> (App, Entity) {
    let grid = match subject {
        Workload::Grid => Some(Scene::Partial),
        Workload::Full => Some(Scene::Full),
        Workload::Single => Some(Scene::Single),
        Workload::Layers | Workload::Stack => None,
    };
    if let Some(grid) = grid {
        let (app, camera, _) = scene(Path::Trial, false, grid);
        return (app, camera);
    }
    let mut app = setup(Path::Trial, false);
    let depth = if subject == Workload::Stack { 12. } else { 1.8 };
    let camera = camera(&mut app, Transform::from_xyz(0., 1., depth));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let model = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::arm());
    let count = if subject == Workload::Stack { 32 } else { 2 };
    for _ in 0..count {
        owners::spawn(&mut app, model.clone(), clips.clone(), "swing", 0.);
    }
    ready(&mut app, Path::Trial, camera, count);
    (app, camera)
}

fn pose(app: &mut App, subject: Workload, step: u8) -> Vec<SurfaceFade> {
    if subject == Workload::Grid {
        let world = app.world_mut();
        for mut player in world.query::<&mut AnimationPlayer>().iter_mut(world) {
            assert!(!player.playing);
            player.time = f32::from(step % 12) * 0.1;
        }
    }
    app.update();
    let n = app
        .sub_app(RenderApp)
        .world()
        .resource::<Route>()
        .draws
        .len();
    assert!(n > 0);
    match subject {
        Workload::Single | Workload::Full => decode::fades(n),
        Workload::Grid => (0..n)
            .map(|i| SurfaceFade::Uniform(if i % 2 == 0 { 0.5 } else { 1. }))
            .collect(),
        Workload::Layers => {
            assert_eq!(n, 2);
            vec![SurfaceFade::Uniform(0.5); 2]
        }
        Workload::Stack => {
            assert_eq!(n, 32);
            vec![SurfaceFade::Uniform(1. / 32.); 32]
        }
    }
}

// Each comparison starts from a one-tile request. Failed frames produce no
// image, and subsequent poses must recover on that same pool.
fn verify(
    app: &mut App,
    trial: &ComparisonPipelines,
    view: &mut ViewPool,
    subject: Workload,
    expected: &mut [Option<blake3::Hash>],
    label: &str,
) -> bool {
    let mut accepted = 0;
    for (step, hash) in expected.iter_mut().enumerate() {
        let fades = pose(app, subject, u8::try_from(step).unwrap());
        match trial.render(app, view, &fades, true, None) {
            Ok(TrialFrame {
                hash: Some(actual), ..
            }) => {
                assert_eq!(*hash.get_or_insert(actual), actual, "{label} pose {step}");
                eprintln!("overlay,{label},{step},{actual}");
                accepted += 1;
            }
            Err(e @ (FrameError::Refused { .. } | FrameError::Unsupported)) => {
                eprintln!("refused,{label},{step},{e}");
            }
            other => panic!("unexpected verification result {other:?}"),
        }
    }
    stats(app, view, label, "verify", accepted);
    accepted == expected.len()
}

fn stats(app: &App, view: &ViewPool, label: &str, phase: &str, accepted: usize) {
    let shared = app.sub_app(RenderApp).world().resource::<SharedBudget>();
    let (peak, total) = shared.trial_peak();
    let retained = view.retained.as_ref().map_or(0, |r| r.buffer.size());
    eprintln!(
        "budget_row,{label},{phase},{accepted},{},{},{retained},{peak},{total}",
        view.retries, view.allocations
    );
}

fn measure(
    app: &mut App,
    trial: &ComparisonPipelines,
    subject: Workload,
    guard: &mut supervision::Guard,
    variant: Variant,
    format: WinnerFormat,
) {
    let mut view = variant.pool(app, format);
    let label = format!("{},{}", variant.name, format.stride());
    let mut times = Vec::new();
    for step in 0..60 {
        let start = Instant::now();
        let fades = pose(app, subject, step);
        trial
            .render(app, &mut view, &fades, false, None)
            .expect("previously verified pose refused");
        if step >= 12 {
            times.push(start.elapsed().as_secs_f64() * 1000.);
        }
        guard.progress(driver::completed(app), false).unwrap();
    }
    report("serial_ms", &label, &mut times);
    stats(app, &view, &label, "play", 60);
}

// Discard the size-specific pipelines and drain submissions before each
// resize. Retain the same pool and its prediction history across the cut.
fn round_trip(
    app: &mut App,
    camera: Entity,
    size: UVec2,
    format: WinnerFormat,
    mode: AttachmentMode,
    expected: blake3::Hash,
) {
    let mut pool = APPROVED.pool(app, format);
    let mut hashes = [Some(expected)];
    for (i, target) in [size, SMALL, size].into_iter().enumerate() {
        if i > 0 {
            pool.resize(app, camera, target);
        }
        let trial = ComparisonPipelines::with_options(app, target, true, mode);
        let mut odd = [None];
        let check = if target == size {
            &mut hashes
        } else {
            &mut odd
        };
        let label = format!("resize-{}x{},{}", target.x, target.y, format.stride());
        assert!(verify(
            app,
            &trial,
            &mut pool,
            Workload::Grid,
            check,
            &label
        ));
    }
}

#[test]
#[ignore = "supervised serial winner budgets, one scene and resolution per process"]
fn compare_budgets() {
    let label = supervised_case();
    let (subject, size) = case(&label).expect("unsupported budget trial");
    assert!(std::env::var_os("RWR_SURFACE_GPU").is_none());
    let (mut app, camera) = scenario(subject);
    supervision::admit(&mut app, &label).unwrap();
    if size == uhd::SIZE_4K {
        uhd::preflight(&app, false);
    }
    resize_view(&mut app, camera, size);
    let mut expected = vec![None; if subject == Workload::Grid { 12 } else { 1 }];
    let mut accepted = Vec::new();
    let formats = [WinnerFormat::Shaded, PREFERRED];
    {
        let trial = ComparisonPipelines::new(&app, size);
        for format in formats {
            for variant in VARIANTS {
                let mut view = variant.pool(&mut app, format);
                let name = format!("{},{}", variant.name, format.stride());
                if verify(&mut app, &trial, &mut view, subject, &mut expected, &name) {
                    accepted.push((variant, format));
                }
            }
        }
    }
    assert!(expected.iter().all(Option::is_some));
    for format in formats {
        assert!(
            accepted
                .iter()
                .any(|(v, f)| v.name == APPROVED.name && *f == format)
        );
        if subject == Workload::Grid && size != SMALL {
            round_trip(
                &mut app,
                camera,
                size,
                format,
                AttachmentMode::default(),
                expected[0].unwrap(),
            );
        }
    }
    // One timing window for the whole matched set. No image readback,
    // shader compilation or supervisor handshake inside a sample.
    supervision::admit_timing(&mut app, &label).unwrap();
    let trial = ComparisonPipelines::new(&app, size);
    app.update();
    memory_readings(&mut app, "before");
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    for (variant, format) in accepted {
        measure(&mut app, &trial, subject, &mut guard, variant, format);
    }
    app.sub_app_mut(RenderApp).insert_resource(guard);
    memory_readings(&mut app, "after");
    driver::summary(&mut app, &label).unwrap();
}

#[test]
fn constrain_supervised_budget_cases() {
    assert_eq!(
        case("budget,grid,1440"),
        Some((Workload::Grid, UVec2::new(2560, 1440)))
    );
    assert!(case("budget,stack,4k").is_none());
    assert!(case("budget,layers,8k").is_none());
    assert!(case("budget,grid,1080,4k").is_none());
}
