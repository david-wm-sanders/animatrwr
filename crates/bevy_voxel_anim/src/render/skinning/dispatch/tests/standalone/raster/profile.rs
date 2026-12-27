//! One isolated GPU submission per sample. Prepare and verify outside the
//! interval. Replay the same posed centres for both depth strategies.
use super::*;
use bevy::{
    render::{RenderPlugin, render_resource::BufferDescriptor},
    window::ExitCondition,
};
use gpu_benchmark::supervision;

const MARKS: u32 = 6;
pub(super) const WARMUP: u32 = 12;
const SAMPLES: u32 = 48;

pub(super) fn supervised(gpu: &RenderResources) -> App {
    supervised_with(gpu, |_| {})
}

pub(super) fn supervised_with(gpu: &RenderResources, configure: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::diagnostic::DiagnosticsPlugin,
        bevy::input::InputPlugin,
        WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        },
        AssetPlugin::default(),
        RenderPlugin {
            render_creation: gpu.clone().into(),
            ..default()
        },
        ImagePlugin::default(),
        bevy::mesh::MeshPlugin,
        bevy::camera::CameraPlugin,
        bevy::light::LightPlugin,
        bevy::core_pipeline::CorePipelinePlugin,
        bevy::pbr::PbrPlugin::default(),
        bevy::gizmos::GizmoPlugin,
    ));
    configure(&mut app);
    let profile = app.is_plugin_added::<bevy::render::diagnostic::RenderDiagnosticsPlugin>();
    gpu_benchmark::install(&mut app, profile);
    while app.plugins_state() == bevy::app::PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app
}

// Change only the distribution of XY. All candidates tie so every point
// competes for ownership, even in the deliberately pathological hotspot.
fn fixture(renderer: &Rasteriser, side: i32, span: i32) -> Frame {
    use bevy_rwr_assets::VoxelPosition;
    let points: Vec<_> = (0..side * side)
        .map(|i| {
            let x = i % span - span / 2;
            let y = i / span % span - span / 2;
            VoxelPoint {
                position: VoxelPosition::new(x, y, 0).unwrap(),
                ..point(0)
            }
        })
        .collect();
    let mut draw = Instance::new(0..points.len());
    draw.world =
        Mat4::from_translation(Vec3::new(0., 0., 0.5)) * Mat4::from_scale(Vec3::splat(1. / 512.));
    let frame = renderer.prepare(UVec2::splat(1024), Mat4::IDENTITY, &[&points], &[draw]);
    for &packed in strategies(renderer) {
        let pixels = renderer.run(&frame, packed);
        assert_eq!(
            pixels.iter().filter(|p| p.owner != 0).count(),
            usize::try_from(span * span).unwrap()
        );
        for i in 0..span * span {
            let x = 512 + i % span - span / 2;
            let y = 512 - (i / span - span / 2);
            let last = side * side - span * span + i;
            assert_eq!(
                pixels[usize::try_from(y * 1024 + x).unwrap()],
                Pixel {
                    owner: u32::try_from(last + 1).unwrap(),
                    depth: 0.5,
                    color: u32::MAX
                }
            );
        }
    }
    frame
}

fn strategies(renderer: &Rasteriser) -> &'static [bool] {
    if renderer.packed.is_some() {
        &[false, true]
    } else {
        &[false]
    }
}

#[test]
#[ignore = "release GPU timestamp trial, run alone through supervise.py"]
fn profile_raster_contention() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let renderer = Rasteriser::new();
    let (device, queue) = (&renderer.gpu.0, &renderer.gpu.1);
    assert!(device.features().contains(
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    ));
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();

    let side = if std::env::var_os("RWR_RASTER_PILOT").is_some() {
        128
    } else {
        512
    };
    supervision::admit_timing(&mut app, "raster-contention").unwrap();
    let scenes = [("sparse", side), ("dense", side / 8), ("hotspot", 1)]
        .map(|(name, span)| (name, fixture(&renderer, side, span)));
    let methods = strategies(&renderer);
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
        // Rotate workloads and alternate split/packed to distribute clock drift.
        for offset in 0..scenes.len() {
            let (name, frame) = &scenes[(offset + step as usize) % scenes.len()];
            for pos in 0..methods.len() {
                let packed = methods[(pos + step as usize) % methods.len()];
                let mut encoder = device.create_command_encoder(&default());
                let mark = |encoder: &mut wgpu::CommandEncoder, index| {
                    if step >= WARMUP {
                        encoder.write_timestamp(
                            &queries,
                            u32::try_from(samples.len()).unwrap() * MARKS + index,
                        );
                    }
                };
                // The project control writes one word per point, always within
                // this 1024² image. Exclude it from clear-to-resolve totals.
                mark(&mut encoder, 0u32);
                renderer.dispatch(&mut encoder, frame, Phase::Project);
                mark(&mut encoder, 1);
                frame.clear(&mut encoder);
                mark(&mut encoder, 2);
                renderer.dispatch(
                    &mut encoder,
                    frame,
                    if packed { Phase::Packed } else { Phase::Depth },
                );
                mark(&mut encoder, 3);
                if !packed {
                    renderer.dispatch(&mut encoder, frame, Phase::Owner);
                }
                mark(&mut encoder, 4);
                renderer.dispatch(&mut encoder, frame, Phase::Resolve);
                mark(&mut encoder, 5);
                queue.submit([encoder.finish()]);
                // The synchronous app update drains the same device and reports progress.
                app.update();
                if step >= WARMUP {
                    samples.push((name, packed, step - WARMUP));
                }
            }
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
    assert_eq!(samples.len() * MARKS as usize, count as usize);
    let mut encoder = device.create_command_encoder(&default());
    encoder.resolve_query_set(&queries, 0..count, &result, 0);
    queue.submit([encoder.finish()]);
    let ticks = read_buffer(&renderer.gpu, &result);
    let scale = f64::from(queue.get_timestamp_period());
    eprintln!("raster_ns,points,scene,packed,frame,project,clear,depth,owner,resolve,total");
    for ((name, packed, step), chunk) in samples.iter().zip(ticks.as_chunks::<48>().0) {
        let t: [u64; 6] = bytemuck::pod_read_unaligned(chunk);
        let ns = |i: usize, j: usize| f64::from(u32::try_from(t[j] - t[i]).unwrap()) * scale;
        assert!(t.windows(2).all(|pair| pair[0] <= pair[1]) && t[5] > t[1]);
        eprintln!(
            "raster_ns,{},{name},{packed},{step},{},{},{},{},{},{}",
            side * side,
            ns(0, 1),
            ns(1, 2),
            ns(2, 3),
            if *packed { 0. } else { ns(3, 4) },
            ns(4, 5),
            ns(1, 5)
        );
    }
}
