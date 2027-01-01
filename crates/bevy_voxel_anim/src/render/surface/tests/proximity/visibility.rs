//! Compare the actual High remap against the same ordered Standard draw without it.
use super::super::readback::read_uint;
use super::*;
use crate::{
    SkinnedUniforms, VoxelRenderSettings, VoxelStandardCamera,
    render::{
        diagnostics::UnfilteredStandard,
        indirect::standard::Standard,
        test_support::scene::{child, panel},
    },
};
use bevy::render::render_resource::TextureUsages;

struct Capture {
    samples: Vec<[u32; 3]>,
    rgba: Vec<u8>,
}

fn capture(app: &mut App, cam: Entity, full: bool) -> Capture {
    let render = app.sub_app_mut(RenderApp).world_mut();
    if full {
        render.insert_resource(UnfilteredStandard);
    } else {
        render.remove_resource::<UnfilteredStandard>();
    }
    for _ in 0..5 {
        app.update();
    }
    let rgba = screenshot(app, cam);
    let status = app.world().resource::<VoxelRenderStatus>();
    let report = status.view(cam).unwrap();
    assert!(status.standard(cam));
    if full {
        assert_eq!(report.compute, 2);
    } else {
        assert!(report.matches_request());
        assert_eq!(report.compacted, 2);
        assert_eq!(report.calls, 2, "tie must cross two page runs");
    }
    let world = app.sub_app(RenderApp).world();
    let id = app.world().get::<RenderEntity>(cam).unwrap().id();
    let (size, [owner, colour, z]) = world.resource::<Standard>().samples(id);
    let samples = read_uint(world, size, owner, z)
        .into_iter()
        .flatten()
        .zip(read_uint(world, size, colour, z).into_iter().flatten())
        .map(|(a, b)| [a.owner, a.depth.to_bits(), b.owner])
        .collect();
    Capture { samples, rgba }
}

fn compare(app: &mut App, cam: Entity, label: &str, challenge: bool) -> Capture {
    let high = capture(app, cam, false);
    let full = capture(app, cam, true);
    let winners = full
        .samples
        .iter()
        .filter(|s| s[1] != 0)
        .map(|s| s[0])
        .collect::<std::collections::BTreeSet<_>>();
    let mut delta = [0usize; 3];
    let mut lost = 0;
    for (a, b) in high.samples.iter().zip(&full.samples) {
        for i in 0..3 {
            delta[i] += usize::from(a[i] != b[i]);
        }
        lost += usize::from(a[1] == 0 && b[1] != 0);
    }
    let pixels = high
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(full.rgba.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    eprintln!(
        "{label} winners={winners:?} different(owner,depth,colour)={delta:?} lost={lost} pixels={pixels}"
    );
    assert_eq!(winners.len(), if label == "tie" { 1 } else { 2 });
    // The historical audit may report a defect. Any candidate must match exactly.
    if !challenge || std::env::var("RWR_GPU_CASE").as_deref() != Ok("baseline") {
        assert_eq!((delta, pixels), ([0; 3], 0), "{label}");
    }
    full
}

#[test]
#[ignore = "requires supervised High 4x MSAA"]
fn standard_visibility() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let mut app = headless_path(VoxelRenderPreferences::compacted(), |app| {
        gpu_benchmark::install(app, false);
    });
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let cam = camera(&mut app, 30.);
    app.world_mut()
        .entity_mut(cam)
        .remove::<VoxelCameraFade>()
        .insert((VoxelStandardCamera, Transform::from_xyz(0., 1., 30.)));
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages =
        (TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT).into();
    app.world_mut()
        .resource_mut::<crate::cache::VoxelGeometryCache>()
        .pool
        .configure_renderer(8, 8);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bypass_skinning = true;
    let clips = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(crate::plugin_tests::clips());
    let [front, rear] = [
        LinearRgba::new(1., 0., 0., 1.),
        LinearRgba::new(0., 1., 0., 1.),
    ]
    .map(|color| {
        let mut m = crate::plugin_tests::arm();
        m.points.retain(|p| p.position.as_ivec3() == IVec3::Y);
        assert_eq!(m.points.len(), 1);
        m.point_count = 1;
        m.points[0].color = color;
        let h = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(m);
        spawn(&mut app, h, clips.clone(), "swing", 0.)
    });
    update_until(&mut app, |app| {
        let s = app.world().resource::<VoxelRenderStatus>();
        s.standard(cam) && s.view(cam).is_some_and(|r| r.compacted == 2)
    });
    supervision::admit_timing(&mut app, "comparisons").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let set = |app: &mut App, actor, x, z, width, offset, bias| {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation = Vec3::new(x, 0., z);
        let id = child(app, actor);
        let mut u = app.world_mut().get_mut::<SkinnedUniforms>(id).unwrap();
        u.point_size = width;
        u.outline_offset = offset;
        u.outline_depth_offset = bias;
    };
    set(&mut app, front, 0., 0., 0.5, 0., 0.);
    set(&mut app, rear, 0., 0., 0.5, 0., 0.);
    compare(&mut app, cam, "tie", false);
    set(&mut app, rear, 12.35, 0., 0.5, 0., 0.);
    compare(&mut app, cam, "edge", false);
    // At 30 units a world unit covers 7.73 px. A smaller rear body
    // sits in the annulus covered only by the unused Classic outline.
    set(&mut app, rear, 0.75, -5., 0.22, 0., 0.);
    let control = compare(&mut app, cam, "narrow", false);
    set(&mut app, front, 0., 0., 0.5, 0.7, 2.5);
    let wide = compare(&mut app, cam, "wide", true);
    assert!(control.samples.iter().eq(&wide.samples));
    set(&mut app, front, 0., 0., 0.5, 0.7, 8.);
    let biased = compare(&mut app, cam, "bias", false);
    assert!(control.samples.iter().eq(&biased.samples));
    set(&mut app, front, 0., 0., 1.88, 0.2, 2.5);
    set(&mut app, rear, 1.5, -5., 0.22, 0., 0.);
    let bare = compare(&mut app, cam, "oversize", false);
    panel(
        &mut app,
        Vec3::new(0., 1., 10.),
        Color::srgb(0., 0., 1.),
        false,
    );
    crate::render::test_support::scene::ready(&mut app, cam, |p| p[2] > 200 && p[0] < 20);
    let wall = compare(&mut app, cam, "wall", false);
    assert!(wall.rgba != bare.rgba);
    assert!(
        wall.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[2] > 200 && p[0] < 20)
    );
    app.world_mut().despawn(cam);
    for _ in 0..5 {
        app.update();
    }
    let status = app.world().resource::<VoxelRenderStatus>();
    assert!(status.view(cam).is_none() && !status.standard(cam));
    supervision::boundary(&mut app, "after").unwrap();
}
