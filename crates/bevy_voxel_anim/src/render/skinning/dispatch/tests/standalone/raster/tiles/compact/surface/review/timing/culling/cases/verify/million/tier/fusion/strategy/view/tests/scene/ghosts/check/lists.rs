//! D.3 verification only. Preserve D.2 projection and D.1 capture. Build
//! lists on the GPU, then check every tile before hardware consumes them.
mod append;
mod queue;
use super::*;
use crate::render::skinning::dispatch::tests::standalone::raster::tiles::compact as flat;
use bevy_msaa_oit::{MsaaOitError, experimental::TileLists};
use flat::surface::review::timing;
pub(super) use queue::setup_matched;
use std::sync::{Arc, atomic::AtomicUsize};

const SPANS: &str = include_str!("lists.wesl");
const CLOUD: u32 = u32::MAX;

#[test]
fn span_bindings_match_compact_scan() {
    let module = validate(SPANS, None).unwrap();
    for entry in &module.entry_points {
        assert_eq!(entry.workgroup_size, [128, 1, 1]);
    }
    assert_eq!(kernel_bindings(&module, "count_spans"), [0, 4, 5, 8]);
    assert_eq!(kernel_bindings(&module, "scatter_spans"), [0, 4, 5, 8, 11]);
}

fn span_input(grid: UVec2, spans: &[URect], slots: u32) -> Vec<[u32; 4]> {
    let mut input = vec![[grid.x, slots, 0, 0]];
    for r in spans {
        assert!(r.min.cmple(r.max).all() && r.max.cmple(grid).all());
        input.push([r.min.x, r.min.y, r.max.x, r.max.y]);
    }
    input
}

type ScanPass<'a> = (&'a ComputePipeline, u32, BindGroup);

struct Builder {
    renderer: Rasteriser,
    count: ComputePipeline,
    local: ComputePipeline,
    totals: ComputePipeline,
    offsets: ComputePipeline,
    scatter: ComputePipeline,
}

impl Builder {
    fn new(renderer: &Rasteriser, waves: bool) -> Self {
        let gpu = &renderer.gpu;
        let totals = if waves {
            kernel(gpu, flat::SOURCE, "wave_totals", Some("WAVE_SCAN"))
        } else {
            kernel(gpu, flat::SOURCE, "scan_sums", None)
        };
        Self {
            renderer: renderer.clone(),
            count: kernel(gpu, SPANS, "count_spans", None),
            local: kernel(gpu, flat::SOURCE, "local_scan", None),
            totals,
            offsets: kernel(gpu, flat::SOURCE, "global_offsets", None),
            scatter: kernel(gpu, SPANS, "scatter_spans", None),
        }
    }

    fn build(
        &self,
        grid: UVec2,
        spans: &[URect],
        capacity: u32,
    ) -> Result<TileLists, MsaaOitError> {
        let gpu = &self.renderer.gpu;
        let replay = self.prepare(grid, spans, capacity)?;
        let mut e = gpu.0.create_command_encoder(&default());
        replay.run(&mut e, &mut |_| {});
        gpu.1.submit([e.finish()]);
        read_lists(&replay, gpu, grid.x)
    }

    // Share the same bindings and pass order between standalone D.3
    // measurements and the persistent, GPU-gated whole-view retry.
    fn allocate_scan(
        &self,
        grid: UVec2,
        jobs: u32,
        capacity: u32,
    ) -> Result<([Buffer; 6], Vec<ScanPass<'_>>), MsaaOitError> {
        let gpu = &self.renderer.gpu;
        let limits = gpu.0.limits();
        let tiles = grid.x.checked_mul(grid.y).ok_or(MsaaOitError::Capacity)?;
        let blocks = tiles.div_ceil(flat::BLOCK);
        if blocks.max(jobs) > limits.max_compute_workgroups_per_dimension {
            return Err(MsaaOitError::Capacity);
        }
        // Header occupies one vec4 for storage alignment. The last span is
        // always present, even when the cloud rectangle is empty.
        let limit = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let mut bytes = flat::budget(tiles, jobs, capacity, limit).ok_or(MsaaOitError::Capacity)?;
        bytes[0] = 16 * (u64::from(jobs) + 1);
        if bytes[0] > limit {
            return Err(MsaaOitError::Capacity);
        }
        let [rects, cursors, headers, sums, status, ids] =
            flat::Compact::allocate(&self.renderer, bytes, None);

        let mut passes = Vec::with_capacity(5);
        let mut run = |pipeline, groups, args: &[(u32, &Buffer)]| {
            passes.push((pipeline, groups, bind(gpu, pipeline, args)));
        };
        let visits = [
            (0, &rects),
            (4, &cursors),
            (5, &headers),
            (8, &ids),
            (11, &status),
        ];
        run(&self.count, jobs, &visits[..4]);
        run(
            &self.local,
            blocks,
            &[(4, &cursors), (5, &headers), (6, &sums), (7, &status)],
        );
        run(&self.totals, 1, &[(6, &sums), (7, &status), (8, &ids)]);
        run(
            &self.offsets,
            blocks,
            &[(5, &headers), (6, &sums), (11, &status)],
        );
        run(&self.scatter, jobs, &visits);
        Ok(([rects, cursors, headers, sums, status, ids], passes))
    }

    fn prepare(
        &self,
        grid: UVec2,
        spans: &[URect],
        capacity: u32,
    ) -> Result<timing::Replay<'_>, MsaaOitError> {
        let (buffers, passes) = self.allocate_scan(grid, count(spans.len()), capacity)?;
        let bytes = buffers.iter().map(|b| b.size()).sum();
        let [rects, cursors, headers, _, status, ids] = buffers;
        self.renderer.gpu.1.write_buffer(
            &rects,
            0,
            bytemuck::cast_slice(&span_input(grid, spans, 0)),
        );
        let mut replay = timing::Replay { bytes, ..default() };
        let clear = [cursors, status.clone()];
        replay.steps.push(Box::new(move |e, _| {
            for buffer in &clear {
                e.clear_buffer(buffer, 0, None);
            }
        }));
        for (pipeline, groups, group) in passes {
            replay.pass(timing::BIN, pipeline, group, groups);
        }
        replay.outputs = vec![headers, ids];
        replay.status.push(status);
        Ok(replay)
    }
}

fn read_lists(
    replay: &timing::Replay,
    gpu: &RenderResources,
    columns: u32,
) -> Result<TileLists, MsaaOitError> {
    let [headers, ids] = replay.outputs.as_slice() else {
        unreachable!()
    };
    let status = &replay.status[0];
    // No host synchronisation between passes. D.5 will address the
    // remaining readback boundary before the CPU encodes scissored draws.
    if flat::words(gpu, status) != [0] {
        assert!(flat::words(gpu, ids).iter().all(|id| *id == 0));
        return Err(MsaaOitError::Capacity);
    }
    let headers = words::<[u32; 2]>(gpu, headers);
    let ids = flat::words(gpu, ids);
    Ok(unpack(columns, headers, &ids))
}

fn unpack(columns: u32, headers: Vec<[u32; 2]>, ids: &[u32]) -> TileLists {
    let mut cursor = 0;
    let ranges = headers.into_iter().map(|[start, len]| {
        assert_eq!(cursor, start);
        cursor += len;
        (start, len)
    });
    tile_lists(columns, ranges, ids)
}

fn tile_lists(columns: u32, ranges: impl Iterator<Item = (u32, u32)>, ids: &[u32]) -> TileLists {
    let mut result = TileLists::new();
    for (tile, (start, len)) in ranges.enumerate() {
        if len == 0 {
            continue;
        }
        let mut draws = ids[start as usize..(start + len) as usize].to_vec();
        // Atomic scatter can permute IDs. Restore stable instance runs for
        // the existing CPU encoder. Never use the scatter slot as a tie key.
        draws.sort_unstable();
        if draws.last() == Some(&CLOUD) {
            draws.pop();
        }
        let tile = count(tile);
        result.insert((tile / columns * 16, tile % columns * 16), draws);
    }
    result
}

fn stress(builder: &Builder) {
    // More than 32 block totals, a partial tail and the last tile in view.
    let grid = UVec2::new(129, 65);
    let last = URect {
        min: grid - UVec2::ONE,
        max: grid,
    };
    let full = URect {
        min: UVec2::ZERO,
        max: grid,
    };
    let empty = URect::default();
    assert!(builder.build(grid, &[empty], 1).unwrap().is_empty());
    let cloud = builder.build(grid, &[last], 1).unwrap();
    assert_eq!(cloud.len(), 1);
    assert_eq!(cloud[&(1024, 2048)], Vec::<u32>::new());
    let spans = [empty, full, last, last];
    let exact = grid.x * grid.y + 2;
    assert_eq!(
        builder.build(grid, &spans, exact - 1),
        Err(MsaaOitError::Capacity)
    );
    let tiles = builder.build(grid, &spans, exact).unwrap();
    assert_eq!(count(tiles.len()), grid.x * grid.y);
    for (origin, ids) in tiles {
        if origin == (1024, 2048) {
            assert_eq!(ids, [1, 2]);
        } else {
            assert_eq!(ids, [1]);
        }
    }
    // Several workgroups scatter to a single tile with overlapping coverage.
    let ids: Vec<_> = (0..257).collect();
    for _ in 0..3 {
        let result = builder
            .build(UVec2::ONE, &[URect::new(0, 0, 1, 1); 258], 258)
            .unwrap();
        assert_eq!(result[&(0, 0)], ids);
    }
}

fn exercise(app: &mut App, waves: bool) {
    let cam = camera_pair(app);
    let id = render_id(app, cam);
    let w = app.sub_app_mut(RenderApp).world_mut();
    let renderer = &w.resource::<Host>().pipes.renderer;
    if waves && !renderer.gpu.0.features().contains(wgpu::Features::SUBGROUP) {
        eprintln!("Skipped wave totals on a device without subgroups");
        return;
    }
    let builder = Builder::new(renderer, waves);
    stress(&builder);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    w.get_mut::<ProviderView>(id)
        .unwrap()
        .set_tile_trial(Box::new(move |grid, spans| {
            let lists = builder.build(grid, spans, 4096)?;
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(lists)
        }));
    bins::check_cases(app, cam, false);
    controls(app, cam);
    moving(app, cam);
    slope(app, cam);
    characters(app, cam);
    let builds = calls.load(Ordering::Relaxed);
    assert!(builds > 10);
    eprintln!("checked_mixed_lists,waves={waves},builds={builds}");
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn verify_bevy_lists() {
    configured_case(setup, |app| exercise(app, false));
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn verify_bevy_wave_lists() {
    configured_case(setup, |app| exercise(app, true));
}

// Isolate list construction from projection, the CPU oracle and capture.
// Both builders receive identical resident spans and allocation sizes.
#[test]
#[ignore = "Requires the supervised GPU harness and timestamp queries"]
fn profile_bevy_lists() {
    configured_case(setup, |app| {
        let renderer = app
            .sub_app(RenderApp)
            .world()
            .resource::<Host>()
            .pipes
            .renderer
            .clone();
        let gpu = &renderer.gpu;
        if !gpu
            .0
            .features()
            .contains(wgpu::Features::SUBGROUP | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        {
            eprintln!("Skipped GPU list comparison without subgroups or encoder timestamps");
            return;
        }
        let portable = Builder::new(&renderer, false);
        let wave = Builder::new(&renderer, true);
        for (name, grid) in [
            ("pilot", UVec2::splat(16)),
            ("1080p", UVec2::new(120, 68)),
            ("4k", UVec2::new(240, 135)),
        ] {
            // A central two-triangle pane and a cloud covering the middle
            // quarter by area. At larger sizes the scan spans multiple blocks.
            let centre = grid.x / 2;
            let panel = URect::new(centre - 1, 0, centre + 1, grid.y);
            let cloud = URect {
                min: grid / 4,
                max: grid * 3 / 4,
            };
            let spans = [panel, panel, cloud];
            let capacity = panel.size().element_product() * 2 + cloud.size().element_product();
            let expected = portable.build(grid, &spans, capacity).unwrap();
            assert_eq!(wave.build(grid, &spans, capacity).unwrap(), expected);
            let a = [portable.prepare(grid, &spans, capacity).unwrap()];
            let b = [wave.prepare(grid, &spans, capacity).unwrap()];
            timing::measure(
                app,
                gpu,
                name,
                &[("serial", &a), ("wave", &b), ("wave2", &b), ("serial2", &a)],
            );
            for replay in [&a[0], &b[0]] {
                assert_eq!(read_lists(replay, gpu, grid.x).unwrap(), expected);
            }
        }
    });
}
