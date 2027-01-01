use super::*;

pub(crate) fn pending_ranges(uploads: &Uploads) -> &[PointAllocation] {
    &uploads.pending
}
use bevy::ecs::system::SystemState;
use bevy::render::{
    render_asset::RenderAsset,
    render_resource::{BufferDescriptor, BufferUsages, MapMode},
    renderer::initialize_renderer,
    settings::{RenderResources, WgpuSettings},
    storage::RenderChangedShaderBuffers,
};
use bevy_rwr_assets::VoxelPosition;

pub(crate) fn point(x: i32) -> VoxelPoint {
    VoxelPoint {
        position: VoxelPosition::new(x, 0, 0).unwrap(),
        color: LinearRgba::WHITE,
        bone_index: 0,
    }
}

#[test]
#[cfg(feature = "static-cloud")]
fn typed_ranges_reuse_offsets_in_records_without_copying() {
    use crate::static_cloud::PositionColour;
    let mut pages = Assets::default();
    let mut packed = PointPool::default();
    let mut wide = Pool::<PositionColour>::default();
    packed.configure_renderer(32, 32);
    wide.configure_renderer(32, 32);
    assert_eq!((packed.limit, wide.limit), (4, 2));
    let compact = packed.allocate(&[point(1)], &mut pages).unwrap();
    let record = PositionColour {
        position: [1.25, -0.5, 0.125],
        colour: u32::MAX,
    };
    let original = Box::new([record]);
    let ptr = original.as_ptr();
    let a = wide.insert(1, &mut pages, || (original, true, 0)).unwrap();
    assert_eq!(ptr, a.0.records.as_ptr());
    let b = wide
        .insert(1, &mut pages, || (Box::new([record]), true, 0))
        .unwrap();
    assert_ne!(compact.id(), a.id());
    assert_eq!(a.id(), b.id());
    assert_eq!(pages.get(b.id()).unwrap().buffer_size(), 32);
    assert_eq!(b.point_offset(), 1);
    let revision = a.revision();
    drop(a);
    let replacement = wide
        .insert(1, &mut pages, || (Box::new([record]), true, 0))
        .unwrap();
    assert_eq!(replacement.point_offset(), 0);
    assert_eq!(replacement.id(), b.id());
    assert!(replacement.revision() > revision);
}

#[test]
#[cfg(feature = "static-cloud")]
#[ignore = "requires a graphics adapter"]
fn gpu_static_page_recovers_both_ranges_in_record_order() {
    use crate::static_cloud::PositionColour;
    let mut assets = Assets::default();
    let mut pool = Pool::default();
    let records = [1.25, -0.125].map(|x| PositionColour {
        position: [x, 0.5, 1.75],
        colour: 0xff12_3456,
    });
    let [first, second] = records.map(|p| {
        pool.insert(1, &mut assets, || (Box::new([p]), true, 0))
            .unwrap()
    });
    assert_eq!(first.id(), second.id());
    for _ in 0..2 {
        let gpu = new_device();
        let mut pages = RenderAssets::default();
        let mut uploads = PageUploads::default();
        prepare(&gpu, &mut pages, &assets, first.id());
        uploads.collect(&pool);
        uploads.write(&pages, &gpu.1);
        assert!(uploads.ready_page(&second, &pages).is_some());
        assert_eq!(
            read(&gpu, pages.get(first.id()).unwrap()),
            bytemuck::cast_slice::<_, u8>(&records)
        );
    }
}

#[test]
fn opacity_is_per_allocation_and_checked_before_quantisation() {
    let mut pool = PointPool::default();
    let mut buffers = Assets::default();
    let solid = pool.allocate(&[point(0)], &mut buffers).unwrap();
    let mut almost = point(1);
    almost.color.alpha = 0.999;
    assert_eq!(
        crate::point_buffer::pack_color([0., 0., 0., almost.color.alpha]) >> 24,
        255
    );
    let mixed = pool
        .allocate(&[point(0), almost, point(2)], &mut buffers)
        .unwrap();
    assert_eq!(solid.id(), mixed.id());
    assert!(solid.opaque());
    assert!(!mixed.opaque());
}

#[test]
fn device_limits_and_failed_allocations() {
    assert_eq!(page_limit::<VoxelPoint8>(80, 47), 5);
    assert_eq!(page_limit::<VoxelPoint8>(47, 80), 5);
    assert_eq!(page_limit::<VoxelPoint8>(0, 80), 0);
    let mut pool = PointPool::default();
    let mut buffers = Assets::default();
    pool.configure_renderer(16, 80);
    assert_eq!(
        pool.allocate(&[], &mut buffers),
        Err(AllocationError::EmptyRange)
    );
    assert_eq!(
        pool.allocate(&[point(0); 3], &mut buffers),
        Err(AllocationError::PointPageLimit {
            requested: 3,
            limit: 2
        })
    );
    assert!(pool.pages.is_empty());
    let a = pool.allocate(&[point(0); 2], &mut buffers).unwrap();
    assert_eq!(buffers.get(a.id()).unwrap().buffer_size(), 16);
    assert_eq!(pool.pages[0].first_fit(u32::MAX, u32::MAX), None);
    pool.revision = u64::MAX;
    assert_eq!(
        pool.allocate(&[point(1)], &mut buffers),
        Err(AllocationError::CounterExhausted)
    );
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
    let retained_page = (*child.points).clone();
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
    assert_eq!(retained_page.id(), d.id());
    uploads.collect(&pool);
    uploads.collect(&pool);
    assert_eq!(uploads.pending, [d, b, c]);
}

pub(crate) fn new_device() -> RenderResources {
    let settings = WgpuSettings::default();
    eprintln!(
        "Configured DX12 compiler: {:?}",
        settings.dx12_shader_compiler
    );
    bevy::tasks::block_on(initialize_renderer(
        settings.backends.unwrap(),
        None,
        &settings,
    ))
}

pub(crate) fn upload_points(
    pool: &PointPool,
    pages: &RenderAssets<GpuShaderBuffer>,
    queue: &RenderQueue,
) -> Uploads {
    let mut uploads = Uploads::default();
    uploads.collect(pool);
    uploads.write(pages, queue);
    uploads
}

pub(crate) fn prepare(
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
    read_buffer(gpu, &page.buffer)
}

pub(crate) fn read_buffer(
    gpu: &RenderResources,
    buffer: &bevy::render::render_resource::Buffer,
) -> Vec<u8> {
    read_range(gpu, buffer, 0, buffer.size())
}

pub(crate) fn read_range(
    gpu: &RenderResources,
    buffer: &bevy::render::render_resource::Buffer,
    offset: u64,
    size: u64,
) -> Vec<u8> {
    read_range_on(&gpu.0, &gpu.1, buffer, offset, size)
}

pub(crate) fn read_range_on(
    device: &bevy::render::renderer::RenderDevice,
    queue: &RenderQueue,
    buffer: &bevy::render::render_resource::Buffer,
    offset: u64,
    size: u64,
) -> Vec<u8> {
    let staging = device.create_buffer(&BufferDescriptor {
        label: Some("storage buffer readback"),
        size,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(buffer, offset, &staging, 0, size);
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    slice.map_async(MapMode::Read, |result| result.unwrap());
    device.poll(gpu_benchmark::readback_wait()).unwrap();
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
    assert!(uploads.ready_page(&first, &pages).is_none());
    prepare(&gpu, &mut pages, &buffers, id);
    uploads.write(&pages, &gpu.1);
    assert!(uploads.ready_page(&first, &pages).is_some());
    assert!(
        uploads
            .ready_page(&first, &RenderAssets::default())
            .is_none()
    );
    let initial = read(&gpu, pages.get(id).unwrap());
    assert_eq!(initial, bytemuck::cast_slice::<_, u8>(&first.0.records));
    let second = pool.allocate(&[point(3), point(4)], &mut buffers).unwrap();
    assert_eq!(id, second.id());
    assert!(uploads.ready_page(&second, &pages).is_none());
    uploads.collect(&pool);
    assert_eq!(uploads.pending, std::slice::from_ref(&second));
    uploads.write(&pages, &gpu.1);
    assert_eq!(uploads.pending.len(), 1); // Waiting for resize.
    assert!(uploads.ready_page(&first, &pages).is_some());
    assert!(uploads.ready_page(&second, &pages).is_none());
    prepare(&gpu, &mut pages, &buffers, id);
    uploads.write(&pages, &gpu.1);
    uploads.collect(&pool);
    assert_eq!(uploads.pending, []);
    assert!(uploads.ready_page(&second, &pages).is_some());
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
    assert!(uploads.ready_page(&third, &pages).is_none());
    uploads.collect(&pool);
    assert_eq!(uploads.pending, std::slice::from_ref(&third));
    assert!(uploads.ready_page(&third, &pages).is_none());
    assert!(uploads.ready_page(&second, &pages).is_some());
    uploads.write(&pages, &gpu.1);
    assert!(uploads.ready_page(&third, &pages).is_some());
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
