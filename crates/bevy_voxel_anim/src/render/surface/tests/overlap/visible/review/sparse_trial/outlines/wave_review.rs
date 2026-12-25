//! Plan 38 Stage 6. Keep whole-effect timings separate from the replay
//! with timestamps between dispatches. No readback during either interval.
use super::*;

const PROBE: &str = include_str!("wave_review.wgsl");

#[test]
fn outline_lane_probe_validates() {
    let module = naga::front::wgsl::parse_str(PROBE).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

// Check the enabled device, even when the physical adapter supports waves.
pub(super) fn can_exchange(world: &World) -> bool {
    let enabled = world.resource::<RenderDevice>().wgpu_device().features();
    let waves = wgpu::Features::SUBGROUP;
    if std::env::var_os("RWR_OUTLINE_PORTABLE").is_some() {
        assert!(!enabled.intersects(
            waves | wgpu::Features::SUBGROUP_VERTEX | wgpu::Features::SUBGROUP_BARRIER
        ));
    }
    eprintln!("outline_subgroup,{}", enabled.contains(waves));
    enabled.contains(waves)
}

// Only a measurement of this dispatch. A future sharing kernel must check
// coordinates itself, even on a device that passed the probe.
pub(super) fn neighbours(world: &World) {
    let device = world.resource::<RenderDevice>();
    if !device
        .wgpu_device()
        .features()
        .contains(wgpu::Features::SUBGROUP)
    {
        eprintln!("neighbours,unsupported");
        return;
    }
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("outline lane mapping"),
        source: ShaderSource::Wgsl(PROBE.into()),
    });
    let kernel = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("outline lane mapping"),
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: default(),
        cache: None,
    });
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("outline neighbours"),
        size: 48 * 32 * 16,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(
        "outline neighbours",
        &kernel.get_bind_group_layout(0).into(),
        &BindGroupEntries::single(buffer.as_entire_binding()),
    );
    let mut encoder = device.create_command_encoder(&default());
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&kernel);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(3, 2, 1);
    }
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let rows = read::<[u32; 4]>(world, &buffer, buffer.size());
    let width = rows[0][1];
    // Dump the first workgroup in pixel order. Bits 0–3 report the original
    // neighbour mask and bits 6–7 report verified vertical partners.
    for y in 0..16 {
        let pixels = &rows[y * 48..y * 48 + 16];
        let lanes = pixels.iter().map(|r| (r[0], r[3] >> 8)).collect::<Vec<_>>();
        eprintln!("lane_map,{y},{lanes:?}");
    }
    let mut counts = [[0; 3]; 2];
    let mut partners = 0u32;
    for (i, &[leader, lanes, possible, shared]) in rows.iter().enumerate() {
        assert_eq!(lanes, width);
        let (x, y) = (i % 48, i / 48);
        let live = x < 35 && y < 31;
        for (bit, delta) in [-1, 1, -48, 48].into_iter().enumerate() {
            let j = i.wrapping_add_signed(delta);
            let (nx, ny) = (j % 48, j / 48);
            let valid = live && nx < 35 && ny < 31 && x.abs_diff(nx) + y.abs_diff(ny) == 1;
            assert_eq!(possible & (1 << bit) != 0, valid);
            let same = valid && (x / 16, y / 16, leader) == (nx / 16, ny / 16, rows[j][0]);
            let found = shared & (1 << bit) != 0;
            assert!(!found || same);
            if shared & (1 << (bit + 4)) != 0 {
                assert!(bit >= 2 && same);
                partners += 1;
            }
            let c = &mut counts[bit / 2];
            c[0] += u32::from(valid);
            c[1] += u32::from(same);
            c[2] += u32::from(found);
        }
    }
    eprintln!(
        "vertical_partner,{},{},{}",
        counts[1][0], counts[1][1], partners
    );
    for (axis, [valid, same, found]) in ["x", "y"].into_iter().zip(counts) {
        eprintln!("neighbours,{axis},{width},{valid},{same},{found}");
    }
}

#[derive(Clone, Copy)]
pub(super) struct Marks<'a> {
    pub(super) set: &'a wgpu::QuerySet,
    pub(super) start: u32,
}

pub(super) fn measure(
    world: &World,
    effect: &str,
    phases: &[&str],
    mut run: impl FnMut(&mut CommandEncoder, usize, Option<Marks<'_>>),
) {
    const SAMPLES: u32 = 48;
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    for detailed in [false, true] {
        let labels = if detailed { phases } else { &["total"][..] };
        let stride = u32::try_from(labels.len()).unwrap() + 1;
        let count = SAMPLES * stride;
        let set = device
            .wgpu_device()
            .create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("outline phases"),
                ty: wgpu::QueryType::Timestamp,
                count,
            });
        let result = device.create_buffer(&BufferDescriptor {
            label: Some("outline phase times"),
            size: u64::from(count) * 8,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        for frame in 0..12 + SAMPLES {
            let mut e = device.create_command_encoder(&default());
            let start = frame.saturating_sub(12) * stride;
            if frame >= 12 {
                e.write_timestamp(&set, start);
            }
            run(
                &mut e,
                frame as usize,
                (detailed && frame >= 12).then_some(Marks { set: &set, start }),
            );
            if frame >= 12 {
                e.write_timestamp(&set, start + stride - 1);
            }
            queue.submit([e.finish()]);
        }
        let mut e = device.create_command_encoder(&default());
        e.resolve_query_set(&set, 0..count, &result, 0);
        queue.submit([e.finish()]);
        let values = read::<u64>(world, &result, result.size());
        for (index, row) in values.chunks_exact(stride as usize).enumerate() {
            for (label, pair) in labels.iter().zip(row.windows(2)) {
                let ticks = u32::try_from(pair[1] - pair[0]).unwrap();
                let ns = f64::from(ticks) * f64::from(queue.get_timestamp_period());
                eprintln!("effect_ns,{effect},{label},{index},{ns}");
            }
        }
    }
}
