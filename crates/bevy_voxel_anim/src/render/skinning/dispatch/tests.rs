use super::*;
use crate::{
    point_pool::{
        PointPool,
        tests::{new_device, point, prepare as upload, read_buffer, upload_points},
    },
    render::{Character, bindings, skinning},
};
use bevy::{ecs::system::RunSystemOnce, render::settings::RenderResources};
use bevy_rwr_assets::MAX_BONES;

#[test]
fn multi_draw_requires_execution_and_enabled_first_instance_but_not_gpu_counts() {
    use MultiDrawSupport::{DirectOnly, MayEmulate, Native};

    let execution = DownlevelFlags::INDIRECT_EXECUTION;
    let first = WgpuFeatures::INDIRECT_FIRST_INSTANCE;
    let count = WgpuFeatures::MULTI_DRAW_INDIRECT_COUNT;
    let detect = MultiDrawSupport::detect;
    assert_eq!(detect(DownlevelFlags::empty(), first | count), DirectOnly);
    assert_eq!(detect(execution, count), DirectOnly);
    assert_eq!(detect(execution, first), MayEmulate);
    assert_eq!(detect(execution, first | count), Native);
    for support in [DirectOnly, MayEmulate, Native] {
        assert_eq!(support.for_view(false), support);
        assert_eq!(support.for_view(true), DirectOnly);
    }
}

fn init_world(gpu: &RenderResources) -> World {
    let mut world = World::new();
    world.insert_resource(gpu.0.clone());
    world.insert_resource(gpu.1.clone());
    world.insert_resource(gpu.3.clone());
    let mut cache = PipelineCache::new(gpu.0.clone(), true);
    let shader = Handle::default();
    cache.set_shader(
        shader.id(),
        Shader::from_wesl(
            include_str!("../../../skin_centres.wesl"),
            "embedded://bevy_voxel_anim/skin_centres.wesl",
        ),
    );
    let flags = gpu.3.get_downlevel_capabilities().flags;
    let multi_draw = MultiDrawSupport::detect(flags, gpu.0.features());
    let pipelines = Pipelines::new(&cache, Some(shader), multi_draw);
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
        .resource::<characters::CharacterTable>()
        .row(entity)
        .unwrap()
        .0;
    let range = &scratch.ranges[slot as usize];
    let bytes = read_buffer(gpu, scratch.buffer.as_ref().unwrap());
    bytes
        .chunks_exact(16)
        .skip(range.start as usize)
        .take(range.len())
        .map(bytemuck::pod_read_unaligned)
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
        batches[&pair].compute.id(),
        batches[&frozen_pair].compute.id()
    );
    assert_eq!(batches[&pair].draw.id(), batches[&frozen_pair].draw.id());
    if !cfg!(feature = "experimental-multi-draw") {
        assert!(prepared.by_entity.is_empty());
        return;
    }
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
    let mut world = init_world(&gpu);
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
    let mut table = characters::CharacterTable::default();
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
            Character {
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
    let pair = (pages.get(points.id()).unwrap().buffer.id(), buffer.id());
    let frozen_pair = (pair.0, pages.get(&frozen).unwrap().buffer.id());
    let group = batches[&pair].compute.id();
    check_draw_bindings(world.resource(), [first, second, photo], pair, frozen_pair);
    update_pose(&mut world, &gpu, &live, &identity);
    expected[128].y = 0.;
    assert_eq!(read_centres(&world, &gpu, second), expected);
    assert_eq!(
        world.resource::<Prepared>().batches[&pair].compute.id(),
        group
    );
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

    // An unavailable source invalidates the entire previous frame.
    world
        .resource_mut::<RenderAssets<GpuShaderBuffer>>()
        .remove(frozen.id());
    world.run_system_once(run).unwrap();
    assert!(world.resource::<Prepared>().batches.is_empty());
    assert!(world.resource::<Prepared>().by_entity.is_empty());
}
