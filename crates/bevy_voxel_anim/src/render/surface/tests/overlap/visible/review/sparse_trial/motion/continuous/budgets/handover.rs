//! Plan 35, 7D. CPU capacity checks for handing independent winners to
//! Plan 37. Mesh inputs are estimates, pending its capture experiments.
use super::*;

const HD: UVec2 = UVec2::new(1920, 1080);
const QHD: UVec2 = UVec2::new(2560, 1440);
const UHD: UVec2 = uhd::SIZE_4K;

fn device_limits() -> WgpuLimits {
    WgpuLimits {
        max_storage_buffer_binding_size: 2048 * MIB,
        max_buffer_size: 2048 * MIB,
        ..default()
    }
}

// Recreate the matched pair's playback leases without allocating GPU memory.
// Dense and tiled attempts share one output. No verification readback.
fn clouds(size: UVec2, format: WinnerFormat, layers: u32, spare: bool) -> Option<u64> {
    let limits = device_limits();
    let screen = URect::from_corners(UVec2::ZERO, size);
    let mut layout = pack_for(
        std::iter::repeat_n(screen, usize::try_from(layers).ok()?),
        size,
        u64::MAX,
        format,
    )?;
    let mut view = ViewPool::for_view(Entity::PLACEHOLDER, SIDE);
    view.format = format;
    view.budget = APPROVED.policy;
    let tiles = size.x.div_ceil(SIDE) * size.y.div_ceil(SIDE) * layers;
    view.requested = if spare { grow(tiles) } else { tiles };
    let storage = view.plan(&mut layout, &limits, false)?;
    let Storage::Tiled(pool) = &storage else {
        return None;
    };
    if pool.capacity != view.requested {
        return None;
    }
    let budget = SharedBudget::new(APPROVED.winners * MIB, APPROVED.total * MIB);
    let _camera = budget.camera(size)?;
    let _output = budget.packed_output(size, &limits)?;
    let _frame = budget.admit(&layout, &storage, Work::Readback(SCAN), None)?;
    Some(budget.trial_peak().1)
}

// Estimate Plan 37 A only. One 32-byte record per sample (linear float
// RGBA, depth, draw, primitive, next) and four heads per pixel. Extend
// the cloud directory by one head offset per bin. Pad edge tiles and
// include the counter and overflow flag. Exact rescans need no spill array.
fn mesh_bytes(size: UVec2, active: u64, limits: &WgpuLimits) -> Option<u64> {
    let width = SCAN.side();
    let bins = u64::from(size.x.div_ceil(width)) * u64::from(size.y.div_ceil(width));
    if active == 0 || active > bins {
        return None;
    }
    let samples = active.checked_mul(u64::from(width * width) * 4)?;
    let directory = bins.checked_mul(4)?;
    let heads = samples.checked_mul(4)?.checked_add(8)?;
    let nodes = samples.checked_mul(32)?;
    let limit = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size);
    if nodes.max(heads) > limit {
        return None;
    }
    directory.checked_add(heads)?.checked_add(nodes)
}

#[test]
fn aligned_layers_obey_the_cloud_and_total_caps() {
    for size in [HD, QHD, UHD] {
        for (format, count) in [(PREFERRED, 4), (WinnerFormat::Shaded, 2)] {
            assert!(clouds(size, format, count, false).is_some());
            assert!(clouds(size, format, count + 1, false).is_none());
            assert_eq!(clouds(size, format, count, true).is_some(), size == QHD);
        }
    }
}

#[test]
fn compare_mesh_storage_at_matched_coverage() {
    for size in [HD, QHD, UHD] {
        let bins =
            u64::from(size.x.div_ceil(SCAN.side())) * u64::from(size.y.div_ceil(SCAN.side()));
        let limits = device_limits();
        let exact = mesh_bytes(size, bins, &limits).unwrap();
        let quarter = mesh_bytes(size, bins.div_ceil(4), &limits).unwrap();
        for format in [PREFERRED, WinnerFormat::Shaded] {
            let base = clouds(size, format, 2, size == QHD).unwrap();
            let headroom = APPROVED.total * MIB - base;
            assert!(quarter <= headroom);
            assert_eq!(exact <= headroom, size != UHD || format == PREFERRED);
            eprintln!(
                "handover,{},{},{base},{quarter},{exact},{headroom}",
                size.x,
                format.stride()
            );
        }
    }
}

#[test]
fn full_mesh_estimate_requires_shared_output_at_4k() {
    let limits = device_limits();
    let bins = u64::from(UHD.element_product() / SCAN.side().pow(2));
    let output = OutputLayout::Packed.bytes(UHD, &limits).unwrap();
    let base = clouds(UHD, PREFERRED, 2, false).unwrap();
    let total = base + mesh_bytes(UHD, bins, &limits).unwrap();
    assert!(total <= APPROVED.total * MIB);
    assert!(total + output > APPROVED.total * MIB);
    let small_binding = WgpuLimits {
        max_storage_buffer_binding_size: 128 * MIB,
        ..limits
    };
    assert!(mesh_bytes(UHD, bins, &small_binding).is_none());
    assert!(mesh_bytes(UHD, bins + 1, &limits).is_none());
    assert!(mesh_bytes(UHD, 0, &limits).is_none());
}

#[test]
#[ignore = "supervised serial dense and tiled transitions"]
fn shared_output_replay() {
    let label = supervised_case();
    assert_eq!(label, "shared-output");
    let (mut app, camera) = scenario(Workload::Layers);
    supervision::admit(&mut app, &label).unwrap();
    resize_view(&mut app, camera, SMALL);
    let trial = ComparisonPipelines::new(&app, SMALL);
    let pipes = &trial.control;
    assert!(Arc::ptr_eq(&pipes.dense.trial, &pipes.tiled.trial));
    let fades = pose(&mut app, Workload::Layers, 0);
    let blank = [SurfaceFade::Uniform(0.); 2];
    let zero = blake3::hash(&vec![0; usize::try_from(pipes.output().size()).unwrap()]);
    let mut reference = None;
    for format in [PREFERRED, WinnerFormat::Shaded] {
        let mut tiled = APPROVED.pool(&mut app, format);
        let first = trial.render(&app, &mut tiled, &fades, true, None).unwrap();
        assert!(first.tiles.is_some());
        let hash = first.hash.unwrap();
        assert_ne!(hash, zero);
        assert_eq!(*reference.get_or_insert(hash), hash);
        drop(tiled);

        // One tile fits, but neither replay can reserve the entire pair.
        // No new result escapes and the last completed overlay is untouched.
        let limited = Variant {
            winners: 1,
            ..APPROVED
        };
        let mut denied = limited.pool(&mut app, format);
        assert!(matches!(
            trial.render(&app, &mut denied, &blank, true, None),
            Err(FrameError::Refused { .. })
        ));
        assert_eq!(denied.retries, 1);
        drop(denied);
        let world = app.sub_app(RenderApp).world();
        assert_eq!(
            stream::overlay(
                pipes.reader(world),
                world,
                pipes.output(),
                SMALL,
                None,
                None
            ),
            hash
        );

        let mut dense = APPROVED.pool(&mut app, format);
        dense.recovery = Recovery::DenseOnly;
        let cleared = trial.render(&app, &mut dense, &blank, true, None).unwrap();
        assert_eq!(dense.retries, 1);
        assert!(cleared.tiles.is_none());
        assert_eq!(cleared.hash, Some(zero));
        drop(dense);

        let mut next = APPROVED.pool(&mut app, format);
        let restored = trial.render(&app, &mut next, &fades, true, None).unwrap();
        assert!(restored.tiles.is_some());
        assert_eq!(restored.hash, Some(hash));
        eprintln!("shared_output,{},{hash}", format.stride());
    }
    driver::summary(&mut app, &label).unwrap();
}
