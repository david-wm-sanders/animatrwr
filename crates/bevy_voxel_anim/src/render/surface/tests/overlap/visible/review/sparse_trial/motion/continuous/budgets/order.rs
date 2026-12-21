//! Profile manual gathers and composition on their own command encoders.
//! The Bevy diagnostic scope ends before either submission. Keep all query
//! resolves and CPU maps after the final frame of each block.
use super::*;

const WARMUP: u8 = 12;
const SAMPLES: u8 = 48;
const QUERIES: u32 = SAMPLES as u32 * 4;

pub(super) struct Markers<'a> {
    set: &'a wgpu::QuerySet,
    base: u32,
    start: Instant,
    splits: [std::cell::Cell<f64>; 3],
}

impl Markers<'_> {
    pub fn split(&self, index: usize) {
        self.splits[index].set(self.start.elapsed().as_secs_f64() * 1000.);
    }

    pub fn write(&self, encoder: &mut CommandEncoder, offset: u32) {
        encoder.write_timestamp(self.set, self.base + offset);
    }
}

fn queries(world: &World) -> wgpu::QuerySet {
    let gpu = world.resource::<RenderDevice>().wgpu_device();
    assert!(
        gpu.features().contains(
            WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS
        )
    );
    gpu.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("surface pass boundaries"),
        ty: wgpu::QueryType::Timestamp,
        count: QUERIES,
    })
}

fn report_gpu(world: &World, set: &wgpu::QuerySet, label: &str) {
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let size = u64::from(QUERIES) * 8;
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("surface timestamps"),
        size,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.resolve_query_set(set, 0..QUERIES, &buffer, 0);
    queue.submit([encoder.finish()]);
    let stamps = readback::Reader::new(world, size).values::<u64>(world, &buffer, size);
    assert_eq!(stamps.len(), QUERIES as usize);
    let period = f64::from(queue.get_timestamp_period());
    assert!(period > 0.);
    for (offset, name) in [(0, "gather_gpu_ms"), (2, "order_gpu_ms")] {
        let mut times: Vec<_> = stamps
            .chunks_exact(4)
            .map(|s| {
                assert!(
                    s[offset + 1] > s[offset],
                    "missing or invalid GPU timestamp"
                );
                f64::from(u32::try_from(s[offset + 1] - s[offset]).unwrap()) * period / 1e6
            })
            .collect();
        report(name, label, &mut times);
    }
}

fn window(
    app: &mut App,
    trial: &ComparisonPipelines,
    guard: &mut supervision::Guard,
    mut view: ViewPool,
    block: usize,
    profile: bool,
    subject: Workload,
) -> Vec<Option<(u32, u32)>> {
    let label = format!("{block},{}", view.format.stride());
    let world = app.sub_app(RenderApp).world();
    let set = profile.then(|| queries(world));
    let mut times = Vec::with_capacity(usize::from(SAMPLES));
    let mut slots = Vec::with_capacity(usize::from(SAMPLES));
    let mut begin = None;
    let mut phases: [Vec<f64>; 5] = default();
    for step in 0..WARMUP + SAMPLES {
        if step == WARMUP {
            begin = Some((unix_ms(), view.retries, view.allocations));
        }
        let start = Instant::now();
        let fades = pose(app, subject, step);
        let updated = start.elapsed().as_secs_f64() * 1000.;
        let marks = set.as_ref().filter(|_| step >= WARMUP).map(|set| Markers {
            set,
            base: u32::from(step - WARMUP) * 4,
            start,
            splits: default(),
        });
        let result = trial
            .render(app, &mut view, &fades, false, marks.as_ref())
            .unwrap();
        if step >= WARMUP {
            let total = start.elapsed().as_secs_f64() * 1000.;
            times.push(total);
            slots.push(result.tiles);
            if let Some(m) = marks {
                let [prepared, gathered, ordered] = m.splits.map(std::cell::Cell::into_inner);
                for (bucket, value) in phases.iter_mut().zip([
                    updated,
                    prepared - updated,
                    gathered - prepared,
                    ordered - gathered,
                    total - ordered,
                ]) {
                    bucket.push(value);
                }
            }
        }
        guard.progress(driver::completed(app), false).unwrap();
    }
    let (first, retries, allocations) = begin.unwrap();
    assert_eq!(
        view.retries, retries,
        "unexpected replay during measurement"
    );
    assert_eq!(
        view.allocations, allocations,
        "allocation changed during measurement"
    );
    eprintln!("window_ms,{label},{first},{}", unix_ms());
    if let Some(set) = set {
        report_gpu(app.sub_app(RenderApp).world(), &set, &label);
        for (name, mut values) in ["update", "prepare", "gather_wait", "order_wait", "release"]
            .into_iter()
            .zip(phases)
        {
            report(name, &label, &mut values);
        }
    } else {
        report("serial_ms", &label, &mut times);
    }
    stats(app, &view, &label, "order", times.len());
    slots
}

// Align the CPU window with an external clock log. Elapsed times use Instant.
fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

fn tile_capacity(bytes: u64, format: WinnerFormat) -> u32 {
    let stride = u64::from(SIDE * SIDE) * 4 * format.stride();
    assert!(bytes > 0 && bytes.is_multiple_of(stride));
    u32::try_from(bytes / stride).unwrap()
}

#[test]
fn two_hd_layers_share_capacity_without_spare_tiles() {
    let shaded = tile_capacity(265_420_800, WinnerFormat::Shaded);
    let compact = tile_capacity(145_981_440, WinnerFormat::DepthOwner);
    assert_eq!(shaded, 64_800);
    assert_eq!(compact, grow(shaded));
    assert_eq!(shaded.min(compact), 2 * (1920 / SIDE) * (1080 / SIDE));
}

// Equal byte limits in verification. In timing, compare actual reserved
// slots and demand on every update. A dense fallback invalidates the pair.
#[test]
#[ignore = "supervised matched sparse capacities, one scene and size per process"]
fn matched_slots() {
    let label = supervised_case();
    let (name, size) = label
        .strip_prefix("matched,")
        .unwrap()
        .split_once(',')
        .unwrap();
    let (subject, size) = workload(name, size).expect("unsupported comparison");
    let profile = std::env::var_os("RWR_SURFACE_GPU").is_some();
    let (mut app, camera) = scenario(subject);
    supervision::admit(&mut app, &label).unwrap();
    if size == uhd::SIZE_4K {
        uhd::preflight(&app, false);
    }
    resize_view(&mut app, camera, size);
    let a = WinnerFormat::Shaded;
    let b = WinnerFormat::DepthOwner;
    let mut capacity = u32::MAX;
    {
        let trial = ComparisonPipelines::new(&app, size);
        let mut expected = vec![None; if subject == Workload::Grid { 12 } else { 1 }];
        for format in [a, b] {
            let mut view = APPROVED.pool(&mut app, format);
            assert!(verify(
                &mut app,
                &trial,
                &mut view,
                subject,
                &mut expected,
                &format!("middle,{}", format.stride())
            ));
            // The wider format can lose its 10% spare tiles to the byte
            // ceiling. Use the smaller actual allocation, excluding directory.
            let bytes = view
                .retained
                .as_ref()
                .expect("sparse verification")
                .buffer
                .size();
            capacity = capacity.min(tile_capacity(bytes, format));
        }
    }
    supervision::admit_timing(&mut app, &label).unwrap();
    let trial = ComparisonPipelines::new(&app, size);
    app.update();
    memory_readings(&mut app, "before");
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    let mut reference = None;
    // Balance order. Keep both byte ceilings and the same starting capacity.
    for (i, format) in [a, b, b, a].into_iter().enumerate() {
        let mut view = APPROVED.pool(&mut app, format);
        view.requested = capacity;
        let slots = window(&mut app, &trial, &mut guard, view, i, profile, subject);
        let tiles: Vec<_> = slots
            .into_iter()
            .map(|t| t.expect("dense fallback"))
            .collect();
        assert_eq!(
            reference.get_or_insert_with(|| tiles.clone()),
            &tiles,
            "slot mismatch at block {i}"
        );
        assert!(tiles.iter().all(|&(_, c)| c == capacity));
        let occupied: u64 = tiles.iter().map(|&(n, _)| u64::from(n)).sum();
        eprintln!(
            "matched_tiles,{i},{},{capacity},{occupied},{}",
            format.stride(),
            tiles.len()
        );
    }
    app.sub_app_mut(RenderApp).insert_resource(guard);
    memory_readings(&mut app, "after");
    driver::summary(&mut app, &label).unwrap();
}

fn options(label: &str) -> Option<(UVec2, bool, bool)> {
    let (order, size) = label.strip_prefix("order,")?.split_once(',')?;
    let (reverse, local) = match order {
        "forward" => (false, true),
        "reverse" => (true, true),
        "exact" => (true, false),
        _ => return None,
    };
    let (_, size) = case(&format!("budget,grid,{size}"))?;
    Some((size, reverse, local))
}

#[test]
#[ignore = "supervised Vulkan format order and pass isolation"]
fn investigate_order() {
    let label = supervised_case();
    let (mode, base) = label.split_once(',').unwrap();
    let (resize, attachments) = match mode {
        "order" => (false, AttachmentMode::Fresh),
        "resized" => (true, AttachmentMode::Fresh),
        "reuse" => (true, AttachmentMode::Reuse),
        _ => panic!("expected order, resized or reuse"),
    };
    let (size, reverse, local) =
        options(&format!("order,{base}")).expect("forward|reverse|exact,small|1080|1440|4k");
    let profile = std::env::var_os("RWR_SURFACE_GPU").is_some();
    let (mut app, camera) = scenario(Workload::Grid);
    supervision::admit(&mut app, &label).unwrap();
    if size == uhd::SIZE_4K {
        uhd::preflight(&app, false);
    }
    resize_view(&mut app, camera, size);
    let mut formats = [WinnerFormat::Shaded, WinnerFormat::DepthOwner];
    let mut expected = [None; 12];
    {
        let trial = ComparisonPipelines::with_options(&app, size, local, attachments);
        for format in formats {
            let variants = if resize {
                &VARIANTS[..]
            } else {
                std::slice::from_ref(&APPROVED)
            };
            for &variant in variants {
                let mut pool = variant.pool(&mut app, format);
                assert!(verify(
                    &mut app,
                    &trial,
                    &mut pool,
                    Workload::Grid,
                    &mut expected,
                    &format!("{},{}", variant.name, format.stride())
                ));
            }
        }
    }
    if resize {
        assert_ne!(size, SMALL);
        for format in formats {
            round_trip(
                &mut app,
                camera,
                size,
                format,
                attachments,
                expected[0].unwrap(),
            );
        }
    }
    if reverse {
        formats.reverse();
    }
    supervision::admit_timing(&mut app, &label).unwrap();
    let trial = ComparisonPipelines::with_options(&app, size, local, attachments);
    app.update();
    memory_readings(&mut app, "before");
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    // Match the original 4 x 60 updates per format at constant caps.
    for (i, format) in formats
        .into_iter()
        .flat_map(|f| std::iter::repeat_n(f, 4))
        .enumerate()
    {
        let view = APPROVED.pool(&mut app, format);
        window(
            &mut app,
            &trial,
            &mut guard,
            view,
            i,
            profile,
            Workload::Grid,
        );
    }
    app.sub_app_mut(RenderApp).insert_resource(guard);
    memory_readings(&mut app, "after");
    driver::summary(&mut app, &label).unwrap();
}

#[test]
fn order_changes_only_the_requested_variable() {
    let size = UVec2::new(2560, 1440);
    assert_eq!(options("order,forward,1440"), Some((size, false, true)));
    assert_eq!(options("order,reverse,1440"), Some((size, true, true)));
    assert_eq!(options("order,exact,1440"), Some((size, true, false)));
    assert!(options("order,reverse,8k").is_none());
}
