//! Run the integrated camera twice. A small device limit exercises every
//! linear kernel across rows, without needing millions of test points.
use super::{
    VoxelPath, activate, resident, run, running_cowboy, screenshot, selected, spawn_actor,
};
use crate::{
    point_pool::tests::read_range_on,
    render::{
        raster::{Views, pipelines::Slot},
        test_support::camera::{camera_on, render_id, viewport},
    },
};
use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::DebandDither,
    prelude::*,
    render::{
        RenderApp,
        renderer::{RenderDevice, RenderQueue},
    },
};

fn capture(app: &mut App, camera: Entity, split: bool) -> [blake3::Hash; 4] {
    let image = screenshot(app, camera);
    assert!(selected(app, camera));
    let world = app.sub_app(RenderApp).world();
    let pass = resident::pass(world, render_id(app, camera));
    let layout = pass.reservation.layout;
    assert_eq!(layout.actors, 35);
    // The 32-group limit also forces the four samples back onto Z.
    let groups = pass.ready.stages.last().unwrap().2;
    assert_eq!(
        groups,
        if split {
            UVec3::new(16, 16, 4)
        } else {
            UVec3::new(64, 16, 1)
        }
    );
    for (grid, count) in [
        (layout.skin_groups, layout.jobs),
        (layout.projection_groups, layout.ranges),
        (layout.bin_groups, layout.points.div_ceil(128)),
    ] {
        assert_eq!(grid.y > 1, split);
        assert_eq!(grid.x * grid.y > count, split);
    }
    let [sources, raw, output] = [Slot::Sources, Slot::Raw, Slot::Output].map(|slot| {
        let buffer = &pass.buffers[&slot];
        read_range_on(
            world.resource::<RenderDevice>(),
            world.resource::<RenderQueue>(),
            buffer,
            0,
            buffer.size(),
        )
    });
    // Source records are indexed by dense rank. Atomic scatter order may vary.
    let ranked: &[[u32; 2]] = bytemuck::cast_slice(&sources);
    let per_actor = layout.points / layout.actors;
    for (rank, source) in (0..layout.points).zip(ranked) {
        assert_eq!(source[0], rank / per_actor);
    }
    let winners: &[[u32; 2]] = bytemuck::cast_slice(&raw);
    assert!(winners.iter().any(|sample| sample[1] > per_actor * 2));
    [sources, raw, output, image].map(|bytes| blake3::hash(&bytes))
}

#[test]
#[ignore = "Supervised one-row and padded multi-row Ultra camera comparison"]
fn verify_split_dispatch() {
    run(VoxelPath::VertexDirect, |app| {
        let (model, clip) = running_cowboy();
        for i in 0_u16..35 {
            let id = spawn_actor(app, model.clone(), clip.clone(), 0.2);
            app.world_mut().flush();
            let mut pending = app
                .world_mut()
                .get_mut::<crate::components::PendingVoxelCharacter>(id)
                .unwrap();
            let x = f32::from(i % 7) * 36. - 108.;
            let y = f32::from(i / 7) * 52. - 104.;
            pending.transform.translation += Vec3::new(x, y, 0.);
        }
        let camera = camera_on(
            app,
            0,
            viewport(0, 0, 256, 256),
            Vec3::Z * 160.,
            UVec2::splat(256),
        );
        app.world_mut().entity_mut(camera).insert((
            Hdr,
            DebandDither::Disabled,
            Projection::Perspective(PerspectiveProjection {
                fov: std::f32::consts::FRAC_PI_2,
                ..default()
            }),
        ));
        activate(app, camera);
        let reference = capture(app, camera, false);
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<Views>()
            .test_group_limit = Some(32);
        assert_eq!(capture(app, camera, true), reference);
        eprintln!("split dispatch matched rank, winner, output and image hashes {reference:?}");
    });
}
