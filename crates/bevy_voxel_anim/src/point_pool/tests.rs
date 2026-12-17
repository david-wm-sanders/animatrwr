use super::*;
use bevy::ecs::system::SystemState;
use bevy::render::{
    render_asset::RenderAsset,
    render_resource::{BufferDescriptor, BufferUsages, MapMode, PollType},
    renderer::initialize_renderer,
    settings::{RenderResources, WgpuSettings},
    storage::RenderChangedShaderBuffers,
};
use bevy_rwr_assets::VoxelPosition;

fn point(x: i32) -> VoxelPoint {
    VoxelPoint {
        position: VoxelPosition::new(x, 0, 0).unwrap(),
        color: LinearRgba::WHITE,
        bone_index: 0,
    }
}

#[test]
fn device_limits_and_failed_allocations() {
    assert_eq!(page_limit(80, 47), 5);
    assert_eq!(page_limit(47, 80), 5);
    assert_eq!(page_limit(0, 80), 0);
    let mut pool = PointPool::default();
    let mut buffers = Assets::default();
    pool.configure_renderer(16, 80);
    assert!(pool.allocate(&[], &mut buffers).is_err());
    assert!(pool.allocate(&[point(0); 3], &mut buffers).is_err());
    assert!(pool.pages.is_empty());
    let a = pool.allocate(&[point(0); 2], &mut buffers).unwrap();
    assert_eq!(buffers.get(a.id()).unwrap().buffer_size(), 16);
    assert_eq!(pool.pages[0].first_fit(u32::MAX, u32::MAX), None);
    pool.revision = u64::MAX;
    assert!(pool.allocate(&[point(1)], &mut buffers).is_err());
    assert_eq!(buffers.len(), 1);
}

#[test]
fn holes_coalesce_without_moving_live_ranges() {
    let mut pool = PointPool {
        limit: 8,
        ..default()
    };
    let mut buffers = Assets::default();
    let mut allocate = |points: &[VoxelPoint]| pool.allocate(points, &mut buffers).unwrap();
    let first = allocate(&[point(1); 2]);
    let middle = allocate(&[point(2); 2]);
    let third = allocate(&[point(3); 2]);
    let tail = allocate(&[point(4); 2]);
    assert_eq!(first.id(), tail.id());
    assert_eq!(tail.point_offset(), 6);
    drop(first);
    drop(third);
    let spill = allocate(&[point(5); 3]);
    assert_ne!(tail.id(), spill.id());
    drop(middle);
    let joined = allocate(&[point(6); 6]);
    assert_eq!(joined.id(), tail.id());
    assert_eq!(joined.point_offset(), 0);
    assert_eq!(tail.point_offset(), 6);
    assert_eq!(pool.pages.len(), 2);
}

#[test]
fn material_sharing_depends_only_on_page_and_pose_buffer() {
    let mut pool = PointPool {
        limit: 2,
        ..default()
    };
    let mut buffers = Assets::default();
    let mut materials = Assets::default();
    let poses = buffers.add(ShaderBuffer::default());
    let mut draw = crate::BillboardBuffers {
        points: pool.allocate(&[point(1)], &mut buffers).unwrap(),
        poses: poses.clone(),
    };
    let first = draw.acquire_material(&mut materials);
    let original = draw.points.clone();
    draw.points = pool.allocate(&[point(2)], &mut buffers).unwrap();
    assert_ne!(draw.points.point_offset(), original.point_offset());
    assert_eq!(draw.acquire_material(&mut materials), first);
    let other = pool.allocate(&[point(3)], &mut buffers).unwrap();
    assert_ne!(other.id(), original.id());
    draw.points = other;
    let second = draw.acquire_material(&mut materials);
    assert_ne!(second, first);
    assert_eq!(draw.acquire_material(&mut materials), second);
    draw.points = original;
    draw.poses = buffers.add(ShaderBuffer::default());
    let frozen = draw.acquire_material(&mut materials);
    assert_ne!(frozen, first);
    assert_ne!(frozen, second);
    draw.poses = poses;
    assert_eq!(draw.acquire_material(&mut materials), first);
    assert_eq!(materials.len(), 3);
}

#[test]
fn queued_upload_and_capture_pin_a_range_until_the_last_owner_drops() {
    let mut pool = PointPool::default();
    let mut buffers = Assets::default();
    let mut uploads = Uploads::default();
    let a = pool.allocate(&[point(1)], &mut buffers).unwrap();
    let old = Arc::downgrade(&a.0);
    let child = crate::BillboardBuffers {
        points: a.clone(),
        poses: default(),
    };
    let retained_material = child.material();
    let snapshot = child.points.clone();
    drop(child);
    uploads.collect(&pool);
    drop(a);
    let b = pool.allocate(&[point(2)], &mut buffers).unwrap();
    assert_eq!(b.point_offset(), 1);
    uploads.pending.clear();
    let c = pool.allocate(&[point(3)], &mut buffers).unwrap();
    assert_eq!(c.point_offset(), 2);
    drop(snapshot);
    let d = pool.allocate(&[point(4)], &mut buffers).unwrap();
    assert_eq!(d.point_offset(), 0);
    assert_eq!(d.id(), c.id());
    assert!(old.upgrade().is_none());
    assert_eq!(retained_material.points.id(), d.id());
    uploads.collect(&pool);
    uploads.collect(&pool);
    assert_eq!(uploads.pending, [d, b, c]);
}

fn new_device() -> RenderResources {
    let settings = WgpuSettings::default();
    bevy::tasks::block_on(initialize_renderer(
        settings.backends.unwrap(),
        None,
        &settings,
    ))
}

fn prepare(
    gpu: &RenderResources,
    pages: &mut RenderAssets<GpuShaderBuffer>,
    buffers: &Assets<ShaderBuffer>,
    id: AssetId<ShaderBuffer>,
) {
    let mut world = World::new();
    world.insert_resource(gpu.0.clone());
    world.insert_resource(gpu.1.clone());
    world.init_resource::<RenderChangedShaderBuffers>();
    let mut state = SystemState::<<GpuShaderBuffer as RenderAsset>::Param>::new(&mut world);
    let mut params = state.get_mut(&mut world).unwrap();
    let prepared = GpuShaderBuffer::prepare_asset(
        buffers.get(id).unwrap().clone(),
        id,
        &mut params,
        pages.get(id),
    )
    .unwrap();
    assert!(
        world
            .resource::<RenderChangedShaderBuffers>()
            .0
            .contains(&id)
    );
    pages.insert(id, prepared);
}

fn read(gpu: &RenderResources, page: &GpuShaderBuffer) -> Vec<u8> {
    let size = page.buffer.size();
    let staging = gpu.0.create_buffer(&BufferDescriptor {
        label: Some("point page readback"),
        size,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.0.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(&page.buffer, 0, &staging, 0, size);
    gpu.1.submit([encoder.finish()]);
    let slice = staging.slice(..);
    slice.map_async(MapMode::Read, |result| result.unwrap());
    gpu.0.poll(PollType::wait_indefinitely()).unwrap();
    slice.get_mapped_range().unwrap().to_vec()
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_growth_reuse_and_device_recreation() {
    let mut pool = PointPool::default();
    let mut buffers = Assets::default();
    let mut pages = RenderAssets::default();
    let mut uploads = Uploads::default();
    let gpu = new_device();
    let limits = gpu.0.limits();
    pool.configure_renderer(
        limits.max_buffer_size,
        limits.max_storage_buffer_binding_size,
    );
    let first = pool.allocate(&[point(1), point(2)], &mut buffers).unwrap();
    let id = first.id();
    uploads.collect(&pool);
    assert!(!uploads.ready(&first, &pages));
    prepare(&gpu, &mut pages, &buffers, id);
    uploads.write(&pages, &gpu.1);
    assert!(uploads.ready(&first, &pages));
    assert!(!uploads.ready(&first, &RenderAssets::default()));
    let initial = read(&gpu, pages.get(id).unwrap());
    assert_eq!(initial, bytemuck::cast_slice::<_, u8>(&first.0.records));
    let second = pool.allocate(&[point(3), point(4)], &mut buffers).unwrap();
    assert_eq!(id, second.id());
    assert!(!uploads.ready(&second, &pages));
    uploads.collect(&pool);
    assert_eq!(uploads.pending, std::slice::from_ref(&second));
    uploads.write(&pages, &gpu.1);
    assert_eq!(uploads.pending.len(), 1); // Waiting for resize.
    assert!(uploads.ready(&first, &pages));
    assert!(!uploads.ready(&second, &pages));
    prepare(&gpu, &mut pages, &buffers, id);
    uploads.write(&pages, &gpu.1);
    uploads.collect(&pool);
    assert!(uploads.pending.is_empty());
    assert!(uploads.ready(&second, &pages));
    let grown = read(&gpu, pages.get(id).unwrap());
    assert_eq!(grown.len(), 32);
    assert_eq!(&grown[..16], initial);
    assert_eq!(
        &grown[16..],
        bytemuck::cast_slice::<_, u8>(&second.0.records)
    );

    drop(first);
    let third = pool.allocate(&[point(5), point(6)], &mut buffers).unwrap();
    assert_eq!(third.point_offset(), 0);
    assert!(!uploads.ready(&third, &pages));
    uploads.collect(&pool);
    assert_eq!(uploads.pending, std::slice::from_ref(&third));
    assert!(!uploads.ready(&third, &pages));
    assert!(uploads.ready(&second, &pages));
    uploads.write(&pages, &gpu.1);
    assert!(uploads.ready(&third, &pages));
    let replaced = read(&gpu, pages.get(id).unwrap());
    assert_eq!(
        &replaced[..16],
        bytemuck::cast_slice::<_, u8>(&third.0.records)
    );
    assert_eq!(&replaced[16..], &grown[16..]);

    // Discard all render-world state, keep only main-world leases and descriptors.
    drop((gpu, pages, uploads));
    let gpu = new_device();
    let mut pages = RenderAssets::default();
    let mut uploads = Uploads::default();
    prepare(&gpu, &mut pages, &buffers, id);
    uploads.collect(&pool);
    assert_eq!(uploads.pending.len(), 2);
    uploads.write(&pages, &gpu.1);
    assert_eq!(read(&gpu, pages.get(id).unwrap()), replaced);
}
