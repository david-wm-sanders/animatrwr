//! Cross-check dense masks, compact lists and coarse regions on the same samples.
use super::{Coverage, Instance, Pixel, Rasteriser, point, validate, with_gpu};
use crate::{
    point_pool::tests::read_buffer,
    render::test_support::raster::Frame,
    render::test_support::tiling::{
        Kernels, RECORD, SIDE, TILES, Tiled,
        compact::{
            BLOCK, Compact, ENTRIES, OFFSETS, Rejection, SCAN, SHADE, SOURCE, THREADS, TOTALS,
            budget, compare,
            regions::{SIDE_PX, TwoLevel},
            words,
        },
        scratch, tile_grid,
    },
};
use bevy::prelude::*;

#[test]
fn mask_budget_includes_the_last_partial_word() {
    let grid = UVec2::new(2, 3);
    assert_eq!(scratch(grid, 32, 1024), Some((24, 768)));
    assert_eq!(scratch(grid, 33, 1024), Some((48, 792)));
    assert_eq!(scratch(grid, 33, 791), None);
    assert_eq!(scratch(UVec2::splat(256), 2_009, 1_048_576), None);
}

#[test]
fn tile_layout_matches_the_budget() {
    let module = validate(TILES, None).unwrap();
    for (name, size) in [
        ("bin_points", [128, 1, 1]),
        ("shade_tiles", [SIDE, SIDE, 1]),
    ] {
        let entry = module.entry_points.iter().find(|e| e.name == name).unwrap();
        assert_eq!(entry.workgroup_size, size);
    }
    let mut strides = Vec::new();
    for (_, var) in module.global_variables.iter() {
        if let Some(binding) = &var.binding
            && matches!(binding.binding, 4 | 5)
            && let naga::TypeInner::Array { stride, .. } = module.types[var.ty].inner
        {
            strides.push(u64::from(stride));
        }
    }
    assert_eq!(strides, [RECORD; 2]);
}

#[test]
fn compact_layout_and_limits() {
    let module = validate(SOURCE, None).unwrap();
    for (i, name) in ENTRIES.iter().enumerate() {
        let entry = module
            .entry_points
            .iter()
            .find(|e| e.name == *name)
            .unwrap();
        let expected = match i {
            TOTALS => [1, 1, 1],
            SCAN | OFFSETS => [BLOCK, 1, 1],
            SHADE => [SIDE, SIDE, 1],
            _ => [THREADS, 1, 1],
        };
        assert_eq!(entry.workgroup_size, expected);
    }
    for name in [
        "count_regions",
        "fill_regions",
        "count_children",
        "fill_children",
    ] {
        let entry = module.entry_points.iter().find(|e| e.name == name).unwrap();
        let expected = if name.ends_with("children") {
            [SIDE, SIDE, 1]
        } else {
            [THREADS, 1, 1]
        };
        assert_eq!(entry.workgroup_size, expected);
    }
    assert_eq!(
        budget(257, 33, 1024, 4096),
        Some([792, 1028, 2056, 8, 4, 4096])
    );
    assert_eq!(budget(257, 33, 1024, 4095), None);
    assert_eq!(budget(257, 33, 0, 4096), None);
    assert_eq!(budget(u32::MAX, 33, 1, u64::from(u32::MAX)), None);
}

#[test]
fn partial_edges_are_counted_before_buffer_limits() {
    // One pixel past either edge needs another tile. Include the corner
    // in both the 8 px fine grid and the 64 px region grid.
    let size = UVec2::splat(SIDE_PX + 1);
    let fine = tile_grid(size, SIDE);
    assert_eq!(fine, UVec2::splat(9));
    assert_eq!(tile_grid(size, SIDE_PX), UVec2::splat(2));
    assert_eq!(scratch(fine, 1, 324), Some((324, 24)));
    assert_eq!(scratch(fine, 1, 323), None);
    let tiles = fine.element_product();
    assert_eq!(
        budget(tiles, 1, tiles, 648),
        Some([24, 324, 648, 4, 4, 324])
    );
    assert_eq!(budget(tiles, 1, tiles, 647), None);
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn tile_edges_and_rank_boundaries() {
    with_gpu(|gpu| {
        let first = vec![point(0); 33];
        let mut second = vec![point(0); 31];
        second[30].color = LinearRgba::BLACK;
        let mut back = Instance::new(0..33);
        back.world.w_axis = Vec4::new(-1.05, 0., 0.5, 1.);
        back.outline = Some((-Vec3::Z * 0.1, 0xff00_00ff));
        let mut front = Instance::new(0..31);
        front.page = 1;
        front.world.w_axis = Vec4::new(-0.1, 0., 0.5, 1.);
        for samples in [1, 4] {
            let renderer = Rasteriser::on_device(
                Coverage::Billboards {
                    samples,
                    right: Vec3::X,
                    up: Vec3::Y,
                },
                false,
                gpu.clone(),
            );
            let kernels = Kernels::new(&renderer);
            let frame = renderer.prepare(
                UVec2::new(35, 19),
                Mat4::IDENTITY,
                &[&first, &second],
                &[back.clone(), front.clone()],
            );
            let expected = renderer.verified(&frame);
            for owner in [0, 33, 66, 97] {
                assert!(expected.iter().any(|p| p.owner == owner), "missing {owner}");
            }
            let tiled = kernels.prepare(&renderer, &frame);
            kernels.check(&renderer, &frame, &tiled, &expected);
            check_edges(&renderer, &frame, &tiled, &expected);
        }
    });
}

fn check_edges(renderer: &Rasteriser, frame: &Frame, dense: &Tiled, expected: &[Pixel]) {
    let compact = Compact::new(renderer);
    let lists = compact.prepare(renderer, frame, 2048);
    for _ in 0..3 {
        compare(renderer, &compact, frame, &lists, expected);
        lists.audit(&renderer.gpu, "edges", Some(dense));
    }
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn compact_empty_stack_and_rejections() {
    with_gpu(|gpu| {
        let renderer = Rasteriser::on_device(
            Coverage::Billboards {
                samples: 4,
                right: Vec3::X,
                up: Vec3::Y,
            },
            false,
            gpu,
        );
        let gpu = &renderer.gpu;
        let compact = Compact::new(&renderer);
        let points = vec![point(0); 257];
        // 257 tiles exercise both sides of a workgroup boundary. All points
        // land inside the same tile, including a tail workgroup of one rank.
        let mut draw = Instance::new(0..points.len());
        draw.world.w_axis = Vec4::new(0., 0., 0.5, 1.);
        let view = Mat4::from_scale(Vec3::new(2. / 2056., 0.25, 1.));
        let make = |d| renderer.prepare(UVec2::new(2056, 8), view, &[&points], &[d]);
        let frame = make(draw.clone());
        let lists = compact.prepare(&renderer, &frame, 257);
        let reference = renderer.verified(&frame);
        assert!(reference.iter().any(|p| p.owner == 257));
        for _ in 0..3 {
            compare(&renderer, &compact, &frame, &lists, &reference);
            lists.audit(gpu, "one_tile", None);
            assert_eq!(words(gpu, &lists.cursors)[128], 257);
        }
        draw.world.w_axis.x = 5000.;
        let empty = make(draw);
        let blank = compact.prepare(&renderer, &empty, 1);
        compare(
            &renderer,
            &compact,
            &empty,
            &blank,
            &vec![Pixel::default(); reference.len()],
        );
        blank.audit(gpu, "empty", None);

        // First test capacity with real geometry. Then inject counts to force
        // overflow inside a block and between blocks without a huge allocation.
        let short = compact.prepare(&renderer, &frame, 256);
        for slot in [0, 1, 256] {
            for buffer in [&short.ids, &frame.winners, &frame.colors] {
                gpu.1.write_buffer(
                    buffer,
                    0,
                    &vec![0xcd; usize::try_from(buffer.size()).unwrap()],
                );
            }
            let mut encoder = gpu.0.create_command_encoder(&default());
            let error = if slot == 0 {
                compact.run(&mut encoder, &frame, &short, |_, _| {});
                Rejection::Capacity
            } else {
                let mut injected = [0u32; 257];
                injected[0] = u32::MAX;
                injected[slot] = 1;
                gpu.1
                    .write_buffer(&short.cursors, 0, bytemuck::cast_slice(&injected));
                encoder.clear_buffer(&short.status, 0, None);
                for i in SCAN..=SHADE {
                    compact.step(&mut encoder, &short, i);
                }
                Rejection::ScanOverflow
            };
            gpu.1.submit([encoder.finish()]);
            assert_eq!(short.result(gpu), Err(error));
            for buffer in [&short.ids, &frame.winners, &frame.colors] {
                assert!(read_buffer(gpu, buffer).iter().all(|v| *v == 0xcd));
            }
        }
    });
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn region_corners_stacks_and_capacity() {
    with_gpu(|gpu| {
        // A stack at (64,64) crosses four regions. One more square covers the
        // entire image, including the partial right and bottom regions.
        let mut points = vec![point(0); 258];
        points[256].color = LinearRgba::BLACK;
        let size = UVec2::new(139, 131);
        let mut stack = Instance::new(0..257);
        stack.world.w_axis = Vec4::new(-5.5, 1.5, 0.6, 1.);
        stack.outline = Some((-Vec3::Z * 0.1, 0xff00_00ff));
        let mut cover = Instance::new(257..258);
        cover.world.w_axis.z = 0.25;
        cover.widths = crate::SkinnedUniforms {
            point_size: 160.,
            ..default()
        }
        .dimensions()
        .unwrap()
        .packed_widths();
        let view = Mat4::from_scale(Vec3::new(2. / 139., 2. / 131., 1.));
        for samples in [1, 4] {
            let renderer = Rasteriser::on_device(
                Coverage::Billboards {
                    samples,
                    right: Vec3::X,
                    up: Vec3::Y,
                },
                false,
                gpu.clone(),
            );
            let flat = Compact::new(&renderer);
            let kernels = TwoLevel::new(&renderer, &flat);
            let frame = renderer.prepare(size, view, &[&points], &[stack.clone(), cover.clone()]);
            let expected = renderer.verified(&frame);
            assert!(expected.iter().all(|p| p.owner != 0));
            assert!(expected.iter().any(|p| p.owner == 257));
            let coarse_capacity = 514 * 4 + 9;
            let fine_capacity = 514 * 4 + 18 * 17;
            let lists = flat.prepare(&renderer, &frame, fine_capacity);
            let regions = kernels.prepare(&renderer, &frame, &lists, coarse_capacity);
            for _ in 0..3 {
                compare(&renderer, &flat, &frame, &lists, &expected);
                regions.check(&renderer, &kernels, &frame, &lists, &expected, "corner");
                assert_eq!(
                    words(&renderer.gpu, &regions.bins.cursors)
                        .iter()
                        .sum::<u32>(),
                    coarse_capacity
                );
                assert_eq!(
                    words(&renderer.gpu, &lists.cursors).iter().sum::<u32>(),
                    fine_capacity
                );
            }
            for (n, m) in [
                (coarse_capacity - 1, fine_capacity),
                (coarse_capacity, fine_capacity - 1),
            ] {
                let fine = flat.prepare(&renderer, &frame, m);
                let limited = kernels.prepare(&renderer, &frame, &fine, n);
                assert_eq!(
                    limited.execute(&renderer.gpu, &kernels, &frame, &fine),
                    Err(Rejection::Capacity)
                );
                for buffer in [&fine.ids, &frame.winners, &frame.colors] {
                    assert!(
                        read_buffer(&renderer.gpu, buffer)
                            .iter()
                            .all(|v| *v == 0xcd)
                    );
                }
                if n < coarse_capacity {
                    assert!(
                        read_buffer(&renderer.gpu, &limited.bins.ids)
                            .iter()
                            .all(|v| *v == 0xcd)
                    );
                }
            }
        }
    });
}
