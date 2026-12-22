//! Check the GPU tile directory against independent per-sample coverage.
//! Run the dense control and both tiled paths on the same inputs. Only the
//! verification path reads the directory or the resulting images back.
mod batch;
mod blend;
mod cost;
mod crossing;
mod overdraw;
mod scene;
mod shared;
mod sweep;
use super::*;

// The original square cases run in separate supervised processes.
// Limit the largest mesh binding to 1024² pixels × 4 lanes × 32 bytes.
#[derive(Clone, Copy, Debug)]
struct Grid {
    width: u32,
    height: u32,
    groups: u32,
    count: usize,
    samples: usize,
    nodes: usize,
    bytes: u64,
    scale: u32,
}

impl Grid {
    fn parse(label: &str, expected: &str) -> Option<Self> {
        let (name, width) = label.split_once(',').unwrap_or((label, "256"));
        if name != expected {
            return None;
        }
        let width = match width {
            "256" => SIZE,
            "512" => 512,
            "1024" => 1024,
            _ => return None,
        };
        Some(Self::new(width, width))
    }

    fn workgroups(self) -> [u32; 2] {
        [self.groups, self.height.div_ceil(SIDE)]
    }

    fn new(width: u32, height: u32) -> Self {
        let groups = width.div_ceil(SIDE);
        let samples = width * height * 4;
        Self {
            width,
            height,
            groups,
            count: (groups * height.div_ceil(SIDE)) as usize,
            samples: samples as usize,
            nodes: samples as usize,
            bytes: u64::from(samples) * 8,
            scale: width / SIZE,
        }
    }

    // Disjoint panes need at most one node per sample. The overdraw
    // fixture sizes the same pool for its deepest stack before admission.
    fn capacity(self, case: &Case) -> usize {
        if case.panes.is_empty() { 1 } else { self.nodes }
    }
}

#[test]
fn bounded_square_trials() {
    for (label, width) in [
        ("tiles", 256),
        ("tiles,256", 256),
        ("tiles,512", 512),
        ("tiles,1024", 1024),
    ] {
        let grid = Grid::parse(label, "tiles").unwrap();
        assert_eq!(grid.width, width);
        assert_eq!(grid.groups * SIDE, width);
        assert_eq!(grid.count * 64 * 4, grid.samples);
        assert_eq!(grid.bytes, u64::from(width).pow(2) * 32);
        assert!(grid.samples * size_of::<Node>() <= 128 * 1024 * 1024);
    }
    for label in ["tiles,0", "tile-cost,512", "tiles,1024,1", "tiles,2048"] {
        assert!(Grid::parse(label, "tiles").is_none());
    }
}

const MESH: u32 = 1 << 31;
const POISON: [u16; 4] = [0x7e00; 4];

struct Tiled<'a> {
    view: Resolve<'a>,
    grid: Grid,
    build_list: ComputePipeline,
    build_masks: ComputePipeline,
    scan_serial: ComputePipeline,
    scan_parallel: ComputePipeline,
    prefix: ComputePipeline,
    candidate: Dispatch,
    listed: ComputePipeline,
    direct: ComputePipeline,
    bins: Buffer,
    blend: blend::Blend,
    crossing: Option<crossing::Variant>,
}

struct Inputs {
    panes: Buffer,
    order: Vec<u32>,
    background: Vec4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dispatch {
    Dense,
    Listed,
    Direct,
    Serial,
    Parallel,
    Scatter,
}

impl Dispatch {
    // Keep the existing case labels for the fragment-marked controls.
    fn comparison(label: &str) -> (Self, &str) {
        match label.split_once('-') {
            Some(("serial", case)) => (Self::Serial, case),
            Some(("parallel", case)) => (Self::Parallel, case),
            _ => (Self::Direct, label),
        }
    }

    const fn directory_words(self, grid: Grid) -> u32 {
        let tiles = grid.groups * grid.height.div_ceil(SIDE);
        match self {
            Self::Dense => 0,
            Self::Listed => tiles + 1 + tiles,
            Self::Scatter => 2 * tiles,
            Self::Direct | Self::Serial | Self::Parallel => tiles,
        }
    }
}

#[derive(Clone)]
struct Work {
    // Sort comparisons share all buffers. Record comparisons also swap
    // the capture pipeline and node allocation, keeping heads and output.
    direct: ComputePipeline,
    packed: Option<RenderPipeline>,
    // A shared coverage mask uses one head per pixel. Directory creation
    // and the final blend must both use the shorter prefix.
    pixel: Option<(ComputePipeline, RenderPipeline)>,
    lists: (Buffer, Buffer),
    output: Buffer,
    dispatch: Dispatch,
}

struct Results {
    attempts: usize,
    dense: Vec<[u16; 4]>,
    sparse: Vec<[u16; 4]>,
    masks: Vec<u32>,
    raw: Vec<[u16; 4]>,
}

// Untimed validation. Reservation order is arbitrary, but every nonempty
// tile must own a disjoint span and all samples must partition the pool.
fn check_spans(count: u32, starts: &[u32], masks: &[u32], ends: &[u32]) {
    let mut spans = Vec::new();
    assert_eq!(starts.len(), masks.len() * 256);
    assert_eq!(ends.len(), masks.len());
    for ((tile, &mask), &end) in starts.as_chunks::<256>().0.iter().zip(masks).zip(ends) {
        if mask & MESH == 0 {
            assert_eq!(end, 0);
            assert!(tile.iter().all(|&x| x == 0));
        } else {
            assert!(tile.is_sorted() && tile[255] <= end && tile[0] < end);
            spans.push((tile[0], end));
        }
    }
    spans.sort_unstable();
    let mut cursor = 0;
    for (start, end) in spans {
        assert_eq!(cursor, start);
        cursor = end;
    }
    assert_eq!(cursor, count);
}

fn directory(words: &[u32], dispatch: Dispatch, grid: Grid) -> &[u32] {
    assert_eq!(
        words.len(),
        1 + grid.samples + dispatch.directory_words(grid) as usize
    );
    let (masks, tail) = words[1 + grid.samples..].split_at(grid.count);
    if dispatch == Dispatch::Scatter {
        check_spans(words[0], &words[1..=grid.samples], masks, tail);
    }
    if dispatch != Dispatch::Listed {
        return masks;
    }
    let count = tail[0] as usize;
    assert!(count <= grid.count);
    let mut seen = vec![false; grid.count];
    for &id in &tail[1..=count] {
        assert!(
            !std::mem::replace(&mut seen[id as usize], true),
            "duplicate tile {id}"
        );
    }
    for (id, &mask) in masks.iter().enumerate() {
        assert_eq!(seen[id], mask != 0, "tile {id}");
    }
    masks
}

impl<'a> Tiled<'a> {
    fn new(app: &'a App, grid: Grid, candidate: Dispatch) -> Self {
        Self::with_targets(app, grid, candidate, Targets::Private)
    }

    fn with_targets(app: &'a App, grid: Grid, candidate: Dispatch, targets: Targets) -> Self {
        let view = Resolve::new(app, targets);
        assert_eq!(view.layout.size, UVec2::new(grid.width, grid.height));
        let device = view.world.resource::<RenderDevice>();
        assert!(
            view.layout.words.len() <= 31,
            "reserve bit 31 for mesh coverage"
        );
        let bins = Scan::Tile8
            .directory(device, &view.layout)
            .unwrap()
            .upload(device)
            .buffer;
        let target = (targets == Targets::Camera).then(|| {
            view.world
                .get::<bevy::render::view::ViewTarget>(view.world.resource::<Route>().view)
                .unwrap()
        });
        Self {
            view,
            grid,
            build_list: pipeline(device, "build_tiles"),
            build_masks: pipeline(device, "build_masks"),
            scan_serial: pipeline(device, "scan_serial"),
            scan_parallel: pipeline(device, "scan_parallel"),
            prefix: pipeline(device, "prefix_tiles"),
            candidate,
            listed: pipeline(device, "resolve_tiles"),
            direct: pipeline(device, "resolve_direct"),
            bins,
            blend: blend::Blend::new(device, grid.width, target),
            crossing: None,
        }
    }

    fn build_directory(
        &self,
        encoder: &mut CommandEncoder,
        heads: &Buffer,
        build: &ComputePipeline,
        dispatch: Dispatch,
    ) {
        let scratch = &self.view.scratch;
        let device = self.view.world.resource::<RenderDevice>();
        let group = device.create_bind_group(
            "union of mesh and cloud tiles",
            &build.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (5, heads.as_entire_binding()),
                (6, &self.view.mesh.opaque),
                (7, scratch.rects.as_entire_binding()),
                (10, self.bins.as_entire_binding()),
                (11, scratch.pool.as_ref().unwrap().slots.as_entire_binding()),
            )),
        );
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(build);
        pass.set_bind_group(0, &*group, &[]);
        let mut groups = self.grid.workgroups();
        if !matches!(dispatch, Dispatch::Parallel | Dispatch::Scatter) {
            groups = groups.map(|n| n.div_ceil(8));
        }
        pass.dispatch_workgroups(groups[0], groups[1], 1);
    }

    // Freeze the common cloud gather and opaque depth before either variant.
    fn prepare(&self, case: &Case, with_clouds: bool) -> Inputs {
        let view = &self.view;
        let world = view.world;
        let device = world.resource::<RenderDevice>();
        let queue = world.resource::<RenderQueue>();
        let mesh = &view.mesh;
        let order: Vec<_> = self.crossing.as_ref().map_or_else(
            || (0..u32::try_from(case.panes.len()).unwrap()).collect(),
            |variant| variant.order.to_vec(),
        );
        // Keep a valid storage binding when no mesh draw participates.
        let dummy = [Pane::full([0.; 2], Vec3::ZERO)];
        let panes = mesh.scene(
            if order.is_empty() { &dummy } else { case.panes },
            case.opaque,
        );
        let mut encoder = device.create_command_encoder(&default());
        let frame = self.frame();
        if let Some(kernel) = self.crossing.as_ref().and_then(|v| v.compute.as_ref()) {
            assert!(with_clouds);
            crossing::raster(&frame, &mut encoder, kernel);
        } else if with_clouds {
            frame.gather_with(
                &mut encoder,
                &view.gather.gather,
                Gather::Batched,
                None,
                None,
            );
        } else {
            // Simulate an empty gather on the retained two-draw fixture.
            let slots = &view.scratch.pool.as_ref().unwrap().slots;
            let mut empty = vec![u32::MAX; usize::try_from(slots.size() / 4).unwrap()];
            empty[0] = 0;
            queue.write_buffer(slots, 0, bytemuck::cast_slice(&empty));
        }
        queue.submit([encoder.finish()]);
        Inputs {
            panes,
            order,
            background: case.background,
        }
    }

    fn record(
        &self,
        encoder: &mut CommandEncoder,
        inputs: &Inputs,
        work: &Work,
        mut boundary: impl FnMut(&mut CommandEncoder),
    ) {
        let view = &self.view;
        let (kernel, build, groups) = match work.dispatch {
            Dispatch::Dense => (&view.kernel, None, self.grid.workgroups()),
            Dispatch::Listed => (&self.listed, Some(&self.build_list), [64, 1]),
            Dispatch::Direct => (
                &work.direct,
                Some(&self.build_masks),
                self.grid.workgroups(),
            ),
            Dispatch::Serial => (
                &work.direct,
                Some(&self.scan_serial),
                self.grid.workgroups(),
            ),
            Dispatch::Scatter => (&work.direct, Some(&self.prefix), self.grid.workgroups()),
            Dispatch::Parallel => (
                &work.direct,
                Some(&self.scan_parallel),
                self.grid.workgroups(),
            ),
        };
        let (heads, nodes) = &work.lists;
        let output = &work.output;
        view.mesh.capture(
            encoder,
            &inputs.panes,
            &inputs.order,
            &work.lists,
            if let Some(pipeline) = &work.packed {
                gpu::Capture::Packed(pipeline)
            } else {
                match work.dispatch {
                    Dispatch::Scatter => gpu::Capture::Count,
                    Dispatch::Listed | Dispatch::Direct => gpu::Capture::Marked,
                    _ => gpu::Capture::Lists,
                }
            },
        );
        boundary(encoder);
        if let Some(build) = build {
            self.build_directory(
                encoder,
                heads,
                work.pixel.as_ref().map_or(build, |p| &p.0),
                work.dispatch,
            );
            boundary(encoder);
            if work.dispatch == Dispatch::Scatter {
                view.mesh.capture(
                    encoder,
                    &inputs.panes,
                    &inputs.order,
                    &work.lists,
                    gpu::Capture::Scatter,
                );
                boundary(encoder);
            }
        }
        let frame = self.frame();
        let group = view.bind(&frame, heads, nodes, output, Vec4::ZERO, kernel);
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(kernel);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], 4);
        }
        boundary(encoder);
        self.blend.record(
            encoder,
            view,
            output,
            build.map(|_| (heads, work.pixel.as_ref().map(|p| &p.1))),
            inputs.background,
        );
    }

    fn frame(&self) -> Frame<'_> {
        let view = &self.view;
        Frame {
            world: view.world,
            layout: &view.layout,
            scratch: &view.scratch,
            fades: &[SurfaceFade::Uniform(0.5); 2],
            audit: None,
        }
    }

    fn work(&self, capacity: usize, dispatch: Dispatch) -> Work {
        Work {
            direct: self.direct.clone(),
            packed: None,
            pixel: None,
            lists: self
                .view
                .mesh
                .allocate_lists(capacity, dispatch.directory_words(self.grid)),
            output: self.view.mesh.storage(self.grid.bytes),
            dispatch,
        }
    }

    fn run(&self, case: &Case, with_clouds: bool, capacity: usize) -> Results {
        let view = &self.view;
        let world = view.world;
        let queue = world.resource::<RenderQueue>();
        let inputs = self.prepare(case, with_clouds);
        let dense = self.work(capacity, Dispatch::Dense);
        let listed = self.work(capacity, Dispatch::Listed);
        let direct = self.work(capacity, self.candidate);
        let poison = vec![POISON; self.grid.samples];
        for work in [&listed, &direct] {
            queue.write_buffer(&work.output, 0, bytemuck::cast_slice(&poison));
        }
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        let [full_image, listed_image, direct_image] = [&dense, &listed, &direct].map(|work| {
            self.record(&mut encoder, &inputs, work, |_| {});
            self.blend.inspect(&mut encoder, view, self.grid)
        });
        queue.submit([encoder.finish()]);
        if self.crossing.is_some() {
            crossing::check_fragments(world, case, &direct);
        }
        let masks = |work: &Work| {
            let heads = &work.lists.0;
            let words = read::<u32>(world, heads, heads.size());
            (
                words[0],
                directory(&words, work.dispatch, self.grid).to_vec(),
            )
        };
        let (attempts, direct_masks) = masks(&direct);
        let (listed_attempts, listed_masks) = masks(&listed);
        assert_eq!(attempts, listed_attempts);
        // Failed allocations have no link to scan. Only rejected frames may
        // differ in occupancy. Still compare the full sentinel and blend below.
        if attempts as usize <= capacity || self.candidate == Dispatch::Direct {
            assert_eq!(direct_masks, listed_masks, "{} masks", case.name);
        }
        // Compare before and after blending, including untouched poison
        // and the whole-frame overflow sentinel. The caller checks dense
        // and the independent CPU reference against the direct path.
        let matched = |stage: &str, a: &Buffer, b: &Buffer| {
            let pixels = read::<[u16; 4]>(world, a, self.grid.bytes);
            let other = read::<[u16; 4]>(world, b, self.grid.bytes);
            let mut mismatches = pixels
                .iter()
                .zip(&other)
                .enumerate()
                .filter(|(_, (x, y))| x != y);
            if let Some((i, (direct, listed))) = mismatches.next() {
                let width = self.grid.width as usize;
                let (x, y, lane) = (i / 4 % width, i / 4 / width, i % 4);
                panic!(
                    "{} {stage}: {} mismatches, first at sample {i} ({x},{y}/{lane}), direct={direct:?}, listed={listed:?}",
                    case.name,
                    mismatches.count() + 1
                );
            }
            pixels
        };
        Results {
            attempts: attempts as usize,
            dense: read(world, &full_image, self.grid.bytes),
            raw: matched("overlay", &direct.output, &listed.output),
            sparse: matched("blend", &direct_image, &listed_image),
            masks: direct_masks,
        }
    }

    fn verify(&self, control: Option<&Evidence>, case: &Case) -> [usize; 4] {
        self.verify_frame(control, case).0
    }

    fn verify_frame(
        &self,
        control: Option<&Evidence>,
        case: &Case,
    ) -> ([usize; 4], blake3::Hash, usize) {
        let grid = self.grid;
        let capacity = grid.capacity(case);
        let Results {
            attempts,
            dense,
            sparse,
            raw,
            masks,
        } = self.run(case, control.is_some(), capacity);
        assert!(attempts <= capacity);
        if let Some(scene) = &self.blend.scene {
            scene.check(&self.view, &sparse, case.name);
        }
        let mut expected_masks = vec![0u32; grid.count];
        let mut ties = 0;
        let mut over_four = 0usize;
        let mut deep_samples = 0usize;
        let mut rounded_differently = 0usize;
        for (i, rgba) in sparse.iter().enumerate() {
            let p = u32::try_from(i / 4).unwrap();
            let pixel = UVec2::new(p % grid.width, p / grid.width);
            let t = (pixel.y / SIDE * grid.groups + pixel.x / SIDE) as usize;
            let lane = u32::try_from(i % 4).unwrap();
            let mut hits = control.map_or_else(Vec::new, |frame| clouds(frame, pixel, lane));
            // Cloud slots are reserved before opaque depth rejection.
            for hit in &hits {
                let Source::Cloud(draw) = hit.source else {
                    unreachable!()
                };
                expected_masks[t] |= 1 << draw;
            }
            // Pane corners are fixed in clip space. Evaluate the CPU oracle
            // in the original 256-pixel coordinate system at each new sample.
            let xy = (pixel.as_vec2() + SAMPLES[i % 4]) / UVec2::splat(grid.scale).as_vec2();
            for (j, pane) in case.panes.iter().enumerate() {
                if let Some(hit) = pane.hit(u32::try_from(j).unwrap(), xy, case.opaque) {
                    expected_masks[t] |= MESH;
                    ties += usize::from(hits.iter().any(|c| {
                        matches!(c.source, Source::Cloud(_))
                            && c.depth.to_bits() == hit.depth.to_bits()
                    }));
                    hits.push(hit);
                }
            }
            if masks[t] == 0 {
                assert_eq!(raw[i], POISON, "wrote skipped tile {t}");
            }
            assert_eq!(*rgba, dense[i], "{} {pixel:?} lane {lane}", case.name);
            let actual = Vec4::from_array(rgba.map(|v| half::f16::from_bits(v).to_f32()));
            let visible = hits.iter().filter(|hit| hit.depth >= case.opaque).count();
            over_four += usize::from(visible > 4);
            deep_samples += usize::from(visible > 8);
            let background = self
                .blend
                .scene
                .as_ref()
                .map_or(case.background, |scene| scene.background(pixel, lane));
            let expected = composite(background, case.opaque, &mut hits);
            // Distinguish differences in half conversion from ordering errors.
            // The overlay and CPU result are comparable over transparent black.
            if background == Vec4::ZERO && masks[t] != 0 {
                let nearest = expected
                    .to_array()
                    .map(|v| half::f16::from_f32(v).to_bits());
                if raw[i] != nearest {
                    if rounded_differently == 0 {
                        eprintln!(
                            "first_half_difference,{},{pixel:?}/{lane},cpu={expected:?},nearest={nearest:?},packed={:?},blended={rgba:?}",
                            case.name, raw[i]
                        );
                    }
                    rounded_differently += 1;
                }
            }
            assert!(
                actual.abs_diff_eq(expected, 0.0005),
                "{} {pixel:?}/{lane} {actual:?} vs {expected:?}",
                case.name
            );
        }
        assert_eq!(masks, expected_masks, "{}", case.name);
        let mut counts = [0; 4];
        for mask in masks {
            let kind = usize::from(mask & !MESH != 0) + 2 * usize::from(mask & MESH != 0);
            counts[kind] += 1;
        }
        let hash = blake3::hash(bytemuck::cast_slice(&sparse));
        eprintln!(
            "tiles,{},empty_cloud_mesh_both={counts:?},ties={ties},hash={hash}",
            case.name
        );
        eprintln!("over_four,{},{}", case.name, over_four);
        eprintln!("over_eight,{},{}", case.name, deep_samples);
        if rounded_differently != 0 {
            eprintln!("half_differences,{},{}", case.name, rounded_differently);
        }
        if case.name == "tie" {
            assert!(ties > 0);
        }
        (counts, hash, attempts)
    }
}

fn fixture_app(label: &str, grid: Grid) -> (App, Entity) {
    let (mut app, camera, actors) = correctness::coloured_arms();
    supervision::admit(&mut app, label).unwrap();
    let limits = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .limits();
    let largest = u64::try_from(grid.nodes * size_of::<Node>()).unwrap();
    assert!(largest <= 128 * 1024 * 1024);
    assert!(
        largest
            <= limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
        "mesh node pool requires {largest} bytes in one storage binding"
    );
    if grid.width != SIZE {
        resize_view(&mut app, camera, UVec2::splat(grid.width));
    }
    eprintln!(
        "grid,width={},tiles={},node_bytes={largest}",
        grid.width, grid.count
    );
    for (actor, z) in actors.into_iter().zip([2., -2.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .z = z;
    }
    app.update();
    (app, camera)
}

fn panes() -> [Pane; 3] {
    // Outside the cloud bounds, crossing tile boundaries, reaching the last pixel.
    let corner = Pane::new(
        Rect::new(229.5, 224.5, 256., 256.),
        [0.02; 2],
        Vec4::new(0., 0., 1., 0.5),
    );
    let band = Pane::new(
        Rect::new(0., 120.5, 151.5, 144.),
        [0.015, 0.003],
        Vec4::new(1., 0., 1., 0.5),
    );
    let full = Pane::new(
        Rect::new(0., 0., 256., 256.),
        [0.02; 2],
        Vec4::new(0., 0., 1., 0.5),
    );
    [corner, band, full]
}

#[test]
#[ignore = "requires supervised 4x HDR GPU trial"]
fn tile_union() {
    let label = supervised_case();
    let (candidate, case) = Dispatch::comparison(&label);
    let grid = Grid::parse(case, "tiles").expect("use tiles[,256|512|1024]");
    let (mut app, camera) = fixture_app(&label, grid);
    let control = correctness::compare_half_opacity(&mut app, camera);
    let trial = Tiled::new(&app, grid, candidate);
    verify_union(&trial, &control);
    driver::summary(&mut app, &label).unwrap();
}

fn verify_union(trial: &Tiled, control: &Evidence) {
    let grid = trial.grid;
    let sky = Vec3::Y.extend(1.);
    let empty = Case {
        name: "empty",
        panes: &[],
        background: sky,
        opaque: 0.,
    };
    let cloud = trial.verify(
        Some(control),
        &Case {
            name: "cloud",
            ..empty
        },
    );
    assert!(cloud[0] > 0 && cloud[1] > 0 && cloud[2..] == [0, 0]);
    let [corner, band, full] = panes();
    let mesh = Case {
        name: "mesh",
        panes: &[corner],
        background: Vec4::ZERO,
        opaque: 0.,
    };
    let alone = trial.verify(None, &mesh);
    assert!(alone[0] > 0 && alone[1] == 0 && alone[2] > 0 && alone[3] == 0);
    let apart = trial.verify(
        Some(control),
        &Case {
            name: "disjoint",
            ..mesh
        },
    );
    assert_eq!(
        apart,
        [grid.count - cloud[1] - alone[2], cloud[1], alone[2], 0]
    );
    let overlap = Case {
        name: "overlap",
        panes: &[corner, band],
        background: Vec4::ZERO,
        opaque: 0.,
    };
    let counts = trial.verify(Some(control), &overlap);
    assert!(counts.iter().all(|&n| n > 0));
    trial.verify(
        Some(control),
        &Case {
            name: "occluded",
            opaque: 0.016,
            background: sky,
            ..overlap
        },
    );
    let centre = clouds(control, UVec2::splat(grid.width / 2), 0);
    let tie = Pane::full([centre[0].depth; 2], Vec3::Y);
    trial.verify(
        Some(control),
        &Case {
            name: "tie",
            panes: &[tie],
            ..mesh
        },
    );
    assert_eq!(trial.verify(None, &empty), [grid.count, 0, 0, 0]);

    let filled = trial.verify(
        Some(control),
        &Case {
            name: "filled",
            panes: &[full],
            ..mesh
        },
    );
    assert_eq!(filled[0], 0);
    let failed = trial.run(&mesh, false, 1);
    assert!(
        failed
            .raw
            .iter()
            .all(|v| v[3] == half::f16::NEG_ONE.to_bits())
    );
    assert!(
        failed
            .sparse
            .iter()
            .chain(&failed.dense)
            .all(|&v| v == [0; 4])
    );
}
