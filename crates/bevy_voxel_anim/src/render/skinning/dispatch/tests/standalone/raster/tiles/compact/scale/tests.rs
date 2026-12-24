use super::super::super::super::profile::supervised;
use super::*;
use gpu_benchmark::supervision;

const HD: UVec2 = UVec2::new(1920, 1080);
const TIERS: [u32; 6] = [1, 5, 10, 25, 50, 100];
const SHAPES: [Shape; 2] = [Shape::Dense, Shape::Many];
const CASES: [Geometry; 3] = [Geometry::Shared, Geometry::Synchronised, Geometry::Unique];
const FLOOR: Limits = Limits {
    binding: 128 * MIB,
    groups: 65535,
    dimension: 8192,
};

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
    let pilot = estimate(&w, HD, 8, &FLOOR, u64::MAX).unwrap();
    assert_eq!(pilot.source, 16_000);
    assert_eq!(pilot.pose, 500 * 1088);
    assert_eq!(pilot.dense, 500 * 1920 * 1080 * 4 * 8u64);
    assert!(pilot.winners < pilot.dense);
    assert!(estimate(&w, HD, 8, &FLOOR, pilot.peak).is_ok());
    assert_eq!(
        estimate(&w, HD, 8, &FLOOR, pilot.peak - 1).err(),
        Some(Stop::Budget)
    );
    assert_eq!(
        estimate(&w, UVec2::ZERO, 8, &FLOOR, u64::MAX).err(),
        Some(Stop::View)
    );
    assert_eq!(
        estimate(&w, HD * 3, 8, &FLOOR, u64::MAX).err(),
        Some(Stop::View)
    );
    assert_eq!(page(&FLOOR, u32::MAX, 1, 1, 1), Err(Stop::Overflow));
    assert_eq!(page(&FLOOR, 100_000, 1, 1, 100_000), Err(Stop::Overflow));
    assert_eq!(page(&FLOOR, 4_194_241, 1, 1, 1), Err(Stop::Dispatch));
    assert_eq!(page(&FLOOR, 1000, 1, 65537, 1), Err(Stop::Binding));
    assert!(page(&FLOOR, 1000, 1, 65536, 1).is_ok());
    // Winner storage already splits the small actors into two pages.
    // Hold the tile count fixed to isolate the ID capacity boundary.
    assert_eq!(pilot.pages, 2);
    assert!(page(&FLOOR, PAGE_POINTS, 5, 40_000, 9).is_ok());
    assert_eq!(page(&FLOOR, PAGE_POINTS, 5, 40_000, 25), Err(Stop::Binding));
    let wider = estimate(&w, HD, 32, &FLOOR, u64::MAX).unwrap();
    assert!(wider.winners > pilot.winners);
    assert!(wider.scratch > pilot.scratch);
    assert!(estimate(&w, HD, 64, &FLOOR, u64::MAX).unwrap().pages > pilot.pages);
}

#[test]
#[ignore = "supervised query of enabled GPU limits only, no scale buffers"]
fn profile_scale_limits() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let gpu = new_device();
    let mut app = supervised(&gpu);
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
