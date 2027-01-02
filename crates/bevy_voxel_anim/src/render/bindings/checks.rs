#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_bindings_follow_live_pairs_across_culling_and_device_replacement() {
    use crate::point_pool::{
        PointPool,
        tests::{new_device, point, prepare as upload},
    };
    let mut pool = PointPool::default();
    pool.configure_renderer(16, 16);
    let mut assets = Assets::default();
    let mut allocate = || pool.allocate(&[point(1)], &mut assets).unwrap();
    let [first, next, spill] = [allocate(), allocate(), allocate()];
    assert_eq!(first.id(), next.id());
    assert_ne!(first.id(), spill.id());
    let mut poses = || {
        assets.add(ShaderBuffer::from(vec![
            [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
        ]))
    };
    let live = BillboardBuffers {
        points: first,
        poses: poses(),
    };
    let adjacent = BillboardBuffers {
        points: next,
        ..live.clone()
    };
    let second = BillboardBuffers {
        points: spill,
        ..live.clone()
    };
    let frozen = BillboardBuffers {
        poses: poses(),
        ..live.clone()
    };
    let mut last_device = None;
    for _ in 0..2 {
        let gpu = new_device();
        let layout = gpu
            .0
            .create_bind_group_layout("test voxel storage", &layout().entries);
        let mut groups = VoxelBindGroups::default();
        let mut pages = RenderAssets::default();
        for id in [
            live.points.id(),
            second.points.id(),
            live.poses.id(),
            frozen.poses.id(),
        ] {
            upload(&gpu, &mut pages, &assets, id);
        }
        let frame = |groups: &mut VoxelBindGroups,
                     pages: &RenderAssets<GpuShaderBuffer>,
                     draws: &[&BillboardBuffers],
                     visible| {
            for draw in draws {
                groups.request(draw, visible);
            }
            groups.refresh(pages, &gpu.0, &layout);
        };
        frame(&mut groups, &pages, &[&live], false);
        assert!(groups.is_empty());
        frame(
            &mut groups,
            &pages,
            &[&live, &adjacent, &second, &frozen],
            true,
        );
        assert_eq!((groups.len(), groups.created()), (3, 3));
        let page = pages.get(live.points.id()).unwrap().buffer.id();
        let pose = pages.get(&live.poses).unwrap().buffer.id();
        let id = groups.binding_id(page, pose).unwrap();
        assert_ne!(last_device.replace(id), Some(id));
        // Drop the capture and second page. Keep the original pair while culled.
        frame(&mut groups, &pages, &[&live], false);
        assert_eq!(groups.len(), 1);
        frame(&mut groups, &pages, &[&live], true);
        assert_eq!(groups.binding_id(page, pose), Some(id));
        assert_eq!(groups.created(), 3);
        for source in [live.points.id(), live.poses.id()] {
            let removed = pages.remove(source).unwrap();
            frame(&mut groups, &pages, &[&live], true);
            assert!(groups.is_empty());
            pages.insert(source, removed);
            frame(&mut groups, &pages, &[&live], true);
            assert_eq!(groups.len(), 1);
        }
        frame(&mut groups, &pages, &[], true);
        assert!(groups.is_empty());
    }
}
