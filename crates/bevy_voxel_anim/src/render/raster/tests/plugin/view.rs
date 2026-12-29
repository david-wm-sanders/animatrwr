//! Replay the two offset cameras from Plan 25 through the installed plugin.
use super::{
    VoxelPath, VoxelRasterCamera, VoxelRasterIssue,
    lifetime::{capture, host, report, settled},
    running_cowboy, screenshot, spawn_actor, update_until,
};
use crate::{
    components::{AnimationPlayer, SkeletonData},
    render::{
        raster::audit::inspect,
        test_support::{
            camera::{camera_on, viewport},
            scene::child,
        },
    },
};
use bevy::{
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::tonemapping::DebandDither,
    prelude::*,
};
use gpu_benchmark::supervision;

const TARGET: UVec2 = UVec2::new(384, 224);

fn check_pixels(app: &App, cam: Entity, pixels: &[u8], empty: bool) {
    let rect = app
        .world()
        .get::<Camera>(cam)
        .unwrap()
        .viewport
        .as_ref()
        .unwrap();
    assert_eq!(pixels.len(), TARGET.element_product() as usize * 4);
    let mut coloured = 0;
    for (i, pixel) in (0u32..).zip(pixels.as_chunks::<4>().0) {
        if pixel[..3] != [0; 3] {
            let pos = UVec2::new(i % TARGET.x, i / TARGET.x);
            assert!(
                pos.cmpge(rect.physical_position).all()
                    && pos.cmplt(rect.physical_position + rect.physical_size).all(),
                "outside viewport {pos:?}"
            );
            coloured += 1;
        }
    }
    eprintln!("view,{cam:?},{coloured} coloured pixels");
    if empty {
        assert_eq!(coloured, 0);
    } else {
        assert!(coloured > 500);
    }
}

fn fallback(app: &mut App, cam: Entity) -> Vec<u8> {
    update_until(app, |a| {
        report(a, cam).is_some_and(|r| {
            r.issue == Some(VoxelRasterIssue::Camera)
                && r.fallback == Some(VoxelPath::VertexDirect)
                && r.billboards == 1
                && r.composed == 0
        })
    });
    let pixels = screenshot(app, cam);
    check_pixels(app, cam, &pixels, false);
    pixels
}

#[test]
#[ignore = "Supervised offset cameras and fallback with the vanilla running cowboy"]
fn verify_camera_routes() {
    let mut app = host(VoxelPath::VertexDirect);
    app.insert_resource(ClearColor(Color::BLACK));
    supervision::admit(&mut app, "first-view").unwrap();
    let (model, clip) = running_cowboy();
    let first = spawn_actor(&mut app, model.clone(), clip.clone(), 0.);
    let a = camera_on(
        &mut app,
        0,
        viewport(16, 8, 320, 180),
        Vec3::Z * 100.,
        TARGET,
    );
    app.world_mut().entity_mut(a).insert(VoxelRasterCamera);
    // The old adapter could compose directly into sRGB. Production requires HDR.
    fallback(&mut app, a);
    supervision::admit(&mut app, "enable-hdr").unwrap();
    app.world_mut()
        .entity_mut(a)
        .insert((Hdr, DebandDither::Disabled));
    let baseline = capture(&mut app, a);
    check_pixels(&app, a, &baseline, false);

    supervision::admit(&mut app, "second-view").unwrap();
    for id in [child(&app, first), a] {
        app.world_mut()
            .entity_mut(id)
            .insert(RenderLayers::layer(1));
    }
    let second = spawn_actor(&mut app, model, clip, 0.2);
    let b = camera_on(
        &mut app,
        1,
        viewport(60, 24, 240, 172),
        Vec3::new(70., 20., 60.),
        TARGET,
    );
    app.world_mut()
        .entity_mut(b)
        .insert((Hdr, DebandDither::Disabled, VoxelRasterCamera));
    update_until(&mut app, |a| {
        a.world().get::<SkeletonData>(second).is_some()
    });
    let other = capture(&mut app, b);
    check_pixels(&app, b, &other, false);
    app.world_mut()
        .get_mut::<AnimationPlayer>(second)
        .unwrap()
        .time = 0.05;
    let moved = capture(&mut app, b);
    check_pixels(&app, b, &moved, false);
    assert!(other != moved);
    assert!(capture(&mut app, a) == baseline);

    app.world_mut().entity_mut(b).insert(RenderLayers::layer(7));
    let empty = screenshot(&mut app, b);
    check_pixels(&app, b, &empty, true);
    assert_eq!(inspect(&app, "empty-layer").cameras.len(), 1);
    app.world_mut().despawn(b);
    supervision::admit(&mut app, "resize").unwrap();
    app.world_mut().get_mut::<Camera>(a).unwrap().viewport = Some(viewport(32, 20, 281, 157));
    let resized = capture(&mut app, a);
    check_pixels(&app, a, &resized, false);
    assert!(resized != baseline && report(&app, b).is_none());
    check_recovery(&mut app, a, &resized);
    settled(&mut app, 1);
}

fn check_recovery(app: &mut App, cam: Entity, resized: &[u8]) {
    supervision::admit(app, "depth-attachment-only").unwrap();
    let usage = app
        .world()
        .get::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages;
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages = wgpu::TextureUsages::RENDER_ATTACHMENT.into();
    let unavailable = fallback(app, cam);
    app.world_mut()
        .entity_mut(cam)
        .remove::<VoxelRasterCamera>();
    assert!(screenshot(app, cam) == unavailable);
    supervision::admit(app, "restore-depth").unwrap();
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages = usage;
    app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
    assert!(capture(app, cam) == resized);
    supervision::admit(app, "single-sample").unwrap();
    app.world_mut().entity_mut(cam).insert(Msaa::Off);
    fallback(app, cam);
    supervision::admit(app, "restore-msaa").unwrap();
    app.world_mut().entity_mut(cam).insert(Msaa::Sample4);
    assert!(capture(app, cam) == resized);
}
