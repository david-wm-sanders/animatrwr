//! 9.4F.3C. Time two mixed resolvers over one immutable projection.
//! Compare both images with A before warm-up. Keep the timing pipelines
//! independent of the audit shader, trace binding and per-frame readback.
use super::*;
use bevy::{diagnostic::DiagnosticPath, render::diagnostic::RenderDiagnosticsPlugin};
use bevy_msaa_oit::experimental::StatusBatch;
use gpu_benchmark::timestamps::{DRAIN, Samples};
use std::time::Instant;

const SERIAL: usize = 64;
const PROFILE: usize = 32;

#[derive(Component)]
pub(super) struct Timed<const CACHE: bool>;

impl<const CACHE: bool> FragmentProvider for Timed<CACHE> {
    const BINDINGS: Bindings = Bindings {
        last: 2,
        storage: 3,
    };
    const CPU_REPLAY: QueueReplay = QueueReplay::Eight;
    const GATHER: Gather = bind_frozen;
    const STANDALONE: Standalone = |_, _, _| panic!("missing mixed draw");

    fn shader() -> String {
        let reads = if CACHE { CACHED } else { DIRECT };
        let mixed = include_str!("../mixed.wgsl");
        format!("{reads}{SOURCE}const TRACE_WORK = false;\n{mixed}")
    }
}

pub(super) fn shader_source<const CACHE: bool>() -> String {
    let source = ResolveShader::mixed_source(&Timed::<CACHE>::shader(), 128, QueueReplay::Eight);
    assert!(!source.contains("var<storage,read_write> trace"));
    assert_eq!(source.contains("workgroupBarrier()"), CACHE);
    source
}

fn bind_frozen(world: &World, id: Entity, _: &mut CommandEncoder, layout: &Layout) -> Group {
    let cloud = world.get::<Demand>(id).unwrap();
    world.resource::<RenderDevice>().create_bind_group(
        "Untraced cloud resolve",
        layout,
        &BindGroupEntries::sequential((
            cloud.offsets.as_entire_binding(),
            cloud.regions.as_entire_binding(),
            cloud.inputs.as_entire_binding(),
        )),
    )
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Case {
    Cowboy,
    Edge,
    Glass,
    Deep(usize),
}

impl Case {
    pub(super) fn positions(self, app: &App) -> (Vec<Vec3>, f32) {
        match self {
            Self::Cowboy => (
                vec![
                    -app.sub_app(RenderApp)
                        .world()
                        .resource::<Host>()
                        .model
                        .rest_pose_center,
                ],
                100.,
            ),
            Self::Edge => (vec![Vec3::X * 7.5], 20.),
            Self::Glass => (vec![], 12.),
            Self::Deep(2) => (vec![Vec3::Z * 2., Vec3::NEG_Z * 2.], 12.),
            Self::Deep(n) => (vec![Vec3::ZERO; n], 12.),
        }
    }
    pub(super) fn glass(self, app: &mut App, cam: Entity, z: f32) -> Vec<Entity> {
        if let Case::Deep(n) = self {
            assert_eq!(panes::side(), 32);
            panes::place(app, cam, 35 - n, z)
        } else {
            let transform = match self {
                Case::Edge => Transform::from_xyz(6., 1., 0.).with_scale(Vec3::new(0.01, 1., 1.)),
                Case::Cowboy => Transform::from_xyz(-50., 1., 0.37),
                _ => Transform::IDENTITY,
            };
            vec![pane(app, transform, AlphaMode::Blend)]
        }
    }
}

fn scene(app: &mut App, case: Case) -> (Entity, Vec<Entity>) {
    let (positions, z) = case.positions(app);
    let cam = match case {
        Case::Cowboy => {
            let host = app.sub_app(RenderApp).world().resource::<Host>();
            let model = host.model.clone();
            let clip = host.clip.clone();
            verify::fixture_models(app, std::iter::once(model), &clip)
        }
        _ => verify::fixture(app),
    };
    cases::position(app, cam, &positions, z);
    let glass = case.glass(app, cam, z);
    update_until(app, |a| {
        a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
    });
    (cam, glass)
}

// The directory, hardware capture and batching stay fixed through each pair.
pub(super) fn select(app: &mut App, id: Entity, bounds: URect, cached: bool) {
    let world = app.sub_app_mut(RenderApp).world_mut();
    let device = world.resource::<RenderDevice>();
    let provider = if cached {
        ProviderView::new::<Timed<true>>(device)
    } else {
        ProviderView::new::<Timed<false>>(device)
    }
    .unwrap();
    world.entity_mut(id).insert(provider.with_bounds(bounds));
}

fn serial(app: &mut App) -> Vec<f64> {
    let mut rows = Vec::with_capacity(SERIAL);
    for _ in 0..SERIAL {
        let start = Instant::now();
        app.update();
        rows.push(start.elapsed().as_secs_f64() * 1e6);
    }
    rows
}

fn resolve(app: &mut App, label: &str, batches: usize) -> Vec<f64> {
    let mut paths = vec![DiagnosticPath::const_new(
        "render/mesh_batches/resolve_0/elapsed_gpu",
    )];
    if batches == 2 {
        paths.push(DiagnosticPath::const_new(
            "render/mesh_batches/resolve_1/elapsed_gpu",
        ));
    }
    let mut samples = Samples::next(app, PROFILE, paths);
    let mut rows = Vec::with_capacity(PROFILE);
    for _ in 0..PROFILE + DRAIN {
        app.update();
        if let Some(times) = samples.read(app) {
            rows.push(times.iter().sum::<f64>() * 1000.);
        }
        if samples.complete() {
            break;
        }
    }
    samples.verify(label);
    rows
}

fn window(app: &mut App, label: &str, batches: usize) {
    for _ in 0..12 {
        app.update();
    }
    let world = app.sub_app_mut(RenderApp).world_mut();
    assert!(!world.contains_resource::<StatusBatch>());
    world.insert_resource(StatusBatch::new(world.resource()));
    let first = gpu_benchmark::completed(app);
    let detailed = app.is_plugin_added::<RenderDiagnosticsPlugin>();
    let rows = if detailed {
        resolve(app, label, batches)
    } else {
        serial(app)
    };
    let frames = gpu_benchmark::completed(app) - first;
    let world = app.sub_app_mut(RenderApp).world_mut();
    let status = world.remove_resource::<StatusBatch>().unwrap();
    let gpu = &world.resource::<Host>().pipes.renderer.gpu;
    let flags = status
        .finish(|buffer, bytes| {
            let mut data = words::<u32>(gpu, buffer);
            data.truncate(usize::try_from(bytes / 4).unwrap());
            data
        })
        .unwrap();
    assert_eq!(flags.len(), frames as usize);
    assert!(flags.iter().all(|&f| f == 0));
    assert_eq!(rows.len(), if detailed { PROFILE } else { SERIAL });
    if !detailed {
        assert_eq!(frames, count(SERIAL));
    }
    assert!(rows.iter().all(|x| *x > 0. && x.is_finite()));
    let values: Vec<_> = rows.iter().map(|us| format!("{us:.4}")).collect();
    eprintln!("cache_us,{label},{}", values.join(","));
}

fn exercise(app: &mut App) {
    cases::enable(app);
    let shared = app
        .sub_app(RenderApp)
        .world()
        .resource::<budget::Account>()
        .shared
        .clone();
    let _geometry = shared.auxiliary(31 * 2 * 80).unwrap();
    for case in [
        Case::Cowboy,
        Case::Edge,
        Case::Glass,
        Case::Deep(2),
        Case::Deep(5),
        Case::Deep(9),
    ] {
        let (cam, glass) = scene(app, case);
        let reference = screenshot(app, cam);
        let id = render_id(app, cam);
        let world = app.sub_app_mut(RenderApp).world_mut();
        let frozen = cases::freeze(world, id);
        let mut view = world.entity_mut(id);
        let stored = view.take::<Stored>().unwrap();
        let bounds = stored.pages.as_ref().unwrap().bounds().unwrap_or_default();
        let batching = view.get::<TileBatching>().unwrap();
        let schedule = (batching.counts(), batching.capture_counts());
        drop(stored);
        assert_eq!(
            shared.current().0,
            frozen.offsets.size() + frozen.regions.size()
        );
        let _grant = budget::Grant::new(
            &shared,
            &world.resource::<RenderDevice>().limits(),
            EXTENT,
            [],
        )
        .unwrap();
        world
            .entity_mut(id)
            .insert((frozen, Timed::<false>, Timed::<true>));
        let (tiles, batches) = schedule.0;
        assert!(tiles > 0 && schedule.1.2 > 0);
        assert!((1..=2).contains(&batches));
        for cached in [false, true] {
            select(app, id, bounds, cached);
            assert!(
                screenshot(app, cam) == reference,
                "image mismatch {case:?} cached={cached}"
            );
            let trial = app
                .sub_app(RenderApp)
                .world()
                .get::<TileBatching>(id)
                .unwrap();
            assert_eq!((trial.counts(), trial.capture_counts()), schedule);
        }
        eprintln!(
            "cache_scene,{case:?},{schedule:?},{}",
            blake3::hash(&reference)
        );
        // Adjacent A/A and A/B pairs. Balance both order within pairs
        // and which pair comes first. Only C selects the cached shader.
        for round in 0..8 {
            let order = ["01DC", "CD10", "DC01", "10CD"][round % 4];
            for mode in order.chars() {
                select(app, id, bounds, mode == 'C');
                window(app, &format!("{case:?},{round},{mode}"), batches);
            }
        }
        for entity in glass {
            app.world_mut().despawn(entity);
        }
        app.world_mut().despawn(cam);
        app.update();
    }
}

#[test]
#[ignore = "Supervised serial A/A and A/B with frozen inputs"]
fn qualify_bevy_cache() {
    configured_case(setup_stored, exercise);
}

#[test]
#[ignore = "Supervised GPU resolve timestamps with frozen inputs"]
fn diagnose_bevy_cache() {
    configured_case(
        |app| {
            app.add_plugins(RenderDiagnosticsPlugin);
            setup_stored(app);
        },
        exercise,
    );
}
