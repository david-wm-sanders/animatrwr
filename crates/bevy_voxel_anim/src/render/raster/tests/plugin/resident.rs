//! Test the actual point and pose pages bound to the camera, including
//! a frozen draw whose original actor no longer exists.
use super::{
    VoxelPath, VoxelRasterCamera, VoxelRenderStatus,
    lifetime::{capture, host, settled},
    running_cowboy, screenshot, spawn_actor, update_until,
};
use crate::{
    BillboardBuffers, BoneColorOverride, VoxelDraws,
    components::{AnimationPlayer, SkeletonData},
    point_buffer::VoxelPoint8,
    point_pool::tests::read_range_on,
    render::{
        raster::{Views, pass::CameraPass, pipelines::Slot},
        test_support::{
            camera::{Shot, render_id},
            scene::child,
        },
    },
};
use bevy::{
    camera::visibility::RenderLayers,
    ecs::system::RunSystemOnce,
    mesh::MeshTag,
    prelude::*,
    render::{
        RenderApp,
        render_asset::RenderAssets,
        renderer::{RenderAdapterInfo, RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
    },
};
use gpu_benchmark::supervision;

pub(super) fn pass(world: &World, id: Entity) -> &CameraPass {
    let layers = world.resource::<Views>().active(id).unwrap();
    let [pass] = layers.passes.as_slice() else {
        panic!("expected one opaque pass")
    };
    pass
}

pub(super) fn check_samples(app: &App, shot: &Shot, points: &[VoxelPoint8], images: [&[u8]; 4]) {
    let world = app.sub_app(RenderApp).world();
    let pass = pass(world, render_id(app, shot.cam));
    let backend = world.resource::<RenderAdapterInfo>().backend;
    shot.check_samples(images, points, backend, |offset, bytes| {
        [Slot::Raw, Slot::Output].map(|slot| {
            read_range_on(
                world.resource::<RenderDevice>(),
                world.resource::<RenderQueue>(),
                &pass.buffers[&slot],
                offset,
                bytes,
            )
        })
    });
}

fn resident(app: &mut App, cam: Entity, draw: Entity) -> Vec<u8> {
    let pixels = capture(app, cam);
    let world = app.sub_app(RenderApp).world();
    let pass = pass(world, render_id(app, cam));
    let inputs = app.world().get::<BillboardBuffers>(draw).unwrap();
    let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
    assert_eq!(
        pass.buffers[&Slot::Points].id(),
        pages.get(inputs.points.id()).unwrap().buffer.id()
    );
    assert_eq!(
        pass.buffers[&Slot::Poses].id(),
        pages.get(&inputs.poses).unwrap().buffer.id()
    );
    let offset = inputs.points.point_offset();
    let count = inputs.points.point_count();
    let pose = app.world().get::<MeshTag>(draw).unwrap().value;
    // Check the first dispatched skinning job, not just the CPU metadata.
    let bytes = read_range_on(
        world.resource::<RenderDevice>(),
        world.resource::<RenderQueue>(),
        &pass.buffers[&Slot::Jobs],
        0,
        16,
    );
    let job: [u32; 4] = bytemuck::pod_read_unaligned(&bytes);
    assert_eq!(
        job,
        [
            offset,
            0,
            pass.reservation
                .layout
                .points
                .min(crate::render::raster::layout::CHUNK),
            pose
        ]
    );
    assert_eq!(pass.reservation.layout.points as usize, count);
    eprintln!(
        "resident_image,{offset},{pose},{count},{}",
        blake3::hash(&pixels)
    );
    pixels
}

#[test]
#[ignore = "Supervised live and frozen vanilla characters on separate pose pages"]
fn verify_resident_inputs() {
    let mut app = host(VoxelPath::VertexDirect);
    app.insert_resource(ClearColor(Color::BLACK));
    supervision::admit(&mut app, "cowboy").unwrap();
    let (model, clip) = running_cowboy();
    let first = spawn_actor(&mut app, model, clip.clone(), 0.);
    let cam = Shot::new(&mut app).cam;
    update_until(&mut app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .is_some_and(|r| r.submitted() == 1)
    });
    let hardware = screenshot(&mut app, cam);
    let original = child(&app, first);
    app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
    let baseline = resident(&mut app, cam, original);
    assert!(baseline != hardware);

    supervision::admit(&mut app, "panda").unwrap();
    app.world_mut()
        .entity_mut(original)
        .insert(RenderLayers::layer(1));
    let root = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap());
    let xml = std::fs::read_to_string(root.join("media/packages/vanilla/models/costume_panda.xml"))
        .unwrap();
    let second = spawn_actor(
        &mut app,
        bevy_rwr_assets::parse_voxel_model(&xml).unwrap(),
        clip,
        0.2,
    );
    update_until(&mut app, |a| {
        a.world().get::<SkeletonData>(second).is_some()
    });
    let draw = child(&app, second);
    let other = resident(&mut app, cam, draw);
    assert!(other != baseline);
    assert!(
        app.world()
            .get::<BillboardBuffers>(draw)
            .unwrap()
            .points
            .point_offset()
            > 0
    );
    assert!(app.world().get::<MeshTag>(draw).unwrap().value > 0);

    supervision::admit(&mut app, "frozen").unwrap();
    let snap = app
        .world_mut()
        .run_system_once(move |draws: VoxelDraws, roots: Query<&Children>| {
            draws.snapshot(roots.get(second).unwrap()).unwrap()
        })
        .unwrap();
    let frozen = snap.spawn_frozen(&mut app.world_mut().commands(), RenderLayers::layer(2));
    app.world_mut()
        .get_mut::<AnimationPlayer>(second)
        .unwrap()
        .time = 0.05;
    let moved = resident(&mut app, cam, draw);
    assert!(moved != other);
    app.world_mut()
        .entity_mut(draw)
        .insert(BoneColorOverride(true));
    assert!(resident(&mut app, cam, draw) != moved);
    app.world_mut()
        .entity_mut(draw)
        .remove::<BoneColorOverride>();
    assert!(resident(&mut app, cam, draw) == moved);
    app.world_mut()
        .entity_mut(cam)
        .insert(RenderLayers::layer(2));
    assert!(resident(&mut app, cam, frozen) == other);
    app.world_mut().despawn(second);
    assert!(resident(&mut app, cam, frozen) == other);
    app.world_mut().despawn(frozen);
    app.world_mut()
        .entity_mut(cam)
        .insert(RenderLayers::layer(1));
    assert!(resident(&mut app, cam, original) == baseline);
    app.world_mut()
        .entity_mut(cam)
        .remove::<VoxelRasterCamera>();
    assert!(screenshot(&mut app, cam) == hardware);
    app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
    assert!(resident(&mut app, cam, original) == baseline);
    settled(&mut app, 1);
}
