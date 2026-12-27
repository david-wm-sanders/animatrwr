//! Matched 4x MSAA timings. Both variants consume the same frozen GPU skin
//! and write identical per-sample depth, owner and colour. Include all clears.
use super::super::profile::{WARMUP, supervised};
use super::*;
use crate::SkinnedUniforms;
use bevy::camera::CameraProjection;
use gpu_benchmark::supervision;

struct Case {
    name: &'static str,
    frame: Frame,
    tiled: Tiled,
}

// Integer centres on a regular grid. Stacking changes only XY, holding
// sample attempts, projected size and clipping fixed relative to spread.
fn grid(renderer: &Rasteriser, side: u16, cells: i16, width: f32, stacked: bool) -> Frame {
    use bevy_rwr_assets::VoxelPosition;
    let mut points = Vec::new();
    for y in 0..cells {
        for x in 0..cells {
            let mut voxel = point(0);
            if stacked {
                voxel.position = VoxelPosition::new(0, 0, 0).unwrap();
            } else {
                voxel.position = VoxelPosition::new(
                    i32::from(2 * x + 1 - cells),
                    i32::from(2 * y + 1 - cells),
                    0,
                )
                .unwrap();
            }
            points.push(voxel);
        }
    }
    let mut draw = Instance::new(0..points.len());
    let pitch = f32::from(side) / f32::from(cells);
    draw.world = Mat4::from_translation(Vec3::Z * 0.5) * Mat4::from_scale(Vec3::splat(pitch * 0.5));
    draw.widths = SkinnedUniforms {
        point_size: width,
        ..default()
    }
    .dimensions()
    .unwrap()
    .packed_widths();
    let scale = 2. / f32::from(side);
    renderer.prepare(
        UVec2::splat(u32::from(side)),
        Mat4::from_scale(Vec3::new(scale, scale, 1.)),
        &[&points],
        &[draw],
    )
}

pub(super) fn fixtures(renderer: &Rasteriser, pilot: bool) -> [(&'static str, Frame); 6] {
    let side = if pilot { 128u16 } else { 512 };
    let width = f32::from(side) / 8.;
    let viewport = UVec2::splat(u32::from(side));
    let (points, draw) = near_agent();
    let projection = PerspectiveProjection {
        fov: 45f32.to_radians(),
        aspect_ratio: 1.,
        near: 0.1,
        ..default()
    }
    .get_clip_from_view();
    let agent = |distance: f32| {
        renderer.prepare(
            viewport,
            projection * Mat4::from_translation(Vec3::new(0., -27.5, -distance)),
            &[&points],
            std::slice::from_ref(&draw),
        )
    };
    [
        ("small", grid(renderer, side, 8, 4., false)),
        ("spread", grid(renderer, side, 8, width, false)),
        ("stack", grid(renderer, side, 8, width, true)),
        ("giant", grid(renderer, side, 2, width * 4., false)),
        ("agent", agent(82.)),
        ("close", agent(32.)),
    ]
}

fn cases(renderer: &Rasteriser, kernels: &Kernels, pilot: bool) -> Vec<Case> {
    fixtures(renderer, pilot)
        .into_iter()
        .map(|(name, frame)| {
            let viewport = frame.size;
            let side = viewport.x;
            let tiled = kernels.prepare(renderer, &frame);
            let expected = renderer.verified(&frame);
            kernels.check(renderer, &frame, &tiled, &expected);
            let occupied = expected.iter().filter(|p| p.owner != 0).count();
            assert!(occupied > 0);
            let total = viewport.element_product() as usize * 4;
            match name {
                "spread" | "giant" => assert_eq!(occupied, total),
                "stack" => {
                    assert_eq!(occupied, total / 64);
                    assert!(expected.iter().all(|p| matches!(p.owner, 0 | 64)));
                }
                _ => {}
            }
            let hits: u32 = read_buffer(&renderer.gpu, &tiled.masks)
                .iter()
                .map(|v| v.count_ones())
                .sum();
            eprintln!(
                "tile_check,{name},{side},{occupied},{hits},{},{}",
                tiled.masks.size(),
                tiled.records.size()
            );
            Case { name, frame, tiled }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Method {
    Split,
    Packed,
    Tiles,
}

const MARKS: u32 = 3;
// Six scenes × three methods × 36 samples × three marks fit in 2048 queries.
const SAMPLES: u32 = 36;

#[test]
#[ignore = "release GPU timestamp trial, run alone through supervise.py"]
fn profile_billboard_tiles() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let renderer = Rasteriser::with_coverage(Coverage::Billboards {
        samples: 4,
        right: Vec3::X,
        up: Vec3::Y,
    });
    let kernels = Kernels::new(&renderer);
    let (device, queue) = (&renderer.gpu.0, &renderer.gpu.1);
    assert!(device.features().contains(
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    ));
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
    supervision::admit_timing(&mut app, "billboard-tiles").unwrap();
    let scenes = cases(&renderer, &kernels, pilot);
    let methods: &[Method] = if renderer.packed.is_some() {
        &[Method::Split, Method::Packed, Method::Tiles]
    } else {
        &[Method::Split, Method::Tiles]
    };
    let count = MARKS * SAMPLES * u32::try_from(scenes.len() * methods.len()).unwrap();
    let queries = device
        .wgpu_device()
        .create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count,
        });
    let result = device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(count) * 8,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut samples = Vec::new();
    for step in 0..WARMUP + SAMPLES {
        if step == WARMUP {
            supervision::boundary(&mut app, "before").unwrap();
        }
        for offset in 0..scenes.len() {
            let case = &scenes[(offset + step as usize) % scenes.len()];
            for pos in 0..methods.len() {
                let method = methods[(pos + step as usize) % methods.len()];
                let mut encoder = device.create_command_encoder(&default());
                let mark = |encoder: &mut wgpu::CommandEncoder, index: u32| {
                    if step >= WARMUP {
                        encoder.write_timestamp(
                            &queries,
                            u32::try_from(samples.len()).unwrap() * MARKS + index,
                        );
                    }
                };
                mark(&mut encoder, 0);
                match method {
                    Method::Tiles => {
                        kernels.bin(&mut encoder, &case.frame, &case.tiled);
                        mark(&mut encoder, 1);
                        kernels.shade(&mut encoder, &case.tiled);
                    }
                    Method::Split | Method::Packed => {
                        case.frame.clear(&mut encoder);
                        if matches!(method, Method::Packed) {
                            renderer.dispatch(&mut encoder, &case.frame, Phase::Packed);
                        } else {
                            renderer.dispatch(&mut encoder, &case.frame, Phase::Depth);
                            renderer.dispatch(&mut encoder, &case.frame, Phase::Owner);
                        }
                        mark(&mut encoder, 1);
                        renderer.dispatch(&mut encoder, &case.frame, Phase::Resolve);
                    }
                }
                mark(&mut encoder, 2);
                queue.submit([encoder.finish()]);
                app.update();
                if step >= WARMUP {
                    samples.push((case.name, method, step - WARMUP));
                }
            }
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
    report(&renderer, &queries, &result, &samples);
}

fn report(
    renderer: &Rasteriser,
    queries: &wgpu::QuerySet,
    result: &Buffer,
    samples: &[(&str, Method, u32)],
) {
    let (device, queue) = (&renderer.gpu.0, &renderer.gpu.1);
    let count = u32::try_from(samples.len()).unwrap() * MARKS;
    assert_eq!(count, queries.count());
    let mut encoder = device.create_command_encoder(&default());
    encoder.resolve_query_set(queries, 0..count, result, 0);
    queue.submit([encoder.finish()]);
    let ticks = read_buffer(&renderer.gpu, result);
    let scale = f64::from(queue.get_timestamp_period());
    eprintln!("tile_ns,scene,method,frame,prepare,finish,total");
    for ((name, method, step), chunk) in samples.iter().zip(ticks.as_chunks::<24>().0) {
        let [start, middle, end]: [u64; 3] = bytemuck::pod_read_unaligned(chunk);
        assert!(start <= middle && middle <= end && end > start);
        let ns = |ticks| f64::from(u32::try_from(ticks).unwrap()) * scale;
        eprintln!(
            "tile_ns,{name},{method:?},{step},{},{},{}",
            ns(middle - start),
            ns(end - middle),
            ns(end - start)
        );
    }
}
