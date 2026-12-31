//! Compare the first frame after each capacity change, before a subsequent
//! frame could conceal a broken overflow path. Drained costs are diagnostics.
use super::{activate, demand, lifetime, running_cowboy, spawn_actor};
use crate::{
    VoxelCameraFade, VoxelCameraFadeRange, VoxelRasterBudget, VoxelRasterCamera,
    components::PendingVoxelCharacter,
    point_pool::tests::read_range_on,
    render::{
        raster::{Views, capacity::Policy, pipelines::Slot},
        test_support::camera::{Shot, render_id},
    },
};
use bevy::{
    prelude::*,
    render::{
        RenderApp,
        renderer::{RenderDevice, RenderQueue},
    },
};
use gpu_benchmark::supervision;

// Wall time includes CPU preparation and a GPU wait, with no buffer hashes
// or capacity changes inside the series. Never feed these to LAB BENCH.
pub(super) fn cost(app: &mut App, camera: Entity, case: &str) {
    let mut times = [std::time::Duration::ZERO; 9];
    for time in &mut times {
        let start = std::time::Instant::now();
        app.update();
        app.sub_app(RenderApp)
            .world()
            .resource::<RenderDevice>()
            .poll(gpu_benchmark::readback_wait())
            .unwrap();
        *time = start.elapsed();
        assert!(super::selected(app, camera));
    }
    times.sort_unstable();
    eprintln!("recovery,median-{case},{:?}", times[4]);
}

#[derive(Debug)]
pub(super) struct Snapshot {
    pool: bevy::render::render_resource::BufferId,
    output: bevy::render::render_resource::BufferId,
    pub(super) samples: blake3::Hash,
    pub(super) demand: u32,
    ids: u32,
    shared: u32,
}

pub(super) fn frame(app: &mut App, camera: Entity, case: &str) -> Vec<Snapshot> {
    let started = std::time::Instant::now();
    app.update();
    let world = app.sub_app(RenderApp).world();
    let device = world.resource::<RenderDevice>();
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let elapsed = started.elapsed();
    snapshot(app, camera, case, elapsed)
}

pub(super) fn snapshot(
    app: &App,
    camera: Entity,
    case: &str,
    elapsed: std::time::Duration,
) -> Vec<Snapshot> {
    let world = app.sub_app(RenderApp).world();
    let device = world.resource::<RenderDevice>();
    let layers = world
        .resource::<Views>()
        .active(render_id(app, camera))
        .expect("Ultra must retain ownership on the first frame");
    layers
        .passes
        .iter()
        .map(|pass| {
            let layout = pass.reservation.layout;
            assert_eq!(
                pass.composed.load(std::sync::atomic::Ordering::Relaxed),
                layout.actors
            );
            let read = |slot, start, size| {
                read_range_on(
                    device,
                    world.resource::<RenderQueue>(),
                    &pass.buffers[&slot],
                    start,
                    size,
                )
            };
            let tail = |slot, size| read(slot, pass.buffers[&slot].size() - size, size);
            let status: u32 = bytemuck::pod_read_unaligned(&tail(Slot::Status, 4));
            let base: u32 = bytemuck::pod_read_unaligned(&tail(Slot::Sums, 4));
            let [local, shared]: [u32; 2] = bytemuck::pod_read_unaligned(&tail(Slot::Headers, 8));
            let demand = base + local + shared;
            let ids = layout.ids;
            eprintln!(
                "recovery,{case},{},{},{ids},{demand},{shared},{status},{elapsed:?}",
                layout.actors, layout.points
            );
            assert_eq!(status, if demand > ids { 2 } else { 0 });
            let mut hash = blake3::Hasher::new();
            for slot in [Slot::Raw, Slot::Output] {
                let end = pass.buffers[&slot].size();
                let mut offset = 0;
                while offset < end {
                    let size = (end - offset).min(32 << 20);
                    hash.update(&read(slot, offset, size));
                    offset += size;
                }
            }
            Snapshot {
                pool: pass.buffers[&Slot::Ids].id(),
                output: pass.buffers[&Slot::Output].id(),
                samples: hash.finalize(),
                demand,
                ids,
                shared,
            }
        })
        .collect()
}

fn independent_views(app: &mut App, cam: Entity, far: &[Snapshot], fade: &[Snapshot]) {
    supervision::admit(app, "second-camera").unwrap();
    let other = Shot::new(app).cam;
    let projection = app.world().get::<Projection>(cam).unwrap().clone();
    app.world_mut().entity_mut(other).insert(projection);
    app.world_mut().get_mut::<Camera>(other).unwrap().order = 1;
    scene(app, other, 250., false);
    activate(app, other);
    let second = frame(app, other, "second");
    compare(&second, far);
    assert_eq!(second[0].ids, 262_144);
    compare(&frame(app, cam, "first"), fade);
    let ids = |camera| {
        let views = app.sub_app(RenderApp).world().resource::<Views>();
        views
            .active(render_id(app, camera))
            .unwrap()
            .passes
            .iter()
            .map(|p| p.buffers[&Slot::Ids].id())
            .collect::<Vec<_>>()
    };
    let a = ids(cam);
    let b = ids(other);
    assert_ne!(a[0], a[1]);
    assert!(!a.contains(&b[0]));
    // Leave the latest zoom feedback unconsumed, retire its view and
    // reattach it at distance. The new pool must start from the floor.
    scene(app, other, 48., false);
    app.update();
    app.world_mut()
        .entity_mut(other)
        .remove::<VoxelRasterCamera>();
    app.update();
    scene(app, other, 250., false);
    activate(app, other);
    let restored = frame(app, other, "restored");
    compare(&restored, far);
    assert_eq!(restored[0].ids, 262_144);
    assert_ne!(restored[0].pool, second[0].pool);
}

fn compare(actual: &[Snapshot], expected: &[Snapshot]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        assert_eq!(
            (a.demand, a.shared, a.samples),
            (b.demand, b.shared, b.samples)
        );
    }
}

pub(super) fn force(app: &mut App, ids: Option<u32>) {
    let mut views = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>();
    if views.capacity_override == Some(Policy::Fixed) {
        *views = Views::default();
    }
    views.capacity_override = Some(ids.map_or(Policy::Adaptive, Policy::Forced));
}

fn scene(app: &mut App, camera: Entity, distance: f32, fade: bool) {
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = distance;
    let mut cam = app.world_mut().entity_mut(camera);
    if fade {
        cam.insert((
            VoxelCameraFade,
            VoxelCameraFadeRange::new(65., 90.).unwrap(),
        ));
    } else {
        cam.remove::<VoxelCameraFade>();
    }
}

// Keep the first overflowing pool through outstanding, lost and late
// callbacks, then refuse its growth while the camera has no spare budget.
fn defer_growth(app: &mut App, cam: Entity, zoom: &[Snapshot], pool: &Snapshot) {
    let check = |app: &mut App, label| {
        let held = frame(app, cam, label);
        compare(&held, zoom);
        assert_eq!(held[0].pool, pool.pool);
        assert!(held[0].demand > held[0].ids);
    };
    let defer = |app: &App| {
        super::resident::pass(app.sub_app(RenderApp).world(), render_id(app, cam))
            .feedback
            .as_ref()
            .unwrap()
            .defer_sample()
    };
    let lost = defer(app);
    check(app, "pending");
    lost(false);
    check(app, "dropped");
    let late = defer(app);
    check(app, "delayed");
    late(true);
    let budget = app.world().resource::<VoxelRasterBudget>().0;
    let used = crate::render::raster::audit::inspect(app, "held").estimate;
    app.world_mut().resource_mut::<VoxelRasterBudget>().0 = used;
    check(app, "denied");
    app.world_mut().resource_mut::<VoxelRasterBudget>().0 = budget;
}

#[test]
#[ignore = "Supervised paired Ultra controls, forced misses and delayed capacity feedback"]
fn recovery() {
    let (mut app, cam) = demand::host();
    let pilot = std::env::var("RWR_VIEW_WIDTH").unwrap() == "320";
    if pilot {
        app.world_mut()
            .entity_mut(cam)
            .insert(Projection::Perspective(PerspectiveProjection {
                fov: 0.14,
                ..default()
            }));
    }
    let (model, clip) = running_cowboy();
    let joints = &model.rest_particle_positions;
    let centre = joints
        .iter()
        .copied()
        .reduce(Vec3::min)
        .unwrap()
        .midpoint(joints.iter().copied().reduce(Vec3::max).unwrap());
    // Exact depth ties, one nearer foreground actor and a small grid.
    for i in 0..9_i16 {
        let actor = spawn_actor(&mut app, model.clone(), clip.clone(), 0.35);
        app.world_mut().flush();
        let offset = if i == 8 {
            Vec3::Z * 25.
        } else {
            Vec3::X * (f32::from(i / 2) - 1.5) * 7.
        };
        app.world_mut()
            .get_mut::<PendingVoxelCharacter>(actor)
            .unwrap()
            .transform
            .translation = offset - centre;
    }
    scene(&mut app, cam, 250., false);
    activate(&mut app, cam);
    let far = frame(&mut app, cam, "fixed-far");
    scene(&mut app, cam, 48., false);
    let zoom = frame(&mut app, cam, "fixed-zoom");
    scene(&mut app, cam, 100., true);
    activate(&mut app, cam);
    let fade = frame(&mut app, cam, "fixed-fade");
    assert_eq!(fade.len(), 2);
    // The last pass overwrites the shared sample planes. Also compare the
    // displayed image so the opaque pass remains covered on an ID overflow.
    assert_eq!(fade[0].output, fade[1].output);
    let composited = lifetime::capture(&mut app, cam);

    scene(&mut app, cam, 250., false);
    force(&mut app, None);
    activate(&mut app, cam);
    compare(&frame(&mut app, cam, "auto-far"), &far);
    scene(&mut app, cam, 48., false);
    let first = frame(&mut app, cam, "auto-zoom");
    compare(&first, &zoom);
    if !pilot {
        defer_growth(&mut app, cam, &zoom, &first[0]);
    }
    let next = frame(&mut app, cam, "auto-next");
    compare(&next, &zoom);
    if !pilot {
        assert!(first[0].demand > first[0].ids);
        assert_eq!(next[0].ids, first[0].demand + first[0].demand.div_ceil(2));
        assert_ne!(first[0].pool, next[0].pool);
        assert_eq!(first[0].output, next[0].output);
    }
    force(&mut app, Some(zoom[0].demand));
    let exact = frame(&mut app, cam, "exact");
    assert_eq!(exact[0].ids, zoom[0].demand);
    compare(&exact, &zoom);
    cost(&mut app, cam, "exact");
    force(&mut app, Some(zoom[0].demand - 1));
    for _ in 0..3 {
        let short = frame(&mut app, cam, "short");
        assert_eq!(short[0].ids + 1, zoom[0].demand);
        compare(&short, &zoom);
    }
    cost(&mut app, cam, "short");
    compare(&frame(&mut app, cam, "still-short"), &zoom);
    scene(&mut app, cam, 100., true);
    force(&mut app, Some(fade[1].demand - 1));
    let short = frame(&mut app, cam, "short-fade");
    assert!(short.iter().all(|pass| pass.demand > pass.ids));
    compare(&short, &fade);
    assert!(lifetime::capture(&mut app, cam) == composited);
    force(&mut app, None);
    compare(&frame(&mut app, cam, "auto-fade"), &fade);
    let views = app.sub_app(RenderApp).world().resource::<Views>();
    for pass in &views.active(render_id(&app, cam)).unwrap().passes {
        assert!(pass.reservation.layout.regional_bins > 0);
        assert!(pass.feedback.as_ref().unwrap().selector.is_none());
    }
    independent_views(&mut app, cam, &far, &fade);
    lifetime::settled(&mut app, 2);
}

#[test]
#[ignore = "Supervised fixed and adaptive first frames after full and partial grid cuts"]
fn grid() {
    let (mut app, camera) = demand::host();
    let (_, clip) = running_cowboy();
    let (_, points) = demand::roster(&mut app, &clip);
    demand::grid_camera(&mut app, camera, 1.);
    activate(&mut app, camera);
    let full = frame(&mut app, camera, "fixed-grid");
    demand::grid_camera(&mut app, camera, 0.3);
    let partial = frame(&mut app, camera, "fixed-partial");
    assert!(partial[0].ids < full[0].ids);

    force(&mut app, None);
    demand::grid_camera(&mut app, camera, 1.);
    activate(&mut app, camera);
    let first = frame(&mut app, camera, "auto-grid");
    compare(&first, &full);
    assert_eq!(first[0].ids, u32::try_from(points).unwrap() * 4);
    for (scale, expected) in [(0.3, partial), (1., full)] {
        demand::grid_camera(&mut app, camera, scale);
        let after = frame(&mut app, camera, "cut");
        compare(&after, &expected);
        assert_eq!(after[0].pool, first[0].pool);
    }
    lifetime::settled(&mut app, 1);
}

#[test]
#[ignore = "Supervised close actor in a distant crowd, fixed versus adaptive"]
fn crowd() {
    let (mut app, cam) = demand::host();
    let (model, clip) = running_cowboy();
    let mut actors = Vec::new();
    for i in 0..100_i16 {
        let actor = spawn_actor(&mut app, model.clone(), clip.clone(), 0.35);
        app.world_mut().flush();
        if i != 0 {
            let offset = Vec3::new(
                (f32::from(i % 10) - 4.5) * 65.,
                (f32::from(i / 10) - 4.5) * 65.,
                -900.,
            );
            app.world_mut()
                .get_mut::<PendingVoxelCharacter>(actor)
                .unwrap()
                .transform
                .translation += offset;
        }
        actors.push(actor);
    }
    super::update_until(&mut app, |a| {
        actors.iter().all(|&id| {
            a.world()
                .get::<crate::components::SkeletonData>(id)
                .is_some()
        })
    });
    let run = |app: &mut App, n: usize, adaptive: bool| {
        for (i, &actor) in actors.iter().enumerate() {
            app.world_mut().entity_mut(actor).insert(if i < n {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        scene(app, cam, 100., false);
        app.update();
        activate(app, cam);
        let mut pool = None;
        [100., 48., 35., 26., 16., 100., 75., 100.].map(|distance: f32| {
            // Only the foreground actor enters the 65–90 fade band.
            let fade = (65.0..90.0).contains(&distance);
            scene(app, cam, distance, fade);
            let result = frame(
                app,
                cam,
                if adaptive {
                    "adaptive-crowd"
                } else {
                    "fixed-crowd"
                },
            );
            assert_eq!(result.len(), 1 + usize::from(fade));
            let pass = &result[0];
            if pool.replace(pass.pool).is_some_and(|id| id != pass.pool) {
                eprintln!("resize,crowd,{distance},{}", pass.ids);
            }
            assert_eq!(
                app.world()
                    .resource::<crate::VoxelRenderStatus>()
                    .raster(cam)
                    .unwrap()
                    .expected,
                n
            );
            result
        })
    };
    let controls = [20, 100].map(|n| run(&mut app, n, false));
    force(&mut app, None);
    for (n, expected) in [20, 100].into_iter().zip(controls) {
        for (a, b) in run(&mut app, n, true).iter().zip(expected) {
            compare(a, &b);
        }
    }
    lifetime::settled(&mut app, 1);
}
