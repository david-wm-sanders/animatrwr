//! CPU-only admission checks. No buffers or textures are allocated here.
use super::*;

fn layers(size: UVec2, count: usize) -> Layout {
    let rect = URect::from_corners(UVec2::ZERO, size);
    pack(std::iter::repeat_n(rect, count), size, u64::MAX).unwrap()
}

#[test]
fn full_scan_still_needs_every_rectangle_and_one_job() {
    let layout = layers(UVec2::new(33, 1), 3);
    let mut limits = WgpuLimits {
        max_texture_dimension_2d: 33,
        max_compute_workgroups_per_dimension: 5,
        max_storage_buffer_binding_size: 96,
        max_buffer_size: 96,
        ..default()
    };
    assert!(layout.fits(&limits));
    limits.max_compute_workgroups_per_dimension = 4;
    assert!(!layout.fits(&limits));
    limits.max_compute_workgroups_per_dimension = 5;
    limits.max_texture_dimension_2d = 32;
    assert!(!layout.fits(&limits));
    limits.max_texture_dimension_2d = 33;
    limits.max_storage_buffer_binding_size = 95;
    assert!(!layout.fits(&limits));
    limits.max_storage_buffer_binding_size = 96;
    limits.max_buffer_size = 95;
    assert!(!layout.fits(&limits));

    let single = layers(UVec2::ONE, 1);
    limits.max_buffer_size = 64;
    assert!(single.fits(&limits));
    limits.max_buffer_size = 63;
    assert!(!single.fits(&limits));
}

#[test]
fn sort_links_and_compositor_indices_stay_in_u32() {
    // The final addressable multiple of four leaves END free for the sort.
    let size = UVec2::splat(32_768);
    let rows = URect::new(0, 0, size.x, size.y - 1);
    let tail = URect::new(0, 0, size.x - 1, 1);
    let extra = URect::new(0, 0, 1, 1);
    let layout = pack([rows, tail].into_iter(), size, u64::MAX).unwrap();
    assert_eq!(layout.bytes / 16, u64::from(u32::MAX - 3));
    assert!(pack([rows, tail, extra].into_iter(), size, u64::MAX).is_none());

    let limits = WgpuLimits {
        max_buffer_size: u64::MAX,
        max_storage_buffer_binding_size: u64::MAX,
        ..default()
    };
    let half = UVec2::new(size.x, size.y / 2);
    assert!(OutputLayout::Packed.bytes(half, &limits).is_some());
    assert_eq!(OutputLayout::Padded.bytes(half, &limits), None);
    assert_eq!(OutputLayout::Packed.bytes(size, &limits), None);
}

#[test]
fn undersized_pool_falls_back_without_losing_a_layer() {
    // Five 1px layers fit a 320-byte dense binding. The sparse minimum
    // cannot fit, so this must remain a complete, ordered dense scan.
    let mut layout = layers(UVec2::ONE, 5);
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 4);
    let mut limits = WgpuLimits {
        max_storage_buffer_binding_size: 320,
        ..default()
    };
    assert_eq!(view.plan(&mut layout, &limits, false), Some(Storage::Dense));
    assert_eq!(
        layout.words.iter().map(|r| r[6]).collect::<Vec<_>>(),
        [0, 4, 8, 12, 16]
    );
    limits.max_storage_buffer_binding_size = 319;
    assert_eq!(view.plan(&mut layout, &limits, false), None);
}

#[test]
fn unavailable_tile_dispatch_uses_dense_storage() {
    let mut layout = layers(UVec2::new(17, 8), 2);
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 4);
    let mut limits = WgpuLimits {
        max_compute_workgroups_per_dimension: 5,
        max_compute_workgroup_size_z: 4,
        ..default()
    };
    assert!(matches!(
        view.plan(&mut layout, &limits, false),
        Some(Storage::Tiled(_))
    ));
    limits.max_compute_workgroup_size_z = 3;
    assert_eq!(view.plan(&mut layout, &limits, false), Some(Storage::Dense));
    limits.max_compute_workgroup_size_z = 4;
    limits.max_compute_workgroups_per_dimension = 4;
    assert!(layout.fits(&limits));
    assert_eq!(view.plan(&mut layout, &limits, false), Some(Storage::Dense));
}

#[test]
fn resize_rechecks_output_and_dense_retry_at_the_same_pose() {
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 8);
    let mut limits = WgpuLimits::default();
    let mut odd = layers(UVec2::new(513, 387), 2);
    let mut hd = layers(UVec2::new(1920, 1080), 1);
    let mut overlap = layers(hd.size, 2);
    for layout in [&mut odd, &mut hd, &mut overlap] {
        assert!(matches!(
            view.plan(layout, &limits, false),
            Some(Storage::Tiled(_))
        ));
    }
    assert_eq!(view.plan(&mut odd, &limits, true), Some(Storage::Dense));
    assert_eq!(view.plan(&mut hd, &limits, true), Some(Storage::Dense));
    // Two HD layers now fit, provided the device can bind the entire retry.
    limits.max_storage_buffer_binding_size = overlap.bytes;
    limits.max_buffer_size = overlap.bytes;
    assert_eq!(view.plan(&mut overlap, &limits, true), Some(Storage::Dense));
    limits.max_storage_buffer_binding_size -= 1;
    assert_eq!(view.plan(&mut overlap, &limits, true), None);
    limits.max_storage_buffer_binding_size = overlap.bytes;
    limits.max_buffer_size -= 1;
    assert_eq!(view.plan(&mut overlap, &limits, true), None);
    limits.max_buffer_size = 1920 * 1080 * 4 * 8;
    assert!(view.plan(&mut hd, &limits, false).is_some());
    limits.max_buffer_size -= 1;
    assert_eq!(view.plan(&mut hd, &limits, false), None);
    assert!(view.plan(&mut odd, &limits, false).is_some());
}

mod phases;

#[test]
fn partial_4k_grid_fits_pool_and_temporary_dense_retry() {
    // 3E.5D measured 33,389 occupied slots in 81,093 candidate tiles.
    let limits = WgpuLimits {
        max_buffer_size: FIXED_RECOVERY_BYTES,
        max_storage_buffer_binding_size: FIXED_RECOVERY_BYTES,
        ..default()
    };
    let dense = 315_895_104;
    let plan = |requested| {
        choose(
            WinnerFormat::Shaded,
            dense,
            Some(81_094),
            8,
            requested,
            FIXED_POOL_BYTES,
            &limits,
        )
    };
    let Some(Storage::Tiled(normal)) = plan(grow(33_389)) else {
        panic!("expected the observed demand plus growth room")
    };
    assert_eq!(normal.capacity, 36_728);
    assert!(normal.bytes + normal.directory_bytes < FIXED_POOL_BYTES);

    let Some(Storage::Tiled(capped)) = plan(u32::MAX) else {
        panic!("expected a capped pool")
    };
    let bytes = capped.bytes + capped.directory_bytes;
    assert!(bytes <= FIXED_POOL_BYTES && bytes + 4096 > FIXED_POOL_BYTES);
    assert_eq!(
        choose(
            WinnerFormat::Shaded,
            dense,
            None,
            8,
            1,
            FIXED_POOL_BYTES,
            &limits
        ),
        None
    );
    assert_eq!(
        dense_storage(dense, FIXED_RECOVERY_BYTES, &limits),
        Some(Storage::Dense)
    );
}

#[test]
fn larger_ceiling_is_exclusive_to_temporary_recovery() {
    let limits = WgpuLimits {
        max_buffer_size: 1024 * 1024 * 1024,
        max_storage_buffer_binding_size: 1024 * 1024 * 1024,
        ..default()
    };
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 8);
    let mut screen = layers(uhd::SIZE_4K, 1);
    assert!(screen.bytes > FIXED_POOL_BYTES);
    assert_eq!(view.plan(&mut screen, &limits, true), Some(Storage::Dense));
    let mut two = layers(uhd::SIZE_4K, 2);
    assert_eq!(view.plan(&mut two, &limits, true), None);

    // Disable tile dispatch to exercise normal dense fallback at 256 MiB.
    let no_tiles = WgpuLimits {
        max_compute_workgroup_size_z: 1,
        ..limits
    };
    let mut exact = layers(UVec2::splat(2048), 1);
    assert_eq!(exact.bytes, FIXED_POOL_BYTES);
    assert_eq!(
        view.plan(&mut exact, &no_tiles, false),
        Some(Storage::Dense)
    );
    let mut retry = layers(UVec2::splat(2048), 2);
    assert_eq!(retry.bytes, FIXED_RECOVERY_BYTES);
    assert_eq!(view.plan(&mut retry, &no_tiles, false), None);
    assert_eq!(view.plan(&mut retry, &no_tiles, true), Some(Storage::Dense));
    assert_eq!(
        dense_storage(FIXED_RECOVERY_BYTES + 1, FIXED_RECOVERY_BYTES, &no_tiles),
        None
    );
}

fn large_device() -> WgpuLimits {
    WgpuLimits {
        max_buffer_size: 2 * 1024 * 1024 * 1024,
        max_storage_buffer_binding_size: 2 * 1024 * 1024 * 1024,
        ..default()
    }
}

#[test]
fn physical_area_selects_the_next_tier_in_either_orientation() {
    let policy = BudgetPolicy::ResolutionAware;
    for (size, mib) in [
        (UVec2::new(513, 387), 256),
        (UVec2::new(1920, 1080), 256),
        (UVec2::new(1920 * 1080 + 1, 1), 512),
        (UVec2::new(2560, 1440), 512),
        (UVec2::new(2560 * 1440 + 1, 1), 1024),
        (uhd::SIZE_4K, 1024),
        (UVec2::splat(u32::MAX), 1024),
    ] {
        for viewport in [size, UVec2::new(size.y, size.x)] {
            assert_eq!(policy.pool_bytes(viewport), mib * 1024 * 1024);
            assert_eq!(policy.recovery_bytes(viewport), 2 * mib * 1024 * 1024);
            assert_eq!(BudgetPolicy::Fixed.pool_bytes(viewport), FIXED_POOL_BYTES);
        }
    }
}

#[test]
fn tiered_resize_caps_existing_demand_and_charges_padded_tiles() {
    let limits = large_device();
    for side in [4, 8] {
        let mut view = ViewPool::for_view(Entity::PLACEHOLDER, side);
        view.budget = BudgetPolicy::ResolutionAware;
        let mut opening = layers(uhd::SIZE_4K, 1);
        let Some(Storage::Tiled(first)) = view.plan(&mut opening, &limits, false) else {
            panic!("expected sparse opening");
        };
        assert_eq!(first.capacity, 1);
        view.requested = u32::MAX;
        for size in [
            uhd::SIZE_4K,
            UVec2::new(513, 387),
            UVec2::new(2559, 1439),
            uhd::SIZE_4K,
        ] {
            let mut layout = layers(size, 1);
            let Some(Storage::Tiled(cap)) = view.plan(&mut layout, &limits, false) else {
                panic!("expected tiled reservation");
            };
            let tiles = size.x.div_ceil(side) * size.y.div_ceil(side);
            assert_eq!(cap.directory_bytes, u64::from(tiles + 1) * 4);
            let total = cap.bytes + cap.directory_bytes;
            let limit = view.budget.pool_bytes(size);
            assert!(total <= limit && total + u64::from(side * side) * 64 > limit);
        }
    }
}

#[test]
fn tiered_reservations_and_retries_respect_each_device_limit() {
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 8);
    view.budget = BudgetPolicy::ResolutionAware;
    view.requested = u32::MAX;
    let mut layout = layers(uhd::SIZE_4K, 2);
    let bytes = layout.bytes;
    for limit in [bytes - 1, bytes] {
        for limits in [
            WgpuLimits {
                max_buffer_size: limit,
                ..large_device()
            },
            WgpuLimits {
                max_storage_buffer_binding_size: limit,
                ..large_device()
            },
        ] {
            let Some(Storage::Tiled(cap)) = view.plan(&mut layout, &limits, false) else {
                panic!("expected tiled reservation");
            };
            assert!(cap.bytes <= limit && cap.bytes + 4096 > limit);
            assert_eq!(
                view.plan(&mut layout, &limits, true).is_some(),
                limit == bytes
            );
        }
    }
    for size in [UVec2::new(0, 1), UVec2::new(1, 0), UVec2::splat(32_768)] {
        layout.size = size;
        for retry in [false, true] {
            assert_eq!(view.plan(&mut layout, &large_device(), retry), None);
        }
    }
}

#[test]
fn complete_screen_layers_are_limited_by_bytes() {
    let limits = large_device();
    // Model the worst case where every candidate tile has a winner.
    // Check the last complete layer and the first rejected layer.
    for (budget, size, normal, recovery) in [
        (BudgetPolicy::Fixed, UVec2::new(1920, 1080), 2, 4),
        (BudgetPolicy::Fixed, uhd::SIZE_4K, 0, 1),
        (BudgetPolicy::ResolutionAware, UVec2::new(1280, 720), 4, 9),
        (BudgetPolicy::ResolutionAware, UVec2::new(1920, 1080), 2, 4),
        (BudgetPolicy::ResolutionAware, UVec2::new(2560, 1440), 2, 4),
        (BudgetPolicy::ResolutionAware, uhd::SIZE_4K, 2, 4),
    ] {
        for side in [4, 8] {
            for n in 1..=recovery + 1 {
                let mut layout = layers(size, n);
                let mut pool = ViewPool::for_view(Entity::PLACEHOLDER, side);
                let demand = sparse::directory(&mut layout, side, &limits).unwrap() - 1;
                pool.budget = budget;
                pool.requested = grow(demand);
                let Some(Storage::Tiled(cap)) = pool.plan(&mut layout, &limits, false) else {
                    panic!("expected capped tiled reservation");
                };
                assert!(cap.bytes + cap.directory_bytes <= budget.pool_bytes(size));
                assert_eq!(cap.capacity >= demand, n <= normal);
                assert_eq!(
                    pool.plan(&mut layout, &limits, true).is_some(),
                    n <= recovery
                );
            }
        }
    }
}

#[test]
fn both_formats_use_sample_offsets_and_checked_stride_limits() {
    let size = UVec2::new(17, 13);
    let rect = URect::new(7, 3, 16, 9);
    let mut previous = None;
    for format in [WinnerFormat::Shaded, WinnerFormat::DepthOwner] {
        let stride = format.stride();
        let total = 2 * 9 * 6 * 4 * stride;
        let pack_pair = |limit| pack_for([rect, rect].into_iter(), size, limit, format);
        assert!(pack_pair(total - 1).is_none());
        let mut layout = pack_pair(total).unwrap();
        assert_eq!(layout.bytes, total);
        assert_eq!(layout.words[1][6], 9 * 6 * 4);
        for (side, words) in [(4, 19), (8, 9)] {
            let mut view = ViewPool::for_view(Entity::PLACEHOLDER, side);
            view.requested = words - 1;
            let Some(Storage::Tiled(pool)) = view.plan(&mut layout, &large_device(), false) else {
                panic!("expected sparse plan");
            };
            assert_eq!(pool.directory_bytes, u64::from(words) * 4);
            assert_eq!(
                pool.bytes,
                u64::from((words - 1) * side * side * 4) * stride
            );
            let last = u32::MAX / (side * side * 4);
            let unlimited = WgpuLimits {
                max_buffer_size: u64::MAX,
                max_storage_buffer_binding_size: u64::MAX,
                ..large_device()
            };
            assert!(sparse::retained_budget(last + 1, side, last, format, &unlimited).is_some());
            assert!(
                sparse::retained_budget(last + 2, side, last + 1, format, &unlimited).is_none()
            );
        }
        if let Some(original) = previous.take() {
            assert_eq!(layout.words, original);
        }
        previous = Some(layout.words);
    }
}

#[test]
fn compact_winners_double_slots_only_when_the_byte_limit_binds() {
    let size = uhd::SIZE_4K;
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 8);
    let limits = large_device();
    let rect = URect::from_corners(UVec2::ZERO, size);
    let mut control = pack_for(
        [rect, rect].into_iter(),
        size,
        u64::MAX,
        WinnerFormat::Shaded,
    )
    .unwrap();
    let mut compact_layout = pack_for(
        [rect, rect].into_iter(),
        size,
        u64::MAX,
        WinnerFormat::DepthOwner,
    )
    .unwrap();
    assert_eq!(control.bytes, 2 * compact_layout.bytes);
    assert!(view.plan(&mut control, &limits, true).is_none());
    assert_eq!(
        view.plan(&mut compact_layout, &limits, true),
        Some(Storage::Dense)
    );
    for slots in [10, u32::MAX] {
        view.requested = slots;
        let mut plan = |layout: &mut Layout| {
            let Some(Storage::Tiled(cap)) = view.plan(layout, &limits, false) else {
                panic!("expected tiles")
            };
            cap
        };
        let a = plan(&mut control);
        let b = plan(&mut compact_layout);
        assert_eq!(a.directory_bytes, b.directory_bytes);
        if slots == 10 {
            assert_eq!(a.capacity, b.capacity);
            assert_eq!(a.bytes, 2 * b.bytes);
        } else {
            assert!((2 * a.capacity..=2 * a.capacity + 1).contains(&b.capacity));
            assert!(b.bytes + b.directory_bytes <= FIXED_POOL_BYTES);
        }
    }
}

#[test]
fn compact_audit_checks_binding_counts_and_readback_room() {
    let size = UVec2::splat(8);
    let mut layout = pack_for(
        std::iter::once(URect::from_corners(UVec2::ZERO, size)),
        size,
        u64::MAX,
        WinnerFormat::DepthOwner,
    )
    .unwrap();
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, 4);
    let mut limits = WgpuLimits {
        max_storage_buffers_per_shader_stage: 6,
        max_bindings_per_bind_group: 14,
        ..large_device()
    };
    assert!(view.plan(&mut layout, &limits, true).is_some());
    limits.max_bindings_per_bind_group -= 1;
    assert!(view.plan(&mut layout, &limits, true).is_none());
    limits.max_bindings_per_bind_group += 1;
    limits.max_storage_buffers_per_shader_stage -= 1;
    assert!(view.plan(&mut layout, &limits, false).is_none());
    let device = SharedBudget::new(layout.bytes, 2 * layout.bytes + 96 + 4);
    assert!(
        device
            .admit(&layout, &Storage::Dense, Work::Readback(Scan::Full), None)
            .is_some()
    );
    assert!(
        device
            .admit(&layout, &Storage::Dense, Work::DecodeAudit, None)
            .is_none()
    );
}
