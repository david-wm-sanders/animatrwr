mod standalone;

use super::*;
use crate::render::test_support::shader::{DECODER, SKIN_CENTRES, SKINNING};
use crate::{
    BillboardBuffers,
    point_pool::{
        PointPool,
        tests::{new_device, point, prepare as upload, read_buffer, upload_points},
    },
    render::{GpuCloudInstance, bindings, skinning},
};
use bevy::{ecs::system::RunSystemOnce, render::settings::RenderResources};
use bevy_rwr_assets::MAX_BONES;

fn init_world(gpu: &RenderResources, masked: bool) -> World {
    let mut world = World::new();
    let path = if masked {
        crate::VoxelPath::GpuIndirect
    } else {
        crate::VoxelPath::ComputeIndirect
    };
    world.insert_resource(crate::VoxelRenderPreferences::new(path, default()));
    world.insert_resource(gpu.0.clone());
    world.insert_resource(gpu.1.clone());
    world.insert_resource(gpu.3.clone());
    let mut cache = PipelineCache::new(gpu.0.clone(), true);
    let assets = Assets::<Shader>::default();
    let decoder = assets.reserve_handle();
    cache.set_shader(
        decoder.id(),
        Shader::from_wesl(
            DECODER,
            "embedded://bevy_animated_pointclouds/shaders/formats/voxel8.wesl",
        ),
    );
    let skinning = assets.reserve_handle();
    cache.set_shader(
        skinning.id(),
        Shader::from_wesl(
            SKINNING,
            "embedded://bevy_animated_pointclouds/shaders/animation/skinning.wesl",
        ),
    );
    let shader = assets.reserve_handle();
    cache.set_shader(
        shader.id(),
        Shader::from_wesl(SKIN_CENTRES, "embedded://bevy_animated_pointclouds/skin_centres.wesl"),
    );
    let pipelines = Pipelines::new(&cache, Some(shader), masked);
    cache.process_queue();
    assert!(
        cache
            .get_compute_pipeline(pipelines.compute.unwrap())
            .is_some()
    );
    world.insert_resource(cache);
    world.insert_resource(pipelines);
    world.init_resource::<SkinningScratch>();
    world.init_resource::<Prepared>();
    world.init_resource::<ExtractedAssets<GpuShaderBuffer>>();
    world
}

fn read_centres(world: &World, gpu: &RenderResources, entity: Entity) -> Vec<Vec4> {
    let scratch = world.resource::<SkinningScratch>();
    let slot = world
        .resource::<instances::CloudInstanceTable>()
        .row(entity)
        .unwrap()
        .0;
    let range = &scratch.ranges[slot as usize];
    let bytes = read_buffer(gpu, scratch.buffer.as_ref().unwrap());
    bytes
        .as_chunks::<16>()
        .0
        .iter()
        .skip(range.start as usize)
        .take(range.len())
        .map(|centre| bytemuck::pod_read_unaligned(centre))
        .collect()
}

fn check_draw_bindings(
    prepared: &Prepared,
    [first, second, photo]: [Entity; 3],
    pair: Pair,
    frozen_pair: Pair,
) {
    let batches = &prepared.batches;
    assert_ne!(
        batches[&pair].compute.as_ref().unwrap().id(),
        batches[&frozen_pair].compute.as_ref().unwrap().id()
    );
    assert_eq!(batches[&pair].draw.id(), batches[&frozen_pair].draw.id());
    for (entity, expected_pair) in [(first, pair), (second, pair), (photo, frozen_pair)] {
        let input = &prepared.inputs[prepared.by_entity[&entity]];
        assert_eq!(input.entity, entity);
        assert_eq!(input.pair, expected_pair);
    }
}

// Simulate an in-place upload with Bevy's extraction signal. The GPU buffer
// identity and therefore the bind group must remain stable.
fn update_pose(world: &mut World, gpu: &RenderResources, live: &Handle<ShaderBuffer>, pose: &Pose) {
    let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
    let buffer = &pages.get(live).unwrap().buffer;
    gpu.1
        .write_buffer(buffer, size_of::<Pose>() as u64, bytemuck::bytes_of(pose));
    world
        .resource_mut::<ExtractedAssets<GpuShaderBuffer>>()
        .added
        .insert(live.id());
    world.run_system_once(run).unwrap();
    world
        .resource_mut::<ExtractedAssets<GpuShaderBuffer>>()
        .added
        .clear();
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn gpu_skinning_tracks_shared_models_frozen_poses_and_in_place_updates() {
    let gpu = new_device();
    let mut world = init_world(&gpu, false);
    let mut pool = PointPool::default();
    let mut assets = Assets::default();
    // Force a non-zero page offset and a second iteration for lane zero.
    let prefix = pool.allocate(&[point(99)], &mut assets).unwrap();
    let mut body = [point(-3); 129];
    body[128].bone_index = 16;
    let points = pool.allocate(&body, &mut assets).unwrap();
    let identity = [Mat4::IDENTITY; MAX_BONES];
    let mut pose = identity;
    pose[16] = Mat4::from_translation(Vec3::Y);
    let live = assets.add(ShaderBuffer::from(vec![identity, pose]));
    let frozen = assets.add(ShaderBuffer::from(vec![identity]));
    let mut pages = RenderAssets::default();
    for id in [points.id(), live.id(), frozen.id()] {
        upload(&gpu, &mut pages, &assets, id);
    }
    let mut table = instances::CloudInstanceTable::default();
    let mut groups = VoxelBindGroups::default();
    let [first, second, photo] = [(&live, 0), (&live, 1), (&frozen, 0)].map(|(poses, slot)| {
        let buffers = BillboardBuffers {
            points: points.clone(),
            poses: poses.clone(),
        };
        groups.request(&buffers, true);
        let entity = world.spawn(buffers).id();
        table.request(
            entity,
            GpuCloudInstance {
                point_offset: points.point_offset(),
                packed_pose_palette_bias: slot | crate::render::FLAG_BONE_COLOR,
                ..default()
            },
        );
        entity
    });
    table.sync(3);
    let layout = gpu
        .0
        .create_bind_group_layout("test voxel storage", &bindings::layout().entries);
    groups.refresh(&pages, &gpu.0, &layout);
    let uploads = upload_points(&pool, &pages, &gpu.1);
    world.insert_resource(pages);
    world.insert_resource(table);
    world.insert_resource(groups);
    world.insert_resource(uploads);
    world.run_system_once(skinning::prepare).unwrap();
    world.run_system_once(run).unwrap();
    let batches = &world.resource::<Prepared>().batches;
    assert_eq!(batches.len(), 2);
    let mut expected = vec![Vec4::new(-3., 0., 0., 1.); 129];
    assert_eq!(read_centres(&world, &gpu, first), expected);
    assert_eq!(read_centres(&world, &gpu, photo), expected);
    expected[128].y = 1.;
    assert_eq!(read_centres(&world, &gpu, second), expected);

    let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
    let buffer = &pages.get(&live).unwrap().buffer;
    let page = pages.get(points.id()).unwrap().buffer.id();
    let pair = (page, Some(buffer.id()));
    let frozen_pair = (pair.0, Some(pages.get(&frozen).unwrap().buffer.id()));
    let group = batches[&pair].compute.as_ref().unwrap().id();
    check_draw_bindings(world.resource(), [first, second, photo], pair, frozen_pair);
    update_pose(&mut world, &gpu, &live, &identity);
    expected[128].y = 0.;
    assert_eq!(read_centres(&world, &gpu, second), expected);
    let batch = &world.resource::<Prepared>().batches[&pair];
    assert_eq!(batch.compute.as_ref().unwrap().id(), group);
    assert_eq!(world.resource::<Prepared>().submissions, 2);
    world.run_system_once(run).unwrap();
    assert_eq!(world.resource::<Prepared>().submissions, 2);

    // Reload into the exact same page and offset. Only the point allocation
    // revision changes. The queued work must read the replacement data.
    let offset = points.point_offset();
    drop(points);
    let mut draws = world.query::<&mut BillboardBuffers>();
    for mut draw in draws.iter_mut(&mut world) {
        draw.points = prefix.clone();
    }
    let replacement = pool.allocate(&[point(7); 129], &mut assets).unwrap();
    assert_eq!(replacement.id(), prefix.id());
    assert_eq!(replacement.point_offset(), offset);
    for mut draw in draws.iter_mut(&mut world) {
        draw.points = replacement.clone();
    }
    world.insert_resource(upload_points(&pool, world.resource(), &gpu.1));
    world.run_system_once(run).unwrap();
    assert_eq!(world.resource::<Prepared>().submissions, 3);
    assert_eq!(
        read_centres(&world, &gpu, first),
        vec![Vec4::new(7., 0., 0., 1.); 129]
    );

    check_pending_pipeline(&mut world);

    // An unavailable source invalidates the entire previous frame.
    world
        .resource_mut::<RenderAssets<GpuShaderBuffer>>()
        .remove(frozen.id());
    world.run_system_once(run).unwrap();
    assert!(world.resource::<Prepared>().batches.is_empty());
    assert!(world.resource::<Prepared>().by_entity.is_empty());
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn masked_jobs_follow_sparse_visibility_and_recycled_slots() {
    use skinning::SkinningMask;
    let gpu = new_device();
    let mut world = init_world(&gpu, true);
    let mut pool = PointPool::default();
    let mut assets = Assets::default();
    let buffers = BillboardBuffers {
        points: pool.allocate(&[point(7)], &mut assets).unwrap(),
        poses: assets.add(ShaderBuffer::from(vec![[Mat4::IDENTITY; MAX_BONES]])),
    };
    let mut pages = RenderAssets::default();
    for id in [buffers.points.id(), buffers.poses.id()] {
        upload(&gpu, &mut pages, &assets, id);
    }
    let mut groups = VoxelBindGroups::default();
    groups.request(&buffers, true);
    let layout = gpu
        .0
        .create_bind_group_layout("masked", &bindings::layout().entries);
    groups.refresh(&pages, &gpu.0, &layout);
    world.insert_resource(upload_points(&pool, &pages, &gpu.1));
    world.insert_resource(pages);
    world.insert_resource(groups);

    // Only slots 0 and 33 have jobs. Neither the job index nor the pose
    // slot can substitute for the character slot in the visibility mask.
    let mut table = instances::CloudInstanceTable::default();
    let mut entities = (0..34)
        .map(|_| world.spawn_empty().id())
        .collect::<Vec<_>>();
    for &entity in &entities {
        table.request(entity, default());
    }
    table.sync(34);
    entities.sort_by_key(|&entity| table.row(entity).unwrap().0);
    let (first, last) = (entities[0], entities[33]);
    for entity in [first, last] {
        world.entity_mut(entity).insert(buffers.clone());
    }
    world.insert_resource(table);
    let mask = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("sparse union"),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        contents: bytemuck::cast_slice(&[0u32, 2]),
    });
    world.insert_resource(SkinningMask {
        buffer: Some(mask.clone()),
        ..default()
    });
    world.run_system_once(skinning::prepare).unwrap();
    world.run_system_once(run).unwrap();
    let expected = [Vec4::new(7., 0., 0., 1.)];
    assert_eq!(read_centres(&world, &gpu, first), [Vec4::ZERO]);
    assert_eq!(read_centres(&world, &gpu, last), expected);
    world.run_system_once(run).unwrap();
    assert_eq!(world.resource::<Prepared>().submissions, 1);

    // A paused camera reveals slot zero without changing the jobs or poses.
    gpu.1
        .write_buffer(&mask, 0, bytemuck::cast_slice(&[1u32, 0]));
    world.resource_mut::<SkinningMask>().changed = true;
    world.run_system_once(run).unwrap();
    assert_eq!(world.resource::<Prepared>().submissions, 2);
    assert_eq!(read_centres(&world, &gpu, first), expected);

    // Same bindings, points and mask, but a new owner for slot zero.
    world.resource_mut::<SkinningMask>().changed = false;
    world.despawn(first);
    entities[0] = world.spawn(buffers).id();
    let mut table = world.resource_mut::<instances::CloudInstanceTable>();
    for &entity in &entities {
        table.request(entity, default());
    }
    table.sync(34);
    assert_eq!(table.row(entities[0]).unwrap().0, 0);
    world.run_system_once(run).unwrap();
    assert_eq!(world.resource::<Prepared>().submissions, 3);
    assert_eq!(read_centres(&world, &gpu, entities[0]), expected);

    world.resource_mut::<SkinningScratch>().limit = 1;
    world.run_system_once(skinning::prepare).unwrap();
    world.run_system_once(run).unwrap();
    assert_eq!(
        world.resource::<Prepared>().issue,
        Some(crate::VoxelRenderIssue::Capacity)
    );
    assert!(world.resource::<Prepared>().batches.is_empty());
}

fn check_pending_pipeline(world: &mut World) {
    let kernel = world.resource_mut::<Pipelines>().compute.take();
    world.run_system_once(run).unwrap();
    let prepared = world.resource::<Prepared>();
    assert!(prepared.batches.is_empty());
    assert!(prepared.by_entity.is_empty());
    assert_eq!(prepared.work, crate::VoxelSkinningWork::None);
    world.resource_mut::<Pipelines>().compute = kernel;
    world.run_system_once(run).unwrap();
    assert_eq!(world.resource::<Prepared>().batches.len(), 2);
}
