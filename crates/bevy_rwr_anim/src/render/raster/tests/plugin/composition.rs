//! Verify the depth left for later Bevy passes, including outline-only samples.
use super::{
    VoxelPath, activate, lifetime::report, resident, run, running_cowboy, scene, screenshot,
    spawn_actor,
};
use crate::{
    VoxelCameraFade, VoxelCameraFadeRange,
    components::AnimationPlayer,
    point_pool::tests::read_range_on,
    render::{
        raster::pipelines::Slot,
        test_support::camera::{camera_on, render_id, viewport},
    },
};
use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::DebandDither,
    prelude::*,
    render::{
        RenderApp,
        render_resource::{BindGroupEntries, BindGroupLayout, BufferDescriptor, BufferUsages},
        renderer::{RenderDevice, RenderQueue},
        view::ViewDepthStencilTexture,
    },
};

const SIZE: UVec2 = UVec2::new(384, 224);

fn check_depth(app: &App, cam: Entity, faded: bool) {
    let status = report(app, cam).unwrap();
    assert!(status.matches_request() && status.composed == 1);
    assert_eq!(status.partial, usize::from(faded));
    let world = app.sub_app(RenderApp).world();
    let id = render_id(app, cam);
    let pass = resident::pass(world, id);
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();

    // Run the same snapshot kernel after presentation into independent storage.
    // The original snapshot is the depth that the voxel pass received.
    let (snapshot, _, groups) = pass
        .ready
        .stages
        .iter()
        .find(|(_, bindings, _)| bindings.iter().any(|&(_, slot, _)| slot == Slot::Depth))
        .unwrap();
    let depth = world.get::<ViewDepthStencilTexture>(id).unwrap();
    let after = device.create_buffer(&BufferDescriptor {
        label: Some("Depth after Standard presentation"),
        size: pass.buffers[&Slot::Scene].size(),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(
        "Read final depth",
        &BindGroupLayout::from(snapshot.get_bind_group_layout(0)),
        &BindGroupEntries::sequential((
            pass.buffers[&Slot::Rect].as_entire_binding(),
            &depth.attachment.texture.default_view,
            after.as_entire_binding(),
        )),
    );
    let mut encoder = device.create_command_encoder(&default());
    {
        let mut compute = encoder.begin_compute_pass(&default());
        compute.set_pipeline(snapshot);
        compute.set_bind_group(0, &*group, &[]);
        compute.dispatch_workgroups(groups.x, groups.y, groups.z);
    }
    queue.submit([encoder.finish()]);

    let [before, actual, raw, output] = [
        &pass.buffers[&Slot::Scene],
        &after,
        &pass.buffers[&Slot::Raw],
        &pass.buffers[&Slot::Output],
    ]
    .map(|buffer| read_range_on(device, queue, buffer, 0, buffer.size()));
    let before: &[u32] = bytemuck::cast_slice(&before);
    let actual: &[u32] = bytemuck::cast_slice(&actual);
    let raw: &[[u32; 2]] = bytemuck::cast_slice(&raw);
    let output: &[[u32; 2]] = bytemuck::cast_slice(&output);
    let width = SIZE.x as usize;
    let mut body = 0;
    let mut exterior = 0;
    for (i, &z) in actual.iter().enumerate() {
        let x = i / 4 % width;
        let y = i / 4 / width;
        let tile = y / 8 * (width / 8) + x / 8;
        let address = (tile * 64 + y % 8 * 8 + x % 8) * 4 + i % 4;
        let [winner, colour] = output[address];
        if colour != 0 {
            assert!(winner >= before[i]);
            if raw[address][1] == 0 {
                exterior += 1;
            } else {
                body += 1;
            }
        }
        let expected = if faded || colour == 0 {
            before[i]
        } else {
            winner
        };
        assert_eq!(z, expected, "depth at ({x}, {y}), sample {}", i % 4);
    }
    eprintln!("depth,faded={faded},body={body},exterior={exterior}");
    assert!(body > 500 && exterior > 0);
}

#[test]
#[ignore = "Supervised HDR scene depth, moving glass and private fade"]
fn verify_scene_composition() {
    run(VoxelPath::ComputeDirect, |app| {
        let (model, clip) = running_cowboy();
        let actor = spawn_actor(app, model, clip, 0.);
        let cam = camera_on(app, 0, viewport(0, 0, SIZE.x, SIZE.y), Vec3::Z * 100., SIZE);
        app.world_mut()
            .entity_mut(cam)
            .insert((Hdr, DebandDither::Disabled));
        scene::skybox(app, cam);
        activate(app, cam);
        let sky = scene::ready(app, cam, |p| p[2] > 0);
        check_depth(app, cam, false);

        scene::panel(app, Vec3::NEG_Z * 42., Color::srgb(0., 1., 0.), false);
        let solid = scene::ready(app, cam, |p| p[1] > 230);
        assert!(sky != solid);
        let glass = scene::panel(app, Vec3::NEG_Z * 30., Color::srgba(0., 0., 1., 0.5), true);
        let rear = scene::ready(app, cam, |p| p[2] > 100 && p[1] < 220);
        check_depth(app, cam, false);
        app.world_mut()
            .get_mut::<Transform>(glass)
            .unwrap()
            .translation
            .z = 40.;
        let front = screenshot(app, cam);
        assert!(front != rear);
        check_depth(app, cam, false);
        app.world_mut()
            .get_mut::<Transform>(glass)
            .unwrap()
            .translation
            .z = -30.;
        assert!(screenshot(app, cam) == rear);
        app.world_mut().despawn(glass);

        // Keep the framing and the rear mesh fixed while changing only opacity.
        app.world_mut().entity_mut(cam).insert((
            VoxelCameraFade,
            VoxelCameraFadeRange::new(80., 120.).unwrap(),
        ));
        let half = screenshot(app, cam);
        assert!(half != solid);
        check_depth(app, cam, true);
        app.world_mut()
            .get_mut::<AnimationPlayer>(actor)
            .unwrap()
            .time = 0.2;
        assert!(screenshot(app, cam) != half);
        check_depth(app, cam, true);
        app.world_mut().entity_mut(cam).remove::<VoxelCameraFade>();
        app.world_mut()
            .get_mut::<AnimationPlayer>(actor)
            .unwrap()
            .time = 0.;
        assert!(screenshot(app, cam) == solid);
        check_depth(app, cam, false);
    });
}
