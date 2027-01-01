//! Supervised capacity checks and separate serial cost probes at a fixed extent.
use super::*;
use crate::render::test_support::{device, supervised_with, target};
use gpu_benchmark::supervision;

pub(super) fn setup() -> App {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let mut app = supervised_with(&device(), configure);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    app
}

pub(super) fn camera(app: &mut App, order: isize, size: UVec2) -> Entity {
    let high = app
        .world()
        .resource::<VoxelRenderPreferences>()
        .compacts_voxels();
    let id = camera_on(
        app,
        order,
        viewport(0, 0, size.x, size.y),
        Vec3::Z * 100.,
        size,
    );
    let mut camera = app.world_mut().entity_mut(id);
    camera.insert((
        Hdr,
        DebandDither::Disabled,
        MsaaOit::default(),
        VoxelCameraFade,
        VoxelCameraFadeRange::new(0., 300.).unwrap(),
    ));
    if high {
        camera.insert(VoxelStandardCamera);
    } else {
        camera.insert(VoxelRasterCamera);
    }
    id
}

pub(super) fn crowd(app: &mut App, count: usize) -> Vec<Entity> {
    let (model, clip) = running_cowboy();
    (0..count)
        .map(|_| spawn_actor(app, model.clone(), clip.clone(), 0.2))
        .collect()
}

#[test]
#[ignore = "Supervised regional ordering against full actor scans"]
fn verify_regions() {
    let mut app = setup();
    supervision::admit(&mut app, "regions").unwrap();
    let cam = camera(&mut app, 0, UVec2::new(512, 287));
    let (model, clip) = running_cowboy();
    let actors = (0..10u8)
        .map(|i| {
            let mut tinted = model.clone();
            for point in &mut tinted.points {
                point.color = LinearRgba::new(f32::from(i) / 10., 0.1, 1. - f32::from(i) / 10., 1.);
            }
            spawn_actor(&mut app, tinted, clip.clone(), 0.2)
        })
        .collect::<Vec<_>>();
    wait(&mut app, cam, 10, false);
    let centre = app.world().get::<Transform>(actors[0]).unwrap().translation;
    supervision::admit_timing(&mut app, "regions").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    // Split equal-depth actors into two groups. Leave holes in the ranks,
    // move them between frames and exercise replay with nine of ten actors.
    for group in [1, 2, 3, 5, 9] {
        for (i, &actor) in actors.iter().enumerate() {
            let x = if (i * 3 + 4) % 10 < group { -70. } else { 70. };
            app.world_mut()
                .get_mut::<Transform>(actor)
                .unwrap()
                .translation = centre + Vec3::new(x, 0., -95.);
        }
        let capture = |app: &mut App, full| {
            app.sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<Pool>()
                .full_scan = full;
            wait(app, cam, 10, false);
            let image = screenshot(app, cam);
            let p = pages(app, cam).unwrap();
            assert_eq!(p.regions.len(), 2);
            for (s, n) in p.regions.iter().zip([group, 10 - group]) {
                assert_eq!(s.mask.count_ones() as usize, if full { 0 } else { n });
            }
            image
        };
        let expected = capture(&mut app, true);
        assert!(expected.as_chunks::<4>().0.iter().any(|px| px[0] > 90));
        assert!(
            capture(&mut app, false) == expected,
            "Rank mismatch for {group} actors"
        );
    }
    supervision::boundary(&mut app, "after").unwrap();
}

fn capture_window(
    app: &mut App,
    cam: Entity,
    ultra: bool,
    count: usize,
    full: bool,
) -> (Vec<u8>, Option<Vec<[u32; 2]>>) {
    let render = app.sub_app_mut(RenderApp).world_mut();
    render.resource_mut::<Pool>().copy_reference = full;
    if ultra {
        render
            .resource_mut::<crate::render::raster::Views>()
            .full_private = full;
    } else {
        render
            .resource_mut::<crate::render::indirect::standard::Standard>()
            .full_private = full;
    }
    wait(app, cam, count, false);
    let image = screenshot(app, cam);
    let samples = pages(app, cam).map(|p| {
        assert_eq!(p.copy_reference, full);
        read_hits(app, p)
    });
    (image, samples)
}

#[test]
#[ignore = "Supervised High and Ultra contours against full-view ink at the viewport edges"]
fn verify_windows() {
    use crate::VoxelSelectionGlow;

    let mut app = setup();
    supervision::admit(&mut app, "edges").unwrap();
    let cam = camera(&mut app, 0, UVec2::new(512, 287));
    let ultra = app.world().get::<VoxelRasterCamera>(cam).is_some();
    let [a, b]: [Entity; 2] = crowd(&mut app, 2).try_into().unwrap();
    wait(&mut app, cam, 2, false);
    let centre = app.world().get::<Transform>(a).unwrap().translation;
    let unlit = screenshot(&mut app, cam);
    for actor in [a, b] {
        app.world_mut()
            .entity_mut(actor)
            .insert(VoxelSelectionGlow::default());
    }
    crate::render::test_support::scene::ready(&mut app, cam, |image| image != unlit);
    supervision::admit_timing(&mut app, "compare").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let capture = |app: &mut App, count, full| capture_window(app, cam, ultra, count, full);
    // Exercise the single-owner halo's direct ink read and the unlit path.
    // The paired halo instead combines saved ownership masks.
    for actor in [a, b] {
        app.world_mut()
            .entity_mut(actor)
            .remove::<VoxelSelectionGlow>();
        wait(&mut app, cam, 2, false);
        crate::render::test_support::scene::ready(&mut app, cam, |image| {
            (image != unlit) == (actor == a)
        });
        assert!(
            capture(&mut app, 2, true) == capture(&mut app, 2, false),
            "Direct winners or glow changed after deselecting {actor:?}"
        );
    }
    for actor in [a, b] {
        app.world_mut()
            .entity_mut(actor)
            .insert(VoxelSelectionGlow::default());
    }
    // Move the same two glow owners between opposite edges. Push the
    // second into the opaque pass to exercise the solo scissor as well.
    for (x, y, count) in [
        (0., 0., 2),
        (-68., 34., 2),
        (68., -34., 2),
        (65., 0., 1),
        (-65., 0., 1),
    ] {
        if ultra && count == 1 {
            // OIT requires the entire target. A solo pass also supports
            // a viewport offset that isn't a multiple of the group size.
            app.world_mut().get_mut::<Camera>(cam).unwrap().viewport =
                Some(viewport(13, 7, 489, 273));
        }
        app.world_mut().get_mut::<Transform>(a).unwrap().translation = centre + Vec3::new(x, y, 0.);
        let offset = if count == 1 {
            Vec3::Z * -250.
        } else {
            Vec3::new(-x, -y, -8.)
        };
        app.world_mut().get_mut::<Transform>(b).unwrap().translation = centre + offset;
        assert!(
            capture(&mut app, count, true) == capture(&mut app, count, false),
            "Windowed ink differs at {x},{y} with {count} fades"
        );
    }
    if ultra {
        // Switch from a solo fade to two intersecting private surfaces and
        // an opaque actor. Compare against fresh depth for every pass.
        app.world_mut().get_mut::<Camera>(cam).unwrap().viewport = Some(viewport(0, 0, 512, 287));
        app.world_mut().get_mut::<Transform>(a).unwrap().translation = centre;
        app.world_mut().get_mut::<Transform>(b).unwrap().translation =
            centre + Vec3::new(4., 0., -7.);
        let rear = crowd(&mut app, 1)[0];
        wait(&mut app, cam, 3, false);
        app.world_mut()
            .get_mut::<Transform>(rear)
            .unwrap()
            .translation = centre + Vec3::new(-4., 0., -16.);
        app.world_mut()
            .entity_mut(cam)
            .insert(VoxelCameraFadeRange::new(0., 112.).unwrap());
        let reference = capture(&mut app, 2, true);
        let shared = capture(&mut app, 2, false);
        let report = app
            .world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .unwrap();
        assert_eq!(report.expected, 3);
        assert!(reference == shared, "Shared opaque depth changed the image");
    }
    supervision::boundary(&mut app, "after").unwrap();
}

fn inventory(app: &App, cameras: &[Entity], label: &str) -> u64 {
    let world = app.sub_app(RenderApp).world();
    let mut ids = std::collections::HashSet::new();
    let mut bytes = 0;
    for &cam in cameras {
        let p = pages(app, cam).unwrap();
        assert!(ids.insert(p.hits.id()));
        assert!(p.published.load(Relaxed));
        bytes += p.bytes();
    }
    let peak = world.resource::<Pool>().charged;
    assert!(peak >= bytes);
    let scratch = if app.world().get::<VoxelRasterCamera>(cameras[0]).is_some() {
        let report = crate::render::raster::audit::inspect(app, label);
        assert_eq!(report.cameras.len(), cameras.len());
        report.cameras.values().map(|a| a.scratch).sum::<u64>()
    } else {
        0
    };
    eprintln!(
        "storage,{label},views={},pages={bytes},charged={peak},raster={scratch}",
        cameras.len()
    );
    bytes
}

// High owns one live indirect remap. Two live High views must both use
// ordinary draws, with no stale Standard overlay. Ultra owns per-view scratch.
fn two_views(app: &mut App, first: Entity, second: Entity, expected: &[u8], label: &str) {
    if app.world().get::<VoxelStandardCamera>(first).is_some() {
        update_until(app, |a| {
            let status = a.world().resource::<VoxelRenderStatus>();
            [first, second].iter().all(|&id| {
                !status.standard(id)
                    && status.view(id).is_some_and(|r| r.submitted() == 9)
                    && pages(a, id).is_none_or(|p| !p.published.load(Relaxed))
            })
        });
        eprintln!("storage,{label},two High cameras ordinary fallback");
    } else {
        wait(app, second, 9, false);
        inventory(app, &[first, second], label);
        assert!(screenshot(app, first) == expected);
    }
}

#[test]
#[ignore = "Supervised High or Ultra OIT pipeline lifetime with one then two fades"]
fn prewarm() {
    let mut app = setup();
    supervision::admit(&mut app, "solo").unwrap();
    let cam = camera(&mut app, 0, UVec2::splat(SIZE));
    app.world_mut().entity_mut(cam).remove::<MsaaOit>();
    crowd(&mut app, 1);
    wait(&mut app, cam, 1, false);
    let pool = |a: &App| {
        a.sub_app(RenderApp)
            .world()
            .resource::<Pool>()
            .pipeline
            .is_some()
    };
    assert!(!pool(&app));
    app.world_mut().entity_mut(cam).insert(MsaaOit::default());
    wait(&mut app, cam, 1, false);
    let prepared = if bevy::tasks::cfg::multi_threaded!() && !cfg!(target_os = "macos") {
        let ready = |a: &App| {
            a.sub_app(RenderApp)
                .world()
                .resource::<Pool>()
                .pipeline
                .as_ref()
                .and_then(|slot| slot.get())
                .map(RenderPipeline::id)
        };
        update_until(&mut app, |a| ready(a).is_some());
        ready(&app)
    } else {
        assert!(!pool(&app));
        None
    };
    assert!(pages(&app, cam).is_none());
    assert_eq!(app.sub_app(RenderApp).world().resource::<Pool>().charged, 0);
    supervision::admit_timing(&mut app, "overlap").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    crowd(&mut app, 1);
    wait(&mut app, cam, 2, false);
    if let Some(id) = prepared {
        assert_eq!(pages(&app, cam).unwrap().pipeline.id(), id);
    }
    supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "Supervised two-camera tile retention, pressure and resize"]
fn verify_capacity() {
    let mut app = setup();
    supervision::admit(&mut app, "crowd").unwrap();
    let first = camera(&mut app, 0, UVec2::splat(SIZE));
    let actors = crowd(&mut app, 9);
    wait(&mut app, first, 9, false);
    let centre = *app.world().get::<Transform>(actors[0]).unwrap();
    let initial = screenshot(&mut app, first);
    let dense = inventory(&app, &[first], "dense");
    for (&actor, i) in actors.iter().zip(0_u16..) {
        let delta = Vec3::new(f32::from(i % 3) - 1., f32::from(i / 3) - 1., 0.) * 50.;
        app.world_mut()
            .entity_mut(actor)
            .insert(Transform::from_translation(centre.translation + delta));
    }
    for _ in 0..2 {
        for z in [225., 180., 225.] {
            app.world_mut()
                .get_mut::<Transform>(first)
                .unwrap()
                .translation
                .z = z;
            app.update();
            inventory(&app, &[first], "zoom");
            wait(&mut app, first, 9, false);
        }
    }
    let sparse = inventory(&app, &[first], "sparse");
    assert!(sparse < dense);
    let expected = screenshot(&mut app, first);
    assert!(expected != initial);
    supervision::admit(&mut app, "second").unwrap();
    let second = camera(&mut app, 1, UVec2::new(384, 256));
    app.world_mut()
        .get_mut::<Transform>(second)
        .unwrap()
        .translation
        .z = 180.;
    two_views(&mut app, first, second, &expected, "two");
    supervision::admit(&mut app, "resize").unwrap();
    let image = target(&mut app, 512, 384);
    app.world_mut().entity_mut(second).insert(image);
    app.world_mut().get_mut::<Camera>(second).unwrap().viewport = Some(viewport(0, 0, 512, 384));
    app.update();
    if app.world().get::<VoxelRasterCamera>(first).is_some() {
        inventory(&app, &[first, second], "resize");
    }
    two_views(&mut app, first, second, &expected, "resized");
    app.world_mut().despawn(second);
    wait(&mut app, first, 9, false);
    assert_eq!(inventory(&app, &[first], "retained"), sparse);
    assert!(screenshot(&mut app, first) == expected);
    if app.world().contains_resource::<VoxelRasterBudget>() {
        app.insert_resource(VoxelRasterBudget(sparse - 1));
        update_until(&mut app, |a| {
            pages(a, first).is_none()
                && a.sub_app(RenderApp)
                    .world()
                    .resource::<Pool>()
                    .rejected
                    .get(&render_id(a, first))
                    == Some(&Issue::Budget)
        });
        app.insert_resource(VoxelRasterBudget(3 << 30));
        wait(&mut app, first, 9, false);
        assert!(screenshot(&mut app, first) == expected);
    }
    for actor in actors {
        app.world_mut().entity_mut(actor).insert(centre);
    }
    app.world_mut()
        .get_mut::<Transform>(first)
        .unwrap()
        .translation
        .z = 100.;
    wait(&mut app, first, 9, false);
    assert!(screenshot(&mut app, first) == initial);
    supervision::admit_timing(&mut app, "release").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    app.world_mut().despawn(first);
    app.update();
    app.update();
    assert_eq!(app.sub_app(RenderApp).world().resource::<Pool>().charged, 0);
    supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "Supervised fixed-count serial cost, no screenshots or readbacks"]
fn measure_passes() {
    let mut app = setup();
    let label = std::env::var("RWR_GPU_CASE").unwrap();
    let count = label.rsplit('-').next().unwrap().parse().unwrap();
    supervision::admit(&mut app, "dense").unwrap();
    let cam = camera(&mut app, 0, UVec2::splat(SIZE));
    crowd(&mut app, count);
    wait(&mut app, cam, count, false);
    for _ in 0..20 {
        app.update();
    }
    supervision::admit_timing(&mut app, &label).unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let start = gpu_benchmark::completed(&app);
    let mut times = [0.; 61];
    for ms in &mut times {
        let clock = std::time::Instant::now();
        app.update();
        *ms = clock.elapsed().as_secs_f64() * 1000.;
        assert_eq!(
            pages(&app, cam).map(|p| p.strips.len()),
            (count > 1).then_some(count)
        );
        let status = app.world().resource::<VoxelRenderStatus>();
        if let Some(r) = status.raster(cam) {
            assert!(r.matches_request() && r.partial == count);
        } else {
            assert!(status.standard(cam));
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
    assert_eq!(gpu_benchmark::completed(&app) - start, 61);
    times.sort_by(f64::total_cmp);
    eprintln!(
        "timing,{label},median_ms={:.4},p95_ms={:.4}",
        times[30], times[57]
    );
}
