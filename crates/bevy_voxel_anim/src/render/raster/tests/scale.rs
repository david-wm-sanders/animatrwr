//! Scale forecasts, actual atlas admission and matched sources.
mod bindings;
mod poses;
mod projection;

use crate::{
    point_pool::tests::new_device,
    render::test_support::{
        scale::{
            Geometry, Limits, MIB, PAGE_POINTS, Shape, Stop, TILE_BYTES, Workload,
            atlas::{
                LIMITS, Layout, PAIR_SIZE as SIZE, Region, Request, Style, bin_sizes, pair,
                single_page_bytes,
            },
            estimate,
            fixture::{Fixture, patch},
            page,
        },
        supervised_with,
        tiling::{RECORD, SIDE, compact::BLOCK},
    },
};
use bevy::{math::URect, prelude::*};
use gpu_benchmark::supervision;

const HD: UVec2 = UVec2::new(1920, 1080);
const TIERS: [u32; 6] = [1, 5, 10, 25, 50, 100];
const SHAPES: [Shape; 2] = [Shape::Dense, Shape::Many];
const CASES: [Geometry; 3] = [Geometry::Shared, Geometry::Synchronised, Geometry::Unique];

#[test]
fn complete_ranges_preserve_pose_and_source_identity() {
    for millions in TIERS {
        for shape in SHAPES {
            for geometry in CASES {
                let w = Workload::new(millions * PAGE_POINTS, shape, geometry).unwrap();
                let mut cells = std::collections::HashSet::new();
                let mut next = 0;
                for slot in 0..w.actors {
                    let actor = w.actor(slot).unwrap();
                    assert!(actor.cell.x < w.columns && actor.cell.y < w.rows);
                    assert!(cells.insert(actor.cell));
                    assert_eq!(actor.centres, next..next + w.per_actor);
                    assert_eq!(
                        actor.source.start,
                        if matches!(geometry, Geometry::Unique) {
                            next
                        } else {
                            0
                        }
                    );
                    assert_eq!(
                        actor.pose,
                        if matches!(geometry, Geometry::Synchronised) {
                            0
                        } else {
                            slot
                        }
                    );
                    next = actor.centres.end;
                }
                assert_eq!(next, w.points);
                assert!(w.actor(w.actors).is_none());
            }
        }
    }
    for n in [0, 999_999, 2_147_600_000] {
        assert!(Workload::new(n, Shape::Dense, Geometry::Shared).is_none());
    }
}

#[test]
fn refuse_oversized_bindings_dispatches_and_budgets() {
    let w = Workload::new(PAGE_POINTS, Shape::Many, Geometry::Shared).unwrap();
    let pilot = estimate(&w, HD, 8, &LIMITS, u64::MAX).unwrap();
    assert_eq!(pilot.source, 16_000);
    assert_eq!(pilot.pose, 500 * 1088);
    assert_eq!(pilot.dense, 500 * 1920 * 1080 * 4 * 8u64);
    assert!(pilot.winners < pilot.dense);
    assert!(estimate(&w, HD, 8, &LIMITS, pilot.peak).is_ok());
    assert_eq!(
        estimate(&w, HD, 8, &LIMITS, pilot.peak - 1).err(),
        Some(Stop::Budget)
    );
    assert_eq!(
        estimate(&w, UVec2::ZERO, 8, &LIMITS, u64::MAX).err(),
        Some(Stop::View)
    );
    assert_eq!(
        estimate(&w, HD * 3, 8, &LIMITS, u64::MAX).err(),
        Some(Stop::View)
    );
    assert_eq!(page(&LIMITS, u32::MAX, 1, 1, 1), Err(Stop::Overflow));
    assert_eq!(page(&LIMITS, 100_000, 1, 1, 100_000), Err(Stop::Overflow));
    assert_eq!(page(&LIMITS, 4_194_241, 1, 1, 1), Err(Stop::Dispatch));
    assert_eq!(page(&LIMITS, 1000, 1, 65537, 1), Err(Stop::Binding));
    assert!(page(&LIMITS, 1000, 1, 65536, 1).is_ok());
    // Winner storage already splits the small actors into two pages.
    // Hold the tile count fixed to isolate the ID capacity boundary.
    assert_eq!(pilot.pages, 2);
    assert!(page(&LIMITS, PAGE_POINTS, 5, 40_000, 9).is_ok());
    assert_eq!(
        page(&LIMITS, PAGE_POINTS, 5, 40_000, 25),
        Err(Stop::Binding)
    );
    let wider = estimate(&w, HD, 32, &LIMITS, u64::MAX).unwrap();
    assert!(wider.winners > pilot.winners);
    assert!(wider.scratch > pilot.scratch);
    assert!(estimate(&w, HD, 64, &LIMITS, u64::MAX).unwrap().pages > pilot.pages);
}

#[test]
#[ignore = "supervised query of enabled GPU limits only, no scale buffers"]
fn profile_scale_limits() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let gpu = new_device();
    let mut app = supervised_with(&gpu, |_| {});
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    supervision::admit_timing(&mut app, "scale-limits").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let l = gpu.0.limits();
    let limits = Limits {
        binding: l.max_storage_buffer_binding_size.min(l.max_buffer_size),
        groups: l.max_compute_workgroups_per_dimension,
        dimension: l.max_texture_dimension_2d,
    };
    eprintln!(
        "limits,{},{},{},{},{},{},{},{}",
        l.max_buffer_size,
        l.max_storage_buffer_binding_size,
        limits.groups,
        limits.dimension,
        l.max_compute_invocations_per_workgroup,
        l.max_compute_workgroup_size_x,
        l.max_compute_workgroup_storage_size,
        l.max_storage_buffers_per_shader_stage
    );
    assert!(
        l.max_compute_workgroup_size_x >= BLOCK && l.max_compute_invocations_per_workgroup >= BLOCK
    );
    assert!(
        l.max_compute_workgroup_size_y >= SIDE && l.max_compute_workgroup_storage_size >= BLOCK * 4
    );
    assert!(l.max_storage_buffers_per_shader_stage >= 5);
    for millions in TIERS {
        for shape in SHAPES {
            for geometry in CASES {
                let w = Workload::new(millions * PAGE_POINTS, shape, geometry).unwrap();
                for (size, width) in [(HD, 8), (HD, 16), (HD * 2, 16)] {
                    let label = format!(
                        "{},{shape:?},{geometry:?},{},{},{width}",
                        w.points, w.actors, size.x
                    );
                    match estimate(&w, size, width, &limits, u64::MAX) {
                        Ok(e) => eprintln!(
                            "scale,{label},{},{},{},{},{},{},{},{}",
                            e.source,
                            e.pose,
                            e.dense,
                            e.winners,
                            e.pages,
                            e.scratch,
                            e.peak,
                            e.peak <= 2048 * MIB
                        ),
                        Err(reason) => eprintln!("blocked,{label},{reason:?}"),
                    }
                }
            }
        }
    }
    app.update();
    supervision::boundary(&mut app, "after").unwrap();
}

#[test]
fn matched_sources_and_clocks_are_independent() {
    let mut points = Vec::new();
    let extent = Shape::Many.extent();
    let mut signatures = std::collections::HashSet::new();
    for slot in 0..500 {
        points.clear();
        patch(&mut points, extent, slot);
        assert_eq!(points.len(), 2000);
        // First point of the first sixteen columns identifies the stack shifts.
        let offsets = std::array::from_fn::<_, 16, _>(|i| points[i * 10].position.as_ivec3().z);
        assert!(signatures.insert(offsets));
    }
    let shared = Fixture::million(Shape::Many, Geometry::Shared);
    let sync = Fixture::million(Shape::Many, Geometry::Synchronised);
    assert_eq!(shared.packed.len(), 2000);
    assert_eq!(shared.jobs[499], [0, 998_000, 2000, 499]);
    assert_eq!(sync.jobs[499], [0, 998_000, 2000, 0]);
}

#[test]
fn actor_tiles_are_disjoint_and_bounded() {
    let mut requests = pair();
    let layout = Layout::new(SIZE, &requests, 16, &LIMITS).unwrap();
    assert_eq!(layout.winners, 8 * TILE_BYTES);
    assert_eq!(layout.regions[1].base, 4);
    assert_eq!(layout.regions[1].first, 4);
    assert_eq!(layout.regions[1].actor, 42);
    assert_eq!(layout.shade, UVec3::new(2, 2, 8));
    assert_eq!(layout.buffers[0], 6 * RECORD);
    assert_eq!(size_of::<Region>(), 32);
    let main = Layout::for_style(SIZE, &requests, 8, &LIMITS, Style::Main).unwrap();
    let mut batch = pair();
    batch[0].points = 100;
    let bare = Layout::for_style(SIZE, &batch, 8, &LIMITS, Style::Main).unwrap();
    let classic = Layout::new(SIZE, &batch, 16, &LIMITS).unwrap();
    assert_eq!(bare.bins.x, 1);
    assert_eq!(classic.bins.x, 2);
    assert_eq!(main.buffers[0], 3 * RECORD);
    assert_eq!(main.regions[1].first, 2);
    assert_eq!(main.winners, layout.winners);
    assert_eq!(main.shade, layout.shade);
    let reject = |requests: &[Request]| Layout::new(SIZE, requests, 16, &LIMITS).err();
    requests[1].points = PAGE_POINTS;
    assert_eq!(reject(&requests), Some(Stop::Budget));
    requests[1].points = u32::MAX;
    assert_eq!(reject(&requests), Some(Stop::Overflow));
    requests[1].points = 1;
    requests[1].actor = 17;
    assert_eq!(reject(&requests), Some(Stop::View));
    requests[1].actor = 42;
    requests[1].pixels.max.x = 320;
    assert_eq!(reject(&requests), Some(Stop::View));
    let small = Limits {
        groups: 7,
        ..LIMITS
    };
    assert_eq!(
        Layout::new(SIZE, &pair(), 16, &small).err(),
        Some(Stop::Dispatch)
    );
    let large = [Request {
        actor: 1,
        points: 1,
        pixels: URect::new(0, 0, 3840, 2160),
    }];
    assert_eq!(
        Layout::new(UVec2::new(3840, 2160), &large, 8, &LIMITS).err(),
        Some(Stop::Binding)
    );
}

#[test]
fn compact_dispatch_bounds_each_actor_before_summing() {
    let mut actors = pair();
    for actor in &mut actors {
        actor.pixels = URect::new(0, 0, 40, 24);
    }
    // Each 5 x 3 tile rectangle needs 3 x 2 potentially active blocks.
    let layout = |groups| {
        Layout::for_style(
            SIZE,
            &actors,
            16,
            &Limits { groups, ..LIMITS },
            Style::StandardCompact,
        )
    };
    assert_eq!(layout(11).err(), Some(Stop::Dispatch));
    assert!(layout(12).is_ok());
}

#[test]
fn admission_checks_bin_allocations_independently_of_surface_size() {
    let limits = wgpu::Limits::default();
    let size = UVec2::new(3840, 2160);
    let [_, _, headers, bases, _, _] = bin_sizes(size, 1923, &limits).unwrap();
    assert_eq!(headers, 480 * 270 * 8);
    assert_eq!(bases, (480_u64 * 270).div_ceil(256) * 4);
    assert!(bin_sizes(size, u32::MAX, &limits).is_none());
    assert!(bin_sizes(UVec2::ZERO, 1, &limits).is_none());
}

#[test]
fn measured_page_rejects_insufficient_budget() {
    let requests = [Request {
        actor: 0,
        points: 2000,
        pixels: bevy::math::URect::new(0, 0, 8, 8),
    }];
    let fit = |limit| single_page_bytes(HD, &requests, 16000, 1088, limit);
    let (tiles, bytes) = fit(2 << 30).unwrap();
    assert_eq!(tiles, 1);
    assert_eq!(fit(bytes - 1), Err(Stop::Budget));
}

#[test]
fn page_upload_rejects_overflow_before_charging_the_view() {
    let requests = pair();
    let fit = |source| single_page_bytes(SIZE, &requests, source, 1088, u64::MAX);
    assert_eq!(fit(u64::MAX), Err(Stop::Overflow));
    assert_eq!(fit(32 * MIB), Err(Stop::Budget));
    assert!(fit(16_000).is_ok());
}
