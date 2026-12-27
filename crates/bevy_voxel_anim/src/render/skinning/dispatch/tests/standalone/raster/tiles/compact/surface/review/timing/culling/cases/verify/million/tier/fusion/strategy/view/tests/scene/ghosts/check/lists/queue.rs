//! D.5. The GPU chooses whole-view recovery, compacts occupied slots and
//! schedules real hardware capture and mixed resolve without a host wait.
mod isolated;
mod profile;
mod qualify;
mod replay;
mod storage;
mod waves;
use super::*;
use append::{Append, references};
use bevy_msaa_oit::experimental::{CaptureGrid, TileQueue};

const QUEUE: &str = include_str!("queue.wesl");
// Match pool capacity across widths, including the eight-dispatch control.
// At 128 tiles the first 4 MiB hold primary nodes at full coverage.
const POOL_BYTES: u32 = 16 * 1024 * 1024;

// 9.4F.4 scheduler cross-check. Keep the same 32 slots, hardware
// scissors and eight-key reader for both providers.
pub(in super::super) fn setup_matched(renderer: &Rasteriser, provider: &mut ProviderView) {
    let route = qualify::Route::Occupancy;
    let mut scheduler = Scheduler::for_capture(renderer, route);
    route.configure(&mut scheduler);
    provider.set_rectangular_capture();
    provider.set_queue_replay(bevy_msaa_oit::experimental::QueueReplay::Eight);
    provider.set_queue_preparation(
        scheduler.width,
        true,
        Box::new(move |grid, spans| scheduler.prepare(grid, spans, 32, false)),
    );
}

fn trial_width() -> u32 {
    match std::env::var("RWR_RESOLVE_TILES") {
        Err(std::env::VarError::NotPresent) => 32,
        Ok(s) => s.parse().unwrap(),
        Err(error) => panic!("{error}"),
    }
}

fn variant(width: u32) -> Option<&'static str> {
    match width {
        32 => None,
        64 => Some("WIDE_64"),
        128 => Some("WIDE_128"),
        256 => Some("WIDE_256"),
        _ => panic!("unsupported batch width {width}"),
    }
}

struct Scheduler {
    width: u32,
    append: Append,
    gate: ComputePipeline,
    pack: ComputePipeline,
    route: qualify::Route,
    clock: Option<Arc<qualify::QueueClock>>,
    persistent: bool,
    inline: bool,
    records: Arc<AtomicUsize>,
    cache: Mutex<storage::Cache>,
}

fn packing_layout(
    grid: UVec2,
    width: u32,
    groups: u32,
    limit: u64,
    rectangles: bool,
) -> Result<(u32, [u64; 3]), MsaaOitError> {
    let tiles = grid.x.checked_mul(grid.y).ok_or(MsaaOitError::Capacity)?;
    if !matches!(width, 32 | 64 | 128 | 256) {
        return Err(MsaaOitError::Capacity);
    }
    let batches = if rectangles {
        CaptureGrid::new(grid, width)
            .ok_or(MsaaOitError::Capacity)?
            .batches()
    } else {
        tiles.div_ceil(width)
    };
    let sizes = [
        u64::from(batches) * (4 + 8 * u64::from(width)),
        (u64::from(tiles) + u64::from(batches)) * 16,
        u64::from(tiles) * 16,
    ];
    if tiles == 0
        || tiles > u32::MAX / 3
        || groups < 4 * width
        || batches > groups
        || sizes.iter().any(|&n| n > limit)
    {
        return Err(MsaaOitError::Capacity);
    }
    Ok((batches, sizes))
}

#[cfg(test)]
fn layout(grid: UVec2, width: u32, groups: u32, limit: u64) -> Result<[u64; 3], MsaaOitError> {
    packing_layout(grid, width, groups, limit, false).map(|(_, sizes)| sizes)
}

#[test]
fn queue_layout_and_limits() {
    let module = validate(QUEUE, None).unwrap();
    assert_eq!(
        kernel_bindings(&module, "compact_rectangles"),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(kernel_bindings(&module, "compact_occupancy"), [5, 6, 7, 8]);
    assert_eq!(kernel_bindings(&module, "retry"), [0, 1, 5]);
    assert_eq!(
        kernel_bindings(&module, "compact_queue"),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(
        layout(UVec2::new(33, 1), 32, 128, 560).unwrap(),
        [520, 560, 528]
    );
    for (grid, groups, limit) in [
        (UVec2::ZERO, 128, 560),
        (UVec2::new(33, 1), 128, 559),
        (UVec2::new(1, 1), 127, 560),
        (UVec2::new(4097, 1), 128, u64::MAX),
        (UVec2::splat(65536), u32::MAX, u64::MAX),
    ] {
        assert_eq!(layout(grid, 32, groups, limit), Err(MsaaOitError::Capacity));
    }
}

#[test]
fn queue_width_matches_shader_and_header_stride() {
    for width in [32, 64, 128, 256] {
        let module = validate(QUEUE, variant(width)).unwrap();
        let entry = module
            .entry_points
            .iter()
            .find(|e| e.name == "compact_queue")
            .unwrap();
        assert_eq!(entry.workgroup_size, [width, 1, 1]);
        let grid = UVec2::new(width + 1, 1);
        let w = u64::from(width);
        assert_eq!(
            layout(grid, width, 4 * width, u64::MAX).unwrap(),
            [8 + 16 * w, 16 * (w + 3), 16 * (w + 1)]
        );
        assert!(layout(grid, width, 4 * width - 1, u64::MAX).is_err());
    }
    for width in [0, 33, 512, u32::MAX] {
        assert!(layout(UVec2::ONE, width, 1024, 4096).is_err());
    }
}

impl Scheduler {
    fn new(renderer: &Rasteriser) -> Self {
        Self::for_capture(renderer, qualify::Route::Queued)
    }

    fn for_capture(renderer: &Rasteriser, route: qualify::Route) -> Self {
        let width = trial_width();
        let limits = renderer.gpu.0.limits();
        assert!(width <= limits.max_compute_workgroup_size_x);
        assert!(width <= limits.max_compute_invocations_per_workgroup);
        assert!(8 * width + 4 <= limits.max_compute_workgroup_storage_size);
        assert!(limits.max_storage_buffers_per_shader_stage >= 8);
        eprintln!("queue_layout,{width},{POOL_BYTES}");
        Self {
            width,
            clock: None,
            persistent: false,
            inline: false,
            records: default(),
            cache: default(),
            append: Append::new(renderer),
            gate: kernel(&renderer.gpu, QUEUE, "retry", None),
            route,
            pack: kernel(
                &renderer.gpu,
                QUEUE,
                if route == qualify::Route::Occupancy {
                    "compact_occupancy"
                } else if route.rectangular() {
                    "compact_rectangles"
                } else {
                    "compact_queue"
                },
                variant(width),
            ),
        }
    }

    fn build(
        &self,
        grid: UVec2,
        spans: &[URect],
        slots: u32,
        indirect: bool,
    ) -> Result<TileQueue, MsaaOitError> {
        let (queue, record) = self.prepare(grid, spans, slots, indirect)?;
        assert!(record.is_none());
        Ok(queue)
    }
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn verify_bevy_queue() {
    configured_case(setup, |app| {
        let cam = camera_pair(app);
        app.world_mut().entity_mut(cam).insert(MsaaOit {
            fragment_pool_bytes: POOL_BYTES,
        });
        let id = render_id(app, cam);
        let w = app.sub_app_mut(RenderApp).world_mut();
        let renderer = &w.resource::<Host>().pipes.renderer;
        let route = qualify::Route::selected();
        let mut scheduler = Scheduler::for_capture(renderer, route);
        route.configure(&mut scheduler);
        if scheduler.inline && scheduler.persistent {
            storage::check_views(&w.resource::<Host>().pipes.renderer);
        }
        scheduler.inline = false;
        if route.rectangular() {
            storage::check_rectangles(&scheduler);
        } else {
            stress(&scheduler);
        }
        route.configure(&mut scheduler);
        let mode = Arc::new(AtomicBool::new(false));
        let flag = mode.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let mut provider = w.get_mut::<ProviderView>(id).unwrap();
        route.configure_capture(&mut provider);
        provider.set_queue_preparation(
            scheduler.width,
            route.deferred(),
            Box::new(move |grid, spans| {
                counter.fetch_add(1, Ordering::Relaxed);
                // Force a real retry for overlapping panes only.
                scheduler.prepare(
                    grid,
                    spans,
                    if spans.len() > 3 { 4 } else { 32 },
                    flag.load(Ordering::Relaxed),
                )
            }),
        );
        for indirect in [false, true] {
            mode.store(indirect, Ordering::Relaxed);
            let before = calls.load(Ordering::Relaxed);
            bins::check_cases(app, cam, false);
            assert!(calls.load(Ordering::Relaxed) > before);
            app.world_mut().entity_mut(cam).insert(eye(12.));
            let glass =
                [-1., 1.].map(|z| pane(app, Transform::from_xyz(0., 1., z), AlphaMode::Blend));
            wait_mixed(app, cam);
            let image = shot(app, cam, true);
            for entity in glass {
                app.world_mut().despawn(entity);
            }
            assert!(image != shot(app, cam, false));
            eprintln!(
                "queue_verified,{indirect},{}",
                calls.load(Ordering::Relaxed) - before
            );
        }
        if route.deferred() && trial_width() == 256 {
            // Three full panes need 24 MiB of nodes. Exhaust the 16 MiB pool
            // independently of the list retry and reject the complete overlay.
            mode.store(false, Ordering::Relaxed);
            let panes =
                [-1., 0., 1.].map(|z| pane(app, Transform::from_xyz(0., 1., z), AlphaMode::Blend));
            app.update();
            let rejected = screenshot(app, cam);
            assert_eq!(
                app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
                Some(Err(MsaaOitError::Overflow))
            );
            let (pixels, tail) = rejected.as_chunks::<4>();
            assert_eq!(tail, [] as [u8; 0]);
            assert!(pixels.iter().all(|rgba| *rgba == [0, 255, 0, 255]));
            for entity in panes {
                app.world_mut().despawn(entity);
            }
            eprintln!("whole_overlay_rejected");
        }
        controls(app, cam);
        moving(app, cam);
        slope(app, cam);
        characters(app, cam);
    });
}

// Standalone postflight checks. No staging buffers participate in capture.
fn stress(scheduler: &Scheduler) {
    let gpu = &scheduler.append.compact.renderer.gpu;
    let grid = UVec2::splat(17);
    let empty = URect::default();
    let corner = URect::new(16, 16, 17, 17);
    let full = URect::new(0, 0, 17, 17);
    for spans in [
        vec![empty],
        vec![corner],
        vec![corner; 32],
        vec![full; 33],
        vec![empty; 33],
        vec![full; 33],
        vec![empty; 32],
        vec![full; 32],
        vec![empty; 32],
        vec![full; 32],
        vec![full, empty, corner],
        vec![empty; 33],
        // A single overfull tile invalidates even the otherwise valid lists.
        [vec![full], vec![corner; 32]].concat(),
        [vec![full; 31], vec![corner, empty]].concat(),
    ] {
        let q = scheduler.build(grid, &spans, 32, true).unwrap();
        assert_eq!(flat::words(gpu, &q.failed), [0]);
        let commands = words::<[u32; 4]>(gpu, &q.commands);
        let mapping = words::<[u32; 4]>(gpu, &q.mapping);
        let headers = flat::words(gpu, &q.headers);
        let overflow = spans.iter().filter(|s| **s != empty).count() > 32;
        let ids = flat::words(gpu, &q.ids[usize::from(overflow)]);
        let width = scheduler.width as usize;
        let stride = 1 + 2 * width;
        let (dispatches, draws) = commands.split_at(289usize.div_ceil(width));
        assert_eq!(draws.len(), 289);
        let mut total = 0;
        for (batch, strip) in draws.chunks(width).enumerate() {
            let header = &headers[batch * stride..][..stride];
            let mut slots = Vec::new();
            for (lane, &[vertices, n, first, instance]) in strip.iter().enumerate() {
                let i = batch * width + lane;
                let xy = UVec2::new(count(i) % 17, count(i) / 17);
                let expected: Vec<_> = spans
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| xy.cmpge(r.min).all() && xy.cmplt(r.max).all())
                    .map(|(idx, _)| {
                        if idx + 1 == spans.len() {
                            CLOUD
                        } else {
                            count(idx)
                        }
                    })
                    .collect();
                assert_eq!(
                    [vertices, n, first, instance],
                    [3, count(expected.len()), 3 * count(i), 0]
                );
                if n == 0 {
                    continue;
                }
                let [slot, base, retry, _] = mapping[i];
                assert_eq!(retry, if overflow { 2 } else { 0 });
                let mut actual = ids[base as usize..(base + n) as usize].to_vec();
                actual.sort_unstable();
                assert_eq!(actual, expected);
                slots.push(slot);
                let start = 1 + 2 * slot as usize;
                assert_eq!(header[start..start + 2], (xy * 16).to_array());
            }
            let n = count(slots.len());
            slots.sort_unstable();
            assert!(slots.into_iter().eq(0..n));
            assert_eq!(header[0], 1024 * n);
            assert!(
                header[(1 + 2 * n) as usize..]
                    .iter()
                    .all(|&v| v == 0x4000_0000)
            );
            assert_eq!(dispatches[batch], [2, 2, 4 * n, 0]);
            total += n;
        }
        assert_eq!(
            total,
            if spans.contains(&full) {
                289
            } else {
                u32::from(spans.contains(&corner))
            }
        );
        eprintln!("queue_stress,{},{overflow},{total}", spans.len());
    }
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn verify_bevy_queue_fallback() {
    configured_case(setup, |app| {
        let cam = camera_pair(app);
        let id = render_id(app, cam);
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let mut provider = app
            .sub_app_mut(RenderApp)
            .world_mut()
            .get_mut::<ProviderView>(id)
            .unwrap();
        qualify::Route::selected().configure_capture(&mut provider);
        provider.set_queue_preparation(
            trial_width(),
            true,
            Box::new(move |_, _| {
                counter.fetch_add(1, Ordering::Relaxed);
                Err(MsaaOitError::Capacity)
            }),
        );
        // The default 256 KiB pool cannot fit 32 primary blocks. Then
        // simulate a queue allocation limit with an adequate fragment pool.
        bins::check_cases(app, cam, false);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        app.world_mut().entity_mut(cam).insert(MsaaOit {
            fragment_pool_bytes: POOL_BYTES,
        });
        bins::check_cases(app, cam, false);
        assert!(calls.load(Ordering::Relaxed) > 0);
        let before = calls.load(Ordering::Relaxed);
        let counter = calls.clone();
        app.sub_app_mut(RenderApp)
            .world_mut()
            .get_mut::<ProviderView>(id)
            .unwrap()
            .set_queue_preparation(
                257,
                true,
                Box::new(move |_, _| {
                    counter.fetch_add(1, Ordering::Relaxed);
                    Err(MsaaOitError::Capacity)
                }),
            );
        bins::check_cases(app, cam, false);
        assert_eq!(calls.load(Ordering::Relaxed), before);
    });
}
