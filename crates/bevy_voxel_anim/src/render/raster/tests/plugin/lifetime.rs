//! 9.6B.3E. Exercise the installed plugin with the bundled arm.
//! View images are compared in memory. No camera resources survive via the test.
use super::{LIMIT, selected};
use crate::{
    VoxelPath, VoxelRasterBudget, VoxelRasterCamera, VoxelRasterIssue, VoxelRenderPreferences,
    VoxelRenderStatus,
    components::SkeletonData,
    render::test_support::{
        camera::{camera_on, render_id, viewport},
        device,
        scene::child,
        screenshot, supervised_with, target, update_until,
    },
};
use crate::{
    VoxelRasterReport,
    plugin_tests::spawn_paused_arm,
    render::raster::audit::{self, inspect},
};
use bevy::{camera::Hdr, core_pipeline::tonemapping::DebandDither};
use bevy::{
    camera::{Viewport, visibility::RenderLayers},
    prelude::Camera as BevyCamera,
    prelude::*,
};
use gpu_benchmark::supervision;

// Resizes need separate admission. Finish all of them before requesting
// the supervisor's final fixed-workload boundary pair.
pub(super) fn host(path: VoxelPath) -> App {
    host_with_playback(path, default())
}

pub(super) fn host_with_playback(path: VoxelPath, execution: crate::VoxelPlaybackExecution) -> App {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let gpu = device();
    let mut app = supervised_with(&gpu, |app| {
        app.insert_resource(execution)
            .insert_resource(VoxelRenderPreferences::new(path, default()))
            .insert_resource(VoxelRasterBudget(LIMIT))
            .add_plugins(crate::VoxelAnimPlugin);
    });
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    app
}

pub(super) fn settled(app: &mut App, expected: usize) {
    supervision::admit_timing(app, "settled").unwrap();
    app.update();
    supervision::boundary(app, "before").unwrap();
    expire(app);
    supervision::boundary(app, "after").unwrap();
    assert_eq!(inspect(app, "settled").cameras.len(), expected);
}

fn arm(app: &mut App, layer: usize, time: f32) -> Entity {
    supervision::admit(app, "arm").unwrap();
    let root = spawn_paused_arm(app.world_mut());
    update_until(app, |a| a.world().get::<SkeletonData>(root).is_some());
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(root)
        .unwrap()
        .time = time;
    let draw = child(app, root);
    app.world_mut()
        .entity_mut(draw)
        .insert(RenderLayers::layer(layer));
    root
}

const SMALL: UVec2 = UVec2::new(320, 180);
const OTHER: UVec2 = UVec2::new(257, 173);
const HD: UVec2 = UVec2::new(1920, 1080);

fn rect(size: UVec2) -> Viewport {
    let (x, y) = if size == OTHER { (31, 13) } else { (16, 8) };
    viewport(x, y, size.x, size.y)
}

fn backing(size: UVec2) -> UVec2 {
    UVec2::new((size.x + 32).next_multiple_of(64), size.y + 32)
}

fn view(app: &mut App, layer: usize, size: UVec2) -> Entity {
    supervision::admit(app, "new-camera").unwrap();
    let camera = camera_on(
        app,
        isize::try_from(layer).unwrap(),
        rect(size),
        Vec3::Z * 20.,
        backing(size),
    );
    app.world_mut().entity_mut(camera).insert((
        RenderLayers::layer(layer),
        Hdr,
        DebandDither::Disabled,
        VoxelRasterCamera,
    ));
    camera
}

fn resize(app: &mut App, cam: Entity, size: UVec2) {
    supervision::admit(app, "replace-target").unwrap();
    let extent = backing(size);
    let image = target(app, extent.x, extent.y);
    app.world_mut().entity_mut(cam).insert(image);
    app.world_mut().get_mut::<BevyCamera>(cam).unwrap().viewport = Some(rect(size));
}

pub(super) fn report(app: &App, cam: Entity) -> Option<VoxelRasterReport> {
    app.world()
        .resource::<VoxelRenderStatus>()
        .raster(cam)
        .copied()
}

// The first update publishes a previous schedule that could predate the
// request. Wait for a newer submission before starting the readback.
pub(super) fn capture(app: &mut App, cam: Entity) -> Vec<u8> {
    app.update();
    let fence = report(app, cam);
    update_until(app, |a| {
        report(a, cam).is_some_and(|r| {
            r.camera == cam
                && r.matches_request()
                && fence.is_none_or(|old| (r.generation, r.frame) > (old.generation, old.frame))
        })
    });
    let pixels = screenshot(app, cam);
    assert!(selected(app, cam));
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[2] > 100));
    pixels
}

fn same(app: &mut App, cam: Entity, expected: &[u8]) {
    let actual = capture(app, cam);
    assert!(
        actual == expected,
        "camera {cam:?}: {} != {}",
        blake3::hash(&actual),
        blake3::hash(expected)
    );
}

fn expire(app: &mut App) {
    // Allow the texture cache's three idle frames plus extraction latency.
    for _ in 0..6 {
        app.update();
    }
}

#[test]
#[ignore = "Supervised independent views, buffer replacement and repeated teardown"]
fn verify_bevy_plugin_lifetimes() {
    let mut app = host(VoxelPath::ComputeIndirect);
    exercise(&mut app);
    // The final fixed workload checks the settled cache after all removals.
    settled(&mut app, 0);
}

fn exercise(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK));
    let first = arm(app, 1, 0.125);
    let a = view(app, 1, SMALL);
    let baseline = capture(app, a);
    let id = render_id(app, a);
    let original = inspect(app, "one").cameras[&id];
    let second = arm(app, 2, 0.875);
    let b = view(app, 2, OTHER);
    let other = capture(app, b);
    let bid = render_id(app, b);
    same(app, a, &baseline);
    let pair = inspect(app, "grown-pages");
    assert_eq!(pair.cameras.len(), 2);
    let left = pair.cameras[&id];
    let right = pair.cameras[&bid];
    assert_eq!(left.pages, right.pages);
    assert_ne!(left.pages[0], original.pages[0]);
    assert_ne!(left.pages[1], original.pages[1]);
    // Geometry and pose pages grew, but A's viewport did not. Pass zero
    // retains its output plane across page replacement at the same size.
    assert_eq!(left.output, original.output);
    assert_ne!(left.output, right.output);
    assert_eq!(
        pair.estimate,
        left.scratch + left.attachments + right.scratch + right.attachments + pair.shared
    );

    // Change the live pose without changing page or target identities.
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(second)
        .unwrap()
        .time = 0.25;
    assert!(capture(app, b) != other);
    same(app, a, &baseline);
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(second)
        .unwrap()
        .time = 0.875;
    same(app, b, &other);

    // Reject only B on a format mismatch, including cached indirect work.
    supervision::admit(app, "fallback").unwrap();
    app.world_mut().entity_mut(b).remove::<Hdr>();
    update_until(app, |a| {
        report(a, b).is_some_and(|r| {
            r.issue == Some(VoxelRasterIssue::Camera)
                && r.fallback == Some(VoxelPath::ComputeIndirect)
                && r.composed == 0
        })
    });
    let fallback = screenshot(app, b);
    app.world_mut().entity_mut(b).remove::<VoxelRasterCamera>();
    assert!(fallback == screenshot(app, b));
    same(app, a, &baseline);
    assert_eq!(inspect(app, "fallback").cameras.len(), 1);
    supervision::admit(app, "restore").unwrap();
    app.world_mut()
        .entity_mut(b)
        .insert((Hdr, VoxelRasterCamera));
    same(app, b, &other);
    let restored = inspect(app, "restored");
    assert_ne!(restored.cameras[&bid].output, right.output);
    assert_eq!(restored.cameras[&id].output, left.output);

    // A different pose on the same camera must leave no old winner behind.
    app.world_mut().entity_mut(b).insert(RenderLayers::layer(1));
    assert!(capture(app, b) != other);
    app.world_mut().entity_mut(b).insert(RenderLayers::layer(2));
    same(app, b, &other);
    resize_pair(app, a, b, &baseline, &other);
    app.world_mut().despawn(b);
    expire(app);
    assert!(report(app, b).is_none());
    same(app, a, &baseline);
    let one = inspect(app, "survivor");
    assert_eq!(one.cameras.len(), 1);
    assert_eq!(one.cameras[&id].pages, left.pages);
    assert_eq!(one.shared, pair.shared);
    cycles(app, a, &baseline, &other);
    app.world_mut().despawn(a);
    app.world_mut().despawn(first);
    app.world_mut().despawn(second);
    expire(app);
    let empty = inspect(app, "empty");
    assert_eq!(empty.estimate, 0);
    assert!(report(app, a).is_none());
}

fn resize_pair(app: &mut App, a: Entity, b: Entity, baseline: &[u8], other: &[u8]) {
    // Both new views fit together, but keeping both old views as well
    // exceeds the allowance by one byte. Dropping either old reservation
    // before the second admission would make the check incorrectly pass.
    let pair = inspect(app, "before-resize");
    resize(app, a, HD);
    let hd = capture(app, a);
    let large = inspect(app, "hd").cameras[&render_id(app, a)];
    same(app, b, other);
    resize(app, a, SMALL);
    same(app, a, baseline);
    expire(app);
    // Both cameras show one copy of the same arm. The adaptive reference
    // table and feedback stay live across the resize and are charged once.
    for camera in pair.cameras.values() {
        assert_eq!(camera.reusable_ids, large.reusable_ids);
    }
    let replacement = large.scratch + large.attachments - large.reusable_ids;
    let allowance = pair.estimate + 2 * replacement - 1;
    app.insert_resource(VoxelRasterBudget(allowance));
    resize(app, a, HD);
    resize(app, b, HD);
    app.update();
    app.update();
    let reports = [a, b].map(|cam| report(app, cam).unwrap());
    eprintln!("resize,{reports:?}");
    assert_eq!(reports.iter().filter(|r| r.matches_request()).count(), 1);
    assert_eq!(
        reports
            .iter()
            .filter(|r| r.issue == Some(VoxelRasterIssue::Budget)
                && r.composed == 0
                && r.fallback == Some(VoxelPath::ComputeIndirect))
            .count(),
        1
    );
    // Once the outgoing reservations expire, both views fit without
    // changing either camera or increasing the allowance.
    app.update();
    assert!(selected(app, a) && selected(app, b));
    app.insert_resource(VoxelRasterBudget(LIMIT));
    same(app, a, &hd);
    assert!(capture(app, b) != hd);
    inspect(app, "two-hd");
    resize(app, a, SMALL);
    resize(app, b, OTHER);
    same(app, a, baseline);
    same(app, b, other);
    expire(app);
    assert_eq!(inspect(app, "shrink").estimate, pair.estimate);
}

fn cycles(app: &mut App, a: Entity, baseline: &[u8], other: &[u8]) {
    let mut last = None;
    for _ in 0..3 {
        let b = view(app, 2, OTHER);
        same(app, b, other);
        let id = render_id(app, b);
        let initial = inspect(app, "recreated").cameras[&id];
        if let Some((old, previous)) = last {
            assert_ne!(id, old);
            assert_ne!(initial.output, previous);
        }
        resize(app, b, HD);
        let _ = capture(app, b);
        let peak = inspect(app, "cycle-hd");
        let grown = peak.cameras[&id];
        assert_ne!(grown.output, initial.output);
        last = Some((id, grown.output));
        app.world_mut().despawn(b);
        expire(app);
        assert!(report(app, b).is_none());
        let retained = inspect(app, "cycle-dropped");
        assert_eq!(retained.cameras.len(), 1);
        assert!(!retained.cameras.contains_key(&id));
        same(app, a, baseline);
    }
}

#[test]
#[ignore = "Supervised async warm-up, fresh reports and GPU resource reinitialisation"]
fn verify_bevy_plugin_recovery() {
    let mut host = host(VoxelPath::VertexDirect);
    let app = &mut host;
    {
        app.insert_resource(ClearColor(Color::BLACK));
        arm(app, 1, 0.125);
        let cam = view(app, 1, SMALL);
        // Warm ordinary billboards first so an initial fallback can draw.
        app.world_mut()
            .entity_mut(cam)
            .remove::<VoxelRasterCamera>();
        update_until(app, |a| {
            a.world()
                .resource::<VoxelRenderStatus>()
                .view(cam)
                .is_some_and(|r| r.active() == Some(VoxelPath::VertexDirect))
        });
        app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
        // Request capture before the first compute pipelines have compiled.
        app.update();
        app.update();
        let warming = report(app, cam).unwrap();
        eprintln!("warm,{warming:?}");
        assert_eq!(warming.issue, Some(VoxelRasterIssue::Pending));
        assert!(!warming.matches_request());
        assert_eq!(warming.fallback, Some(VoxelPath::VertexDirect));
        let baseline = capture(app, cam);
        let id = render_id(app, cam);
        let old = inspect(app, "before-reset").cameras[&id];
        let before = report(app, cam).unwrap();
        supervision::admit(app, "reinitialise").unwrap();
        audit::recreate(app);
        assert_eq!(inspect(app, "reset").estimate, 0);
        app.update();
        assert!(report(app, cam).is_none());
        app.update();
        let waiting = report(app, cam).unwrap();
        eprintln!("reset,{waiting:?}");
        assert!(waiting.generation > before.generation && !waiting.matches_request());
        assert_eq!(waiting.fallback, Some(VoxelPath::VertexDirect));
        same(app, cam, &baseline);
        let after = report(app, cam).unwrap();
        let new = inspect(app, "after-reset").cameras[&id];
        assert_ne!(old.output, new.output);
        assert_eq!(after.generation, waiting.generation);
        assert!(after.frame > waiting.frame);
        eprintln!("recovered,{after:?}");
    }
    settled(app, 1);
}
