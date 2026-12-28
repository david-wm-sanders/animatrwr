//! Check the compute winners before the final hardware depth test can hide a leak.
use super::{
    VoxelPath, activate, resident, run, running_cowboy, scene, screenshot, selected, spawn_actor,
};
use crate::{
    point_pool::tests::read_range_on,
    render::{
        raster::pipelines::Slot,
        test_support::camera::{camera_on, render_id, viewport},
    },
};
use bevy::{
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::tonemapping::DebandDither,
    prelude::*,
    render::{
        RenderApp,
        renderer::{RenderDevice, RenderQueue},
    },
};

const WIDTH: usize = 320;
const HEIGHT: usize = 180;
const EMPTY: [u32; 2] = [(-1.0f32).to_bits(), 0];

fn winners(app: &App, cam: Entity) -> Vec<[u32; 2]> {
    assert!(selected(app, cam));
    let world = app.sub_app(RenderApp).world();
    let pass = resident::pass(world, render_id(app, cam));
    let bytes = read_range_on(
        world.resource::<RenderDevice>(),
        world.resource::<RenderQueue>(),
        &pass.buffers[&Slot::Raw],
        0,
        (WIDTH * HEIGHT.next_multiple_of(8) * 4 * 8) as u64,
    );
    bytemuck::cast_slice(&bytes).to_vec()
}

// The depth snapshot is linear, but the winners are in 8 × 8 tile order.
// The left wall ends halfway through column 160, covering samples 0 and 2.
fn check_opening(clear: &[[u32; 2]], actual: &[[u32; 2]], right: usize) -> usize {
    let mut visible = 0;
    let mut split = 0;
    for (i, (&before, &after)) in clear.iter().zip(actual).enumerate() {
        let pixel = i / 4;
        let x = pixel / 64 % (WIDTH / 8) * 8 + pixel % 8;
        let middle = WIDTH / 2;
        let blocked = x < middle || (x == middle && i.is_multiple_of(2)) || x >= right;
        assert_eq!(
            after,
            if blocked { EMPTY } else { before },
            "sample {i} at x={x}"
        );
        visible += usize::from(after != EMPTY);
        split += usize::from(x == middle && before != EMPTY && blocked);
    }
    assert!(split > 0);
    visible
}

#[test]
#[ignore = "Supervised opaque wall, narrow opening and independent camera depth"]
fn verify_opaque_occlusion() {
    run(VoxelPath::VertexDirect, |app| {
        let (model, clip) = running_cowboy();
        spawn_actor(app, model, clip, 0.);
        let [cam, other] = [0, 1].map(|order| {
            let id = camera_on(
                app,
                order,
                viewport(16, 8, 320, 180),
                Vec3::Z * 100.,
                UVec2::new(384, 224),
            );
            app.world_mut().entity_mut(id).insert((
                Hdr,
                DebandDither::Disabled,
                Projection::Perspective(PerspectiveProjection {
                    fov: std::f32::consts::FRAC_PI_2,
                    ..default()
                }),
            ));
            id
        });
        app.world_mut()
            .entity_mut(cam)
            .insert(RenderLayers::from_layers(&[0, 1]));
        activate(app, cam);
        activate(app, other);
        let baseline = screenshot(app, cam);
        let clear = winners(app, cam);
        let total = clear.iter().filter(|s| **s != EMPTY).count();
        assert!(total > 0);

        // Only the first camera sees the panels. At 45 units from the camera
        // the 90° vertical field spans 90 units, exactly half a unit per pixel.
        let panel = |app: &mut App, x| {
            let id = scene::panel(app, Vec3::new(x, 0., 55.), Color::srgb(0., 1., 0.), false);
            app.world_mut()
                .entity_mut(id)
                .insert(RenderLayers::layer(1));
            id
        };
        let left = panel(app, 0.);
        let first = (8 * 384 + 16) * 4;
        let solid = scene::ready(app, cam, |p| p[first + 1] > 230);
        assert!(winners(app, cam).iter().all(|s| *s == EMPTY));
        for row in &solid.as_chunks::<{ 384 * 4 }>().0[8..8 + HEIGHT] {
            assert!(
                row.as_chunks::<4>().0[16..16 + WIDTH]
                    .iter()
                    .all(|p| p[..3] == [0, 255, 0])
            );
        }
        assert!(screenshot(app, other) == baseline);
        assert!(winners(app, other).iter().eq(&clear));

        app.world_mut()
            .get_mut::<Transform>(left)
            .unwrap()
            .translation
            .x = -128. + 0.25;
        screenshot(app, cam);
        let half = check_opening(&clear, &winners(app, cam), WIDTH);
        let right = panel(app, 128. + 1.);
        screenshot(app, cam);
        let slit = check_opening(&clear, &winners(app, cam), WIDTH / 2 + 2);
        eprintln!("visible samples: clear={total}, half={half}, slit={slit}");
        assert!(0 < slit && slit < half && half < total);

        app.world_mut().despawn(left);
        app.world_mut().despawn(right);
        assert!(screenshot(app, cam) == baseline);
        assert!(winners(app, cam).iter().eq(&clear));
    });
}
