//! 3E.5C. Compare the final blend scissor with the same full-size storage,
//! scan and MSAA resolve. One fixed camera and one mode per supervised process.
use super::*;

#[derive(Debug, Default, PartialEq)]
struct Coverage {
    occupied: usize,
    crowded: usize,
    disjoint: usize,
    peak: usize,
    spare: usize,
}

// A tile needs at least as many layers as its busiest sample. This is an
// optimistic bound, since a single layer assignment may have other conflicts.
fn coverage(layout: &Layout, samples: &[Winner], tile: u32) -> Coverage {
    let mut tracker = Tracker::new(layout.size, tile);
    for (draw, &[x0, y0, x1, y1, _, _, base, _]) in layout.words.iter().enumerate() {
        for y in y0..y1 {
            for x in x0..x1 {
                let first = base + 4 * ((y - y0) * (x1 - x0) + x - x0);
                for lane in 0..4 {
                    if samples[(first + lane) as usize][0] != (-1f32).to_bits() {
                        tracker.hit(u32::try_from(draw).unwrap(), x, y, lane);
                    }
                }
            }
        }
    }
    tracker.finish()
}

// Both sources visit every draw in order, so a tile only needs to
// remember the last draw it counted, even across readback boundaries.
struct Tracker {
    width: u32,
    side: u32,
    hits: Vec<u16>,
    tiles: Vec<(Option<u32>, usize, u16)>,
}

impl Tracker {
    fn new(viewport: UVec2, side: u32) -> Self {
        Self {
            width: viewport.x,
            side,
            hits: vec![0; viewport.element_product() as usize * 4],
            tiles: vec![
                (None, 0, 0);
                (viewport.x.div_ceil(side) * viewport.y.div_ceil(side)) as usize
            ],
        }
    }

    fn hit(&mut self, draw: u32, x: u32, y: u32, lane: u32) {
        let index = y / self.side * self.width.div_ceil(self.side) + x / self.side;
        let (last, layers, peak) = &mut self.tiles[index as usize];
        if *last != Some(draw) {
            *last = Some(draw);
            *layers += 1;
        }
        let n = &mut self.hits[(4 * (y * self.width + x) + lane) as usize];
        *n += 1;
        *peak = (*peak).max(*n);
    }

    fn finish(self) -> Coverage {
        let mut counts = Coverage::default();
        for (_, layers, peak) in self.tiles {
            counts.occupied += usize::from(layers > 0);
            counts.crowded += usize::from(layers > 1);
            counts.disjoint += usize::from(layers > 1 && peak == 1);
            counts.peak = counts.peak.max(layers);
            counts.spare += layers - usize::from(peak);
        }
        counts
    }
}

#[test]
fn distinct_msaa_lanes_can_share_a_tile_but_equal_lanes_cannot() {
    let layout = pack(
        [URect::new(1, 1, 2, 2); 2].into_iter(),
        UVec2::new(3, 3),
        128,
    )
    .unwrap();
    assert_eq!(layout.bounds(), URect::new(1, 1, 2, 2));
    let mut samples = [[(-1f32).to_bits(), 0, 0, 0]; 8];
    samples[0][0] = 0;
    samples[7][0] = 0;
    assert_eq!(
        coverage(&layout, &samples, 4),
        Coverage {
            occupied: 1,
            crowded: 1,
            disjoint: 1,
            peak: 2,
            spare: 1
        }
    );
    samples[4][0] = 0;
    assert_eq!(
        coverage(&layout, &samples, 4),
        Coverage {
            occupied: 1,
            crowded: 1,
            disjoint: 0,
            peak: 2,
            spare: 0
        }
    );
}

// Reuse the dense readback already required for motion parity. Count the
// accepted sparse pose once, excluding the earlier dense retry on overflow.
pub(super) fn report_motion(
    size: UVec2,
    masks: impl Iterator<Item = ([u32; 3], u64)>,
    tile: u32,
    used: u32,
    step: Option<u8>,
) {
    let mut tracker = Tracker::new(size, tile);
    for ([draw, y, x], mut lanes) in masks {
        while lanes != 0 {
            let i = lanes.trailing_zeros();
            tracker.hit(draw, x * 4 + i / 4 % 4, y * 4 + i / 16, i % 4);
            lanes &= lanes - 1;
        }
    }
    let counts = tracker.finish();
    eprintln!(
        "motion_tiles,{}x{},{step:?},{counts:?},slots={used}",
        size.x, size.y
    );
}

fn restrict(app: &App, fixed: &mut Fixed) {
    let world = app.sub_app(RenderApp).world();
    let rect = fixed
        .scissor
        .expect("regional output requires the matching blend scissor");
    fixed.scratch.dispatch = Dispatch::new(world.resource(), &fixed.layout, rect);
    let groups = fixed
        .scratch
        .dispatch
        .as_ref()
        .map(|dispatch| dispatch.groups);
    eprintln!("dispatch,{rect:?},regional_groups={groups:?}");
}

fn verify_scissor(
    app: &mut App,
    camera: Entity,
    scan: Scan,
    tiles: (u32, u32),
    mode: &str,
    compact: bool,
) {
    let reference = fixture(app, Scan::Full, None);
    let reference = capture(app, camera, reference, false);
    assert!(reference.overlay.iter().any(|&b| b != 0));
    let full = fixture(app, scan, Some(tiles));
    let full = capture(app, camera, full, true);
    verify(&reference, &full, tiles.0);
    drop(full);
    let mut clipped = fixture(app, scan, Some(tiles));
    let rect = clipped.layout.bounds();
    clipped.scissor = Some(rect);
    configure(app, &mut clipped, mode);
    let clipped = capture(app, camera, clipped, compact);
    verify(&reference, &clipped, tiles.0);
    let counts = coverage(&reference.layout, &reference.winners, tiles.0);
    eprintln!("coverage,{rect:?},{counts:?},slots={}", clipped.slots[0]);
    clipped.save(mode);
}

fn configure(app: &App, fixed: &mut Fixed, mode: &str) {
    match mode {
        "region" => restrict(app, fixed),
        // Isolate switching to the same directory without skipping any gaps.
        "binned" => {
            fixed.scan = Scan::Tile16;
            restrict(app, fixed);
        }
        "listed" => fixed.scan = Scan::Listed16,
        "masked" => fixed.scan = Scan::Masked16,
        _ => {}
    }
}

// Time a rebuild separately. The stationary frame loop caches rectangles.
// The upload measures CPU buffer creation and initialisation, not GPU transfer.
fn layout_cost(app: &App, label: &str, tile: u32) {
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let view = world.get::<ExtractedView>(route.view).unwrap();
    let device = world.resource::<RenderDevice>();
    let limits = device.limits();
    let mut build = Vec::with_capacity(SAMPLES);
    let mut upload = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let mut layout = route.layout(app.world(), world, view);
        sparse::directory(&mut layout, tile, &limits).unwrap();
        let init = Instant::now();
        let rects = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("surface rectangle upload probe"),
            contents: bytemuck::cast_slice(&layout.words),
            usage: BufferUsages::STORAGE,
        });
        build.push(init.duration_since(start).as_secs_f64() * 1000.);
        upload.push(init.elapsed().as_secs_f64() * 1000.);
        drop(rects);
    }
    report("layout_cpu", label, &mut build);
    report("rect_upload_cpu", label, &mut upload);
}

fn check_path(app: &App, camera: Entity, path: Path, label: &str) {
    let status = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap();
    assert!(status.expected > 0);

    eprintln!(
        "control,{label},draws={},compacted={}",
        status.expected, status.compacted
    );
    if path == Path::Trial {
        assert_eq!(status.submitted(), 0);
        assert_eq!(
            app.sub_app(RenderApp)
                .world()
                .resource::<Route>()
                .draws
                .len(),
            status.expected
        );
    } else {
        assert_eq!(status.active(), Some(VoxelPath::ComputeIndirect));
        assert_eq!(status.submitted(), status.expected);
        assert_eq!(
            status.compacted as usize,
            if path == Path::High {
                status.expected
            } else {
                0
            }
        );
        assert!(!app.sub_app(RenderApp).world().contains_resource::<Route>());
    }
}

// Preserve the explicit hardware labels from the first comparison.
// The normal sparse modes now use the same direct indexed draw.
fn winner_mode(mode: &str) -> (&str, bool) {
    match mode {
        "hardware-region" => ("region", false),
        "hardware-masked" => ("masked", false),
        "compacted-region" => ("region", true),
        "compacted-masked" => ("masked", true),
        _ => (mode, false),
    }
}

#[test]
fn surface_visibility_is_opt_in_for_both_dispatches() {
    for mode in ["region", "masked"] {
        assert_eq!(winner_mode(mode), (mode, false));
        assert_eq!(winner_mode(&format!("hardware-{mode}")), (mode, false));
        assert_eq!(winner_mode(&format!("compacted-{mode}")), (mode, true));
    }
}

#[test]
#[ignore = "one supervised camera, path and measurement"]
fn surface_controls() {
    let label = supervised_case();
    let fields = label.split(',').collect::<Vec<_>>();
    let [name, resolution, mode, measurement] = fields[..] else {
        panic!("use scene,size,path,check|gpu|serial")
    };
    let (mode, compact) = winner_mode(mode);
    let pilot = resolution == "4k-pilot";
    let size = match resolution {
        "4k" | "4k-pilot" if uhd::allowed(name, mode, pilot) => uhd::SIZE_4K,
        "256" | "512" => UVec2::splat(resolution.parse().unwrap()),
        "odd" if measurement == "check" => UVec2::new(513, 387),
        "1080" => UVec2::new(1920, 1080),
        _ => panic!("unqualified size"),
    };
    let path = match mode {
        "medium" => Path::Medium,
        "high" => Path::High,
        "d6" if resolution == "512" => Path::Trial,
        "full" | "scissor" | "region" | "binned" | "listed" | "masked" => Path::Trial,
        "split" if measurement == "gpu" => Path::Trial,
        _ => panic!("unsupported control"),
    };
    let profile = measurement == "gpu";
    assert!(!pilot || profile);
    assert_eq!(profile, std::env::var_os("RWR_SURFACE_GPU").is_some());
    assert!(
        profile
            || measurement == "serial"
            || (measurement == "check"
                && matches!(mode, "scissor" | "region" | "binned" | "listed" | "masked"))
    );
    let (grid, z) = match name {
        "far" => (Scene::Single, Some(350.)),
        "close" => (Scene::Single, Some(60.)),
        other => (scene_storage(other, "8").unwrap().0, None),
    };
    let (mut app, camera, _) = scene(path, profile, grid);
    if let Some(z) = z {
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation
            .z = z;
    }
    if size == uhd::SIZE_4K {
        uhd::preflight(&app, mode == "masked");
    }
    resize_view(&mut app, camera, size);
    check_path(&app, camera, path, &label);
    let tile = if grid == Scene::Full { 4 } else { 8 };
    if size == uhd::SIZE_4K && path == Path::Trial {
        uhd::check_layout(&app, tile, mode == "masked");
    }
    let scan = scene_scan(grid);
    if measurement == "check" {
        supervision::admit(&mut app, &label).unwrap();
        let capacity = calibrate(&mut app, tile);
        verify_scissor(&mut app, camera, scan, (tile, capacity), mode, compact);
        driver::summary(&mut app, &label).unwrap();
        return;
    }
    supervision::admit_timing(&mut app, &label).unwrap();
    if path == Path::Trial {
        let mut fixed = if mode == "d6" {
            Fixed::new(&app, true)
        } else {
            let capacity = calibrate(&mut app, tile);
            fixture(&app, scan, Some((tile, capacity)))
        };
        let rect = fixed.layout.bounds();
        eprintln!(
            "blend,{rect:?},output={}",
            fixed.compositor.trial.output.size()
        );
        if matches!(mode, "scissor" | "region" | "binned" | "listed" | "masked") {
            fixed.scissor = Some(rect);
        }
        if compact {
            fixed.enable_compaction(&app);
        }
        eprintln!(
            "winner_visibility_bytes,{}",
            fixed.visibility.as_ref().map_or(0, |buffer| buffer.size())
        );
        configure(&app, &mut fixed, mode);
        if mode == "split" {
            app.sub_app_mut(RenderApp).insert_resource(SplitPasses);
        }
        app.sub_app_mut(RenderApp).insert_resource(fixed);
    }
    measure(&mut app, &label, path, profile, pilot);
    if profile && mode == "full" {
        layout_cost(&app, &label, tile);
    }
}

fn measure(app: &mut App, label: &str, path: Path, profile: bool, pilot: bool) {
    let (warmup, samples) = if pilot { (3, 8) } else { (60, SAMPLES) };
    let start = driver::completed(app);
    for _ in 0..warmup {
        app.update();
    }
    assert_eq!(driver::completed(app), start + warmup);
    let world = app.sub_app(RenderApp).world();
    if let Some(fixed) = world.get_resource::<Fixed>() {
        check_pool(world, fixed);
        if fixed.scan != Scan::Full {
            fixed
                .scan
                .directory(world.resource(), &fixed.layout)
                .unwrap()
                .report();
        }
    }
    driver::summary(app, "warmup").unwrap();
    memory_readings(app, "before");
    if profile {
        gpu(app, label, path, samples);
    } else {
        serial_latency(app, label, samples);
        driver::summary(app, label).unwrap();
    }
    memory_readings(app, "after");
    if path == Path::Trial {
        let fixed = take(app);
        check_pool(app.sub_app(RenderApp).world(), &fixed);
        fixed.report_tiles(label, samples);
    }
}
