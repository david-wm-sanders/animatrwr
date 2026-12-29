//! Check native subgroup operations and their portable fallback on separate devices.
use crate::{
    point_pool::tests::read_buffer,
    render::test_support::{
        raster::bind,
        shader::{compile, kernel, validate},
        supervised_with,
    },
};
use bevy::{
    prelude::default,
    render::{
        render_resource::BufferUsages,
        renderer::initialize_renderer,
        settings::{RenderResources, WgpuSettings},
    },
};
use gpu_benchmark::supervision;
use std::collections::{BTreeMap, BTreeSet};
use wgpu::Features;

const PROBE: &str = include_str!("subgroups.wesl");
const WAVE: &str = "WAVE";
const BARRIER: &str = "WAVE,BARRIER";
const WIDE: &str = "WAVE,WIDE";
type Report = [u32; 20];

#[test]
fn subgroup_probe_translates() {
    for variant in [None, Some(WAVE), Some(BARRIER), Some(WIDE)] {
        validate(PROBE, variant).unwrap_or_else(|err| panic!("{variant:?}: {err}"));
    }
    let portable = compile(PROBE, None, None).unwrap();
    assert!(!portable.contains("subgroup") && !portable.contains("u64"));
}

// Recover membership from the local ID broadcast by each wave. Sort by
// observed lane, never by local ID or a presumed hardware width.
fn verify(group: u32, rows: &[Report], variant: Option<&str>) -> BTreeSet<u32> {
    let size = u32::try_from(rows.len()).unwrap();
    let live = |i: u32| if group > size { i % 3 == 1 } else { i < group };
    let mut waves = BTreeMap::<u32, Vec<&Report>>::new();
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row[0] as usize, i);
        assert!(row[1] < row[2] && row[2] <= 128);
        waves.entry(row[3]).or_default().push(row);
    }
    let mut widths = BTreeSet::new();
    for (leader, mut wave) in waves {
        wave.sort_by_key(|r| r[1]);
        let width = wave[0][2];
        widths.insert(width);
        assert_eq!(wave[0][0], leader);
        assert!(wave.windows(2).all(|pair| pair[0][1] < pair[1][1]));
        let last = wave.last().unwrap()[0];
        let n = u32::try_from(wave.len()).unwrap();
        let valid = wave.iter().map(|r| r[0]).filter(|&i| live(i));
        let count = u32::try_from(valid.clone().count()).unwrap();
        let mask = valid.clone().fold(0, |bits, i| bits | (1 << (i % 32)));
        let winner = valid
            .clone()
            .map(|i| [0x8000_0000 + i % 3, i + 1])
            .max()
            .unwrap_or_default();
        let wide = if variant == Some(WIDE) {
            winner
        } else {
            [0; 2]
        };
        let mut counts = [0; 4];
        for i in valid {
            counts[i as usize % 4] += 1;
        }
        let mut ranks = [0; 4];
        let mut prefix = 0;
        for row in wave {
            let i = row[0];
            let key = i as usize % 4;
            let total = if i == 0 {
                u32::try_from((0..size).filter(|&j| live(j)).count()).unwrap()
            } else {
                0
            };
            let expected = [
                i,
                row[1],
                width,
                leader,
                n,
                count,
                u32::from(count > 0),
                u32::from(count == n),
                prefix,
                u32::from(live(i) && prefix == 0),
                last,
                mask,
                counts[key],
                ranks[key],
                count,
                total,
                winner[0],
                winner[1],
                wide[0],
                wide[1],
            ];
            assert_eq!(
                *row, expected,
                "{variant:?}, size {size}, group {group}, local {i}"
            );
            if live(i) {
                prefix += 1;
                ranks[key] += 1;
            }
        }
    }
    widths
}

fn exercise(gpu: &RenderResources, variant: Option<&str>, size: u32) -> BTreeSet<u32> {
    let source = PROBE.replace("const WIDTH = 128u", &format!("const WIDTH = {size}u"));
    let scope = gpu
        .0
        .wgpu_device()
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = kernel(gpu, &source, "probe", variant);
    if let Some(err) = bevy::tasks::block_on(scope.pop()) {
        assert!(matches!(variant, Some(WIDE | BARRIER)), "{err}");
        eprintln!("optional pipeline rejected {variant:?}: {err}");
        return BTreeSet::new();
    }
    let groups = size + 2;
    let output = gpu
        .0
        .create_buffer(&bevy::render::render_resource::BufferDescriptor {
            label: Some("Lane reports"),
            size: u64::from(size * groups) * size_of::<Report>() as u64,
            usage: BufferUsages::COPY_SRC | BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
    let group = bind(gpu, &pipeline, &[(0, &output)]);
    let mut encoder = gpu.0.create_command_encoder(&default());
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(groups, 1, 1);
    }
    gpu.1.submit([encoder.finish()]);
    let data = read_buffer(gpu, &output);
    let reports: Vec<Report> = data
        .as_chunks::<{ size_of::<Report>() }>()
        .0
        .iter()
        .map(|bytes| bytemuck::pod_read_unaligned(bytes))
        .collect();
    assert_eq!(reports.len(), (groups * size) as usize);
    let active: BTreeSet<_> = reports.iter().map(|row| row[4]).collect();
    let mut widths = BTreeSet::new();
    for (group, rows) in reports.chunks_exact(size as usize).enumerate() {
        widths.extend(verify(u32::try_from(group).unwrap(), rows, variant));
    }
    eprintln!(
        "verified,{variant:?},workgroup={size},widths={widths:?},executing={active:?},rows={}",
        reports.len()
    );
    widths
}

fn qualify(portable: bool) {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let optional = Features::SUBGROUP
        | Features::SUBGROUP_BARRIER
        | Features::SUBGROUP_VERTEX
        | Features::SHADER_INT64
        | Features::TEXTURE_INT64_ATOMIC
        | Features::SHADER_INT64_ATOMIC_ALL_OPS
        | Features::SHADER_INT64_ATOMIC_MIN_MAX;
    // Bevy's Functionality priority starts from the adapter's supported
    // features. Never force the optional bits through settings.features.
    let settings = WgpuSettings {
        disabled_features: portable.then_some(optional),
        ..default()
    };
    let gpu = bevy::tasks::block_on(initialize_renderer(
        settings.backends.unwrap(),
        None,
        &settings,
    ));
    let supported = gpu.3.features();
    let enabled = gpu.0.features();
    let info = &gpu.2;
    eprintln!(
        "adapter={:?}, DX12 compiler={:?}",
        gpu.3.get_info(),
        settings.dx12_shader_compiler
    );
    eprintln!(
        "supported={supported:?}\nenabled={enabled:?}\nlimits={:?}",
        gpu.0.limits()
    );
    for (label, bit) in [
        ("compute", Features::SUBGROUP),
        ("barrier", Features::SUBGROUP_BARRIER),
        ("int64", Features::SHADER_INT64),
    ] {
        eprintln!(
            "wave,{label},supported={},enabled={}",
            supported.contains(bit),
            enabled.contains(bit)
        );
    }
    assert!(supported.contains(enabled & optional));
    if portable {
        assert!(!enabled.intersects(optional));
    }
    let mut app = supervised_with(&gpu, |_| {});
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    supervision::admit_timing(&mut app, "subgroup-probe").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let native = enabled.contains(Features::SUBGROUP);
    let variant = native.then_some(WAVE);
    let widths = exercise(&gpu, variant, 128);
    if native {
        for width in widths {
            assert!((info.subgroup_min_size..=info.subgroup_max_size).contains(&width));
            for size in [width - 1, width, width + 1] {
                if (1..128).contains(&size) {
                    exercise(&gpu, variant, size);
                }
            }
        }
        if enabled.contains(Features::SUBGROUP_BARRIER) {
            exercise(&gpu, Some(BARRIER), 128);
        }
        // Vulkan additionally needs shaderSubgroupExtendedTypes. wgpu
        // exposes no independent guarantee for that device feature.
        if info.backend == wgpu::Backend::Dx12 && enabled.contains(Features::SHADER_INT64) {
            exercise(&gpu, Some(WIDE), 128);
        }
    }
    app.update();
    supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "run with tools/gpu-benchmark/supervise.py"]
fn qualify_native_waves() {
    qualify(false);
}

#[test]
#[ignore = "run with tools/gpu-benchmark/supervise.py"]
fn qualify_portable_waves() {
    qualify(true);
}
