//! Exercise the viewer's actual per-camera routes with a stationary rear control.
#[cfg(feature = "compute-rasterisation")]
mod recovery;

use super::{
    owners::{spawn, vanilla},
    *,
};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy_rwr_assets::{
    VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use gpu_benchmark::supervision;

// The cowboy’s bind axis is at Z = 0.5.
const OPAQUE_Z: f32 = CameraCapsule::OPAQUE + 0.5;
const MIDPOINT_Z: f32 = CameraCapsule::MIDPOINT + 0.5;

fn camera(app: &mut App, z: f32) -> Entity {
    let image = target(app, 192, 192);
    app.world_mut()
        .spawn((
            Camera3d::default(),
            image,
            bevy::camera::Hdr,
            Tonemapping::None,
            DebandDither::Disabled,
            Msaa::Sample4,
            Transform::from_xyz(0.5, 27.5, z),
            VoxelCameraFade,
        ))
        .id()
}

fn actors(app: &mut App) -> Entity {
    pair(app).0
}

fn pair(app: &mut App) -> (Entity, Entity) {
    let clips = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(parse_animation_asset(&vanilla("soldier_animations.xml")).unwrap());
    let [cowboy, panda] = ["soldier_cowboy_pink.xml", "costume_panda.xml"].map(|file| {
        let model = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(parse_voxel_model(&vanilla(file)).unwrap());
        spawn(app, model, clips.clone(), "running", 0.)
    });
    update_until(app, |app| app.world().get::<Transform>(panda).is_some());
    app.world_mut()
        .get_mut::<Transform>(panda)
        .unwrap()
        .translation
        .z = -65.;
    (cowboy, panda)
}

fn routes(app: &App, view: Entity) -> (usize, usize) {
    surfaces(app).routes(app.world().get::<RenderEntity>(view).unwrap().id())
}

// The opaque and rear-only controls use the same camera and paused pose.
// Even pixels at MSAA edges must match a whole control pixel: all depths
// of the cowboy and both Classic layers use exactly the same decision.
#[test]
#[ignore = "requires the GPU supervisor and vanilla assets"]
fn camera_dither_coverage() {
    use crate::VoxelCameraFadeRange;
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let path = match std::env::var("RWR_GPU_CASE").unwrap().as_str() {
        "dither-low" => VoxelPath::VertexDirect,
        "dither-gpu" => VoxelPath::GpuIndirect,
        _ => panic!("unknown dither case"),
    };
    let mut app = headless_path(VoxelRenderPreferences::new(path, default()), |app| {
        gpu_benchmark::install(app, false);
    });
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let cowboy = actors(&mut app);
    let view = camera(&mut app, MIDPOINT_Z);
    app.update();
    let camera_entity = app.world().get::<RenderEntity>(view).unwrap().id();
    update_until(&mut app, |app| {
        app.sub_app(RenderApp)
            .world()
            .resource::<crate::render::dither::Views>()
            .get(camera_entity)
            .is_some_and(|v| v.ready(path))
    });
    app.world_mut().entity_mut(view).remove::<VoxelCameraFade>();
    supervision::admit_timing(&mut app, "camera-dither").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let settled = |app: &mut App, expected| {
        update_until(app, |app| {
            app.world()
                .resource::<VoxelRenderStatus>()
                .view(view)
                .is_some_and(|r| r.active() == Some(path) && r.expected == expected)
        });
        let pixels = screenshot(app, view);
        assert_eq!(
            app.world()
                .resource::<VoxelRenderStatus>()
                .view(view)
                .unwrap()
                .active(),
            Some(path)
        );
        pixels
    };
    let opaque = settled(&mut app, 2);
    *app.world_mut().get_mut::<Visibility>(cowboy).unwrap() = Visibility::Hidden;
    let rear = settled(&mut app, 1);
    assert!(opaque != rear);
    *app.world_mut().get_mut::<Visibility>(cowboy).unwrap() = Visibility::Inherited;
    app.world_mut().entity_mut(view).insert(VoxelCameraFade);
    // At 22.5 units the three intermediate smoothstep factors quantise
    // to 4, 8 and 12 of the sixteen available thresholds.
    for (lo, hi, keep) in [
        (22.5, 30., 0),
        (16.5, 34.5, 4),
        (15., 30., 8),
        (10.5, 28.5, 12),
        (10., 22.5, 16),
    ] {
        app.world_mut()
            .entity_mut(view)
            .insert(VoxelCameraFadeRange::new(lo, hi).unwrap());
        let pixels = settled(&mut app, 2);
        let mut mask = [None; 16];
        assert_eq!(pixels.len(), 192 * 192 * 4);
        for (i, ((pixel, front), back)) in pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(opaque.as_chunks::<4>().0)
            .zip(rear.as_chunks::<4>().0)
            .enumerate()
        {
            assert!(pixel == front || pixel == back, "unexpected layer at {i}");
            if front != back {
                let phase = (i % 4) + 4 * ((i / 192) % 4);
                let covered = pixel == front;
                assert_eq!(*mask[phase].get_or_insert(covered), covered);
            }
        }
        assert!(mask.iter().all(Option::is_some));
        assert_eq!(mask.iter().filter(|&&hit| hit == Some(true)).count(), keep);
        eprintln!("{path:?} {keep}/16 {}", blake3::hash(&pixels));
    }
    app.world_mut().entity_mut(view).remove::<VoxelCameraFade>();
    assert!(settled(&mut app, 2) == opaque);
    supervision::boundary(&mut app, "after").unwrap();
}

fn check(app: &mut App, view: Entity, want: (usize, usize), high: bool) -> Vec<u8> {
    update_until(app, |app| {
        routes(app, view) == want
            && app
                .world()
                .resource::<VoxelRenderStatus>()
                .view(view)
                .is_some_and(|r| {
                    r.expected == 2 - want.0
                        && r.expected == r.submitted()
                        && (!high || r.compacted > 0)
                })
    });
    let frame = screenshot(app, view);
    let report = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(view)
        .unwrap();
    eprintln!("camera {want:?} {report:?} {}", blake3::hash(&frame));
    assert_eq!(routes(app, view), want);
    assert_eq!(report.submitted(), 2 - want.0);
    assert!(report.issue.is_none());
    if high {
        assert_eq!(report.compacted as usize, 2 - want.0 - want.1);
    }
    frame
}

// The guard's pacing system waits for the device after every update.
// Compare a manual transparent surface against skipping the same draw.
fn measure_skip(app: &mut App, view: Entity, cowboy: Entity) {
    for skip in [false, true, true, false, false, true] {
        let mut camera = app.world_mut().entity_mut(view);
        if skip {
            camera
                .remove::<VoxelSurfaceOpacity>()
                .insert(VoxelCameraFade);
        } else {
            camera
                .remove::<VoxelCameraFade>()
                .insert(VoxelSurfaceOpacity::uniform(cowboy, 0.));
        }
        for _ in 0..8 {
            app.update();
        }
        let start = std::time::Instant::now();
        for _ in 0..30 {
            app.update();
        }
        let mean = start.elapsed() / 30;
        assert_eq!(routes(app, view), if skip { (1, 0) } else { (0, 1) });
        eprintln!("skip,{skip},{}", mean.as_nanos());
    }
}

fn wall(app: &mut App, view: Entity, cowboy: Entity) {
    let wall = super::parity::obstacle(app);
    let transform = Transform::from_xyz(0.5, 27.5, MIDPOINT_Z - 0.5).with_scale(Vec3::splat(256.));
    app.world_mut()
        .entity_mut(wall)
        .insert((transform, Visibility::Visible));
    // Wait for the ordinary mesh pipeline, then check a central sample
    // against the wall alone. The foreground and rear must both lose depth.
    for _ in 0..30 {
        app.update();
    }
    let covered = screenshot(app, view);
    *app.world_mut().get_mut::<Visibility>(cowboy).unwrap() = Visibility::Hidden;
    let without = screenshot(app, view);
    let centre = 4 * (96 * 192 + 96);
    assert_eq!(&covered[centre..centre + 4], &without[centre..centre + 4]);
    *app.world_mut().get_mut::<Visibility>(cowboy).unwrap() = Visibility::Inherited;
    app.world_mut().despawn(wall);
    assert_ne!(
        &covered[centre..centre + 4],
        &screenshot(app, view)[centre..centre + 4]
    );
}

// At the fade midpoint the panda is about 88 units away. At 192 px,
// switching from 45 to 10 degrees takes its central 1.5-unit billboards
// from about 4 to 19 px and back, independently of the fade.
fn vary_projection(app: &mut App, view: Entity, high: bool) {
    let set_fov = |app: &mut App, degrees: f32| {
        let mut projection = app.world_mut().get_mut::<Projection>(view).unwrap();
        let Projection::Perspective(p) = projection.as_mut() else {
            panic!("expected perspective")
        };
        p.fov = degrees.to_radians();
    };
    for degrees in [45., 10., 45.] {
        set_fov(app, degrees);
        for (distance, want) in [
            (CameraCapsule::OPAQUE, (0, 0)),
            (CameraCapsule::MIDPOINT, (0, 1)),
            (CameraCapsule::HIDDEN, (1, 0)),
            (CameraCapsule::MIDPOINT, (0, 1)),
            (CameraCapsule::OPAQUE, (0, 0)),
        ] {
            app.world_mut()
                .get_mut::<Transform>(view)
                .unwrap()
                .translation
                .z = distance + 0.5;
            check(app, view, want, high);
        }
    }
}

fn sweep(app: &mut App, view: Entity, cowboy: Entity) {
    for y in [0.5, 27.5, 55.5] {
        for x in [0., CameraCapsule::MIDPOINT] {
            let eye =
                Transform::from_xyz(0.5 + x, y, 4.5).looking_at(Vec3::new(0.5, y, 0.5), Vec3::Y);
            app.world_mut().entity_mut(view).insert(eye);
            app.update();
            assert_eq!(routes(app, view), if x == 0. { (1, 0) } else { (0, 1) });
        }
    }
    app.world_mut()
        .entity_mut(view)
        .insert(Transform::from_xyz(0.5, 27.5, MIDPOINT_Z));
    for i in 0_u16..16 {
        app.world_mut()
            .get_mut::<crate::components::AnimationPlayer>(cowboy)
            .unwrap()
            .time = f32::from(i) / 40.;
        app.update();
        assert_eq!(routes(app, view), (0, 1));
        let requests = app.sub_app(RenderApp).world().resource::<Requests>();
        let eye = app.world().get::<RenderEntity>(view).unwrap().id();
        assert_eq!(requests.0[&eye][0].opacity, 0.5);
    }
}

#[test]
#[ignore = "requires a supervised 4x camera case and vanilla installation"]
fn camera_capsule_routes() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let case = std::env::var("RWR_GPU_CASE").unwrap();
    let high = case == "camera-high";
    let preferences = match case.as_str() {
        "camera-direct" => VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default()),
        "camera-indirect" => VoxelRenderPreferences::new(VoxelPath::ComputeIndirect, default()),
        "camera-high" => VoxelRenderPreferences::compacted(),
        _ => panic!("unknown camera case"),
    };
    let mut app = headless_path(preferences, |app| gpu_benchmark::install(app, false));
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let cowboy = actors(&mut app);
    let view = camera(&mut app, OPAQUE_Z);
    supervision::admit_timing(&mut app, "camera-fade").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let opaque = check(&mut app, view, (0, 0), high);
    app.world_mut()
        .get_mut::<Transform>(view)
        .unwrap()
        .translation
        .z = MIDPOINT_Z;
    let half = check(&mut app, view, (0, 1), high);
    app.world_mut()
        .entity_mut(view)
        .remove::<VoxelCameraFade>()
        .insert(VoxelSurfaceOpacity::uniform(cowboy, 0.5));
    assert!(half == check(&mut app, view, (0, 1), high));
    app.world_mut()
        .entity_mut(view)
        .remove::<VoxelSurfaceOpacity>()
        .insert(VoxelCameraFade);
    wall(&mut app, view, cowboy);
    app.world_mut()
        .entity_mut(view)
        .insert(Transform::from_xyz(0.5, 27.5, 5.5));
    let hidden = check(&mut app, view, (1, 0), high);
    measure_skip(&mut app, view, cowboy);
    assert!(hidden == screenshot(&mut app, view));
    *app.world_mut().get_mut::<Visibility>(cowboy).unwrap() = Visibility::Hidden;
    assert!(hidden == screenshot(&mut app, view));
    assert_eq!(routes(&app, view), (0, 0));
    *app.world_mut().get_mut::<Visibility>(cowboy).unwrap() = Visibility::Inherited;
    let other = camera(&mut app, OPAQUE_Z);
    app.update();
    assert!(opaque == screenshot(&mut app, other));
    assert!(hidden == screenshot(&mut app, view));
    assert_eq!(routes(&app, view), (1, 0));
    assert_eq!(routes(&app, other), (0, 0));
    if high {
        // Multiple indirect views bypass compaction independently of the fade.
        assert_eq!(
            app.world()
                .resource::<VoxelRenderStatus>()
                .view(other)
                .unwrap()
                .compacted,
            0
        );
    }
    app.world_mut().despawn(other);
    app.world_mut()
        .get_mut::<Transform>(view)
        .unwrap()
        .translation
        .z = OPAQUE_Z;
    assert!(opaque == check(&mut app, view, (0, 0), high));
    vary_projection(&mut app, view, high);
    sweep(&mut app, view, cowboy);
    supervision::boundary(&mut app, "after").unwrap();
}
