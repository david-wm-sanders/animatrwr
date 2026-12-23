//! Plan 33. Compare contour sources and edge masks before colour resolve.
//! One immutable cloud with the hardware outline disabled, as in Stage 3.
use super::*;

const METHODS: [&str; 4] = ["direct", "tiled", "split", "fused"];
const STORAGE: u32 = (26 * 26 + 16 * 26) * 8;

fn shader() -> String {
    compact::shader_source() + "\n" + include_str!("dilation.wgsl")
}

enum Comparison {
    Methods { radius: u32, square: bool },
    Edges,
}

struct Trial {
    paths: Vec<Vec<(ComputePipeline, BindGroup)>>,
    output: Buffer,
    extent: UVec2,
}

impl Trial {
    // Internal searches need just the projected bounds. The paired masks
    // cover the viewport so the outer edge can extend beyond those bounds.
    fn checked_extent(
        device: &RenderDevice,
        surface: &Surface,
        size: [u32; 2],
        radius: u32,
        edges: bool,
    ) -> (UVec2, u64) {
        let limits = device.limits();
        assert!(limits.max_compute_workgroup_storage_size >= STORAGE);
        assert!(limits.max_compute_invocations_per_workgroup >= 256);
        assert!(
            limits.max_compute_workgroup_size_x >= 16 && limits.max_compute_workgroup_size_y >= 16
        );
        assert!((1..=5).contains(&radius));
        let [x, y, end_x, end_y, ..] = surface.layout.words[0];
        let extent = if edges {
            UVec2::from_array(size)
        } else {
            UVec2::new(end_x - x, end_y - y)
        };
        let lanes = u64::from(extent.x) * u64::from(extent.y) * 4;
        let stride = if edges { 4 } else { 8 };
        assert!(lanes * stride <= limits.max_storage_buffer_binding_size);
        (extent, lanes)
    }

    fn new(world: &World, surface: &Surface, rule: Settings, comparison: Comparison) -> Self {
        let (radius, square) = match comparison {
            Comparison::Methods { radius, square } => (radius, square),
            Comparison::Edges => (4, false),
        };
        let edges = matches!(comparison, Comparison::Edges);
        let device = world.resource::<RenderDevice>();
        let (extent, lanes) = Self::checked_extent(device, surface, rule.size, radius, edges);
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("outline expansion"),
            source: ShaderSource::Wgsl(shader().into()),
        });
        let jobs = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("single cloud"),
            contents: bytemuck::bytes_of(&surface.frame(world).jobs()(0)),
            usage: BufferUsages::STORAGE,
        });
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("fixed gap"),
            contents: bytemuck::cast_slice(&[
                rule.size[0],
                rule.near.to_bits(),
                rule.gap.to_bits(),
                rule.size[1],
            ]),
            usage: BufferUsages::UNIFORM,
        });
        let buffer = |label, size| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let output = buffer("selected pixels", lanes * 4);
        let rows = (!edges).then(|| buffer("horizontal candidates", lanes * 8));
        let kernel = |entry| {
            let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: PipelineCompilationOptions {
                    constants: &[
                        ("STORAGE_SIDE", f64::from(TILE)),
                        ("RADIUS", f64::from(radius)),
                        ("SQUARE", f64::from(u8::from(square))),
                    ],
                    ..default()
                },
                cache: None,
            });
            let pool = surface.scratch.pool.as_ref().unwrap();
            let mut buffers = vec![
                (9, &jobs),
                (11, &pool.slots),
                (12, &params),
                (13, &surface.scratch.winners),
            ];
            if entry != "horizontal" {
                buffers.push((15, &output));
            }
            if matches!(entry, "horizontal" | "vertical") {
                buffers.push((16, rows.as_ref().unwrap()));
            }
            let entries = buffers
                .into_iter()
                .map(|(binding, b)| wgpu::BindGroupEntry {
                    binding,
                    resource: b.as_entire_binding(),
                })
                .collect::<Vec<_>>();
            let group = device.create_bind_group(
                entry,
                &pipeline.get_bind_group_layout(0).into(),
                &entries,
            );
            (pipeline, group)
        };
        Self {
            paths: if edges {
                vec![vec![kernel("edge_masks")]]
            } else {
                vec![
                    vec![kernel("exhaustive")],
                    vec![kernel("tiled_search")],
                    vec![kernel("horizontal"), kernel("vertical")],
                    vec![kernel("fused")],
                ]
            },
            output,
            extent,
        }
    }

    fn dispatch(&self, encoder: &mut CommandEncoder, method: usize) {
        for (pipeline, group) in &self.paths[method] {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(self.extent.x.div_ceil(16), self.extent.y.div_ceil(16), 4);
        }
    }

    fn capture(&self, world: &World, method: usize) -> Vec<u32> {
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        // Poison the reused output so missed writes cannot pass by reading the
        // previous dispatch. Zero is never an empty (END) result.
        encoder.clear_buffer(&self.output, 0, None);
        self.dispatch(&mut encoder, method);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        read(world, &self.output, self.output.size())
    }
}

fn distance2(a: u32, b: u32, width: u32) -> u32 {
    (a % width).abs_diff(b % width).pow(2) + (a / width).abs_diff(b / width).pow(2)
}

// The disk is nested, so the closest Stage 3 source also wins for smaller
// radii whenever it is still inside. For a square the row maximum preserves
// existence, but it can still change the source, even on the same voxel.
fn verify(
    world: &World,
    surface: &Surface,
    rule: Settings,
    radius: u32,
    main: &Snapshot,
    reference: &[u32],
) {
    let rect = surface.layout.words[0];
    let width = rule.size[0];
    let plane = Plane {
        rect,
        width,
        samples: main,
    };
    let mut disk = Vec::new();
    for square in [false, true] {
        let test = Trial::new(world, surface, rule, Comparison::Methods { radius, square });
        let direct = test.capture(world, 0);
        let split = test.capture(world, 2);
        for (method, expected) in [(1, &direct), (3, &split)] {
            let candidate = test.capture(world, method);
            if let Some(i) = candidate.iter().zip(expected).position(|(a, b)| a != b) {
                panic!(
                    "{} mismatch at lane {i}: {} vs {}",
                    METHODS[method], candidate[i], expected[i]
                );
            }
        }
        let mut total = 0;
        let mut lost = 0;
        let mut shifted = 0;
        let mut different_owner = 0;
        let mut corners = 0;
        let mut boundary = 0;
        let mut marks = Vec::new();
        for (i, (&exact, &approx)) in direct.iter().zip(&split).enumerate() {
            let j = u32::try_from(i).unwrap();
            let (lane, local) = (j % 4, j / 4);
            let x = rect[0] + local % test.extent.x;
            let y = rect[1] + local / test.extent.x;
            let pixel = y * width + x;
            if square {
                if disk[i] != NONE {
                    assert_ne!(exact, NONE);
                }
                corners += usize::from(disk[i] == NONE && exact != NONE);
            } else {
                let src = reference[(pixel * 4 + lane) as usize];
                let retained = src != NONE && distance2(src, pixel, width) <= radius * radius;
                assert_eq!(
                    exact,
                    if retained { src } else { NONE },
                    "pixel {pixel}, lane {lane}"
                );
            }
            if exact == NONE {
                assert_eq!(approx, NONE);
                continue;
            }
            total += 1;
            let dst = plane.hit(pixel, lane).unwrap();
            let owner = |src| {
                let source = plane.hit(src, lane).unwrap();
                assert_eq!(dst.owner & 1, 1);
                assert_eq!(source.owner & 1, 1);
                let d2 = distance2(src, pixel, width);
                assert!(square || d2 <= radius * radius);
                assert!(x.abs_diff(src % width) <= radius && y.abs_diff(src / width) <= radius);
                assert!(eligible(rule, dst.depth, source.depth, d2));
                source.owner
            };
            let original = owner(exact);
            if !square {
                // For comparison with the approved Stage 3 sparse lane file.
                marks.push([pixel * 4 + lane, exact, approx]);
            }
            boundary += usize::from(
                (x - rect[0]) / 16 != (exact % width - rect[0]) / 16
                    || (y - rect[1]) / 16 != (exact / width - rect[1]) / 16,
            );
            if approx == NONE {
                lost += 1;
            } else {
                shifted += usize::from(approx != exact);
                different_owner += usize::from(owner(approx) != original);
            }
        }
        if square {
            assert_eq!(lost, 0);
        } else {
            if let Some(path) = std::env::var_os("RWR_CONTOURS") {
                let file = std::path::PathBuf::from(path).with_extension(format!("r{radius}.bin"));
                std::fs::File::create_new(file)
                    .unwrap()
                    .write_all(bytemuck::cast_slice(&marks))
                    .unwrap();
            }
            disk = direct;
        }
        eprintln!(
            "dilation,{radius},{square},{},{},{total},{lost},{shifted},{different_owner},{corners},{boundary}",
            test.extent.x, test.extent.y
        );
    }
}

// One sparse record per covered lane or exterior lane within four pixels.
// The low bytes hold squared disk distance and square radius. Bit 16 marks
// internal destinations. A distance of 255 means no eligible seed in range.
fn compare_edges(world: &World, surface: &Surface, rule: Settings, main: &Snapshot) {
    let trial = Trial::new(world, surface, rule, Comparison::Edges);
    let distances = trial.capture(world, 0);
    let rect = surface.layout.words[0];
    let width = rule.size[0];
    let plane = Plane {
        rect,
        width,
        samples: main,
    };
    let mut records = Vec::new();
    for (i, packed) in distances.into_iter().enumerate() {
        let index = u32::try_from(i).unwrap();
        let pixel = index / 4;
        let lane = index % 4;
        let dst = plane.hit(pixel, lane);
        assert_eq!(dst.is_some(), packed & 65536 != 0);
        let square = (packed >> 8) & 255;
        let disk2 = packed & 255;
        let radius = if dst.is_some() { 2 } else { 4 };
        assert!(square == 255 || (1..=radius).contains(&square));
        assert_eq!(square == 255, disk2 == 255);
        if square != 255 {
            assert!((square * square..=2 * square * square).contains(&disk2));
        }
        if index.is_multiple_of(997) || (square != 255 && index.is_multiple_of(71)) {
            let (x, y) = (pixel % width, pixel / width);
            let mut expected = (255, 255);
            for row in y.saturating_sub(radius)..=(y + radius).min(rule.size[1] - 1) {
                for col in x.saturating_sub(radius)..=(x + radius).min(width - 1) {
                    let Some(src) = plane.hit(row * width + col, lane) else {
                        continue;
                    };
                    let dx = x.abs_diff(col);
                    let dy = y.abs_diff(row);
                    let d2 = dx * dx + dy * dy;
                    if dst.is_none_or(|back| eligible(rule, back.depth, src.depth, d2)) {
                        expected.0 = expected.0.min(d2);
                        expected.1 = expected.1.min(dx.max(dy));
                    }
                }
            }
            assert_eq!((disk2, square), expected, "sample {index}");
        }
        if dst.is_some() || square != 255 {
            records.push([index, packed]);
        }
    }
    assert!(
        records.iter().any(|r| r[1] & 65536 != 0),
        "missing character"
    );
    assert!(
        records.iter().any(|r| r[1] & 65536 == 0),
        "missing exterior"
    );
    std::fs::File::create_new(std::env::var_os("RWR_CONTOURS").unwrap())
        .unwrap()
        .write_all(bytemuck::cast_slice(&records))
        .unwrap();
    eprintln!("edges,{}", records.len());
}

pub(in super::super) fn run(app: &mut App, surface: &Surface) {
    assert_eq!(surface.fades.len(), 1);
    let mode = std::env::var("RWR_OUTLINE_PASS").unwrap();
    let timing = mode == "dilation-gpu";
    if timing {
        supervision::admit_timing(app, "dilation timings").unwrap();
        app.update();
        memory_readings(app, "before");
    }
    select(app, true);
    let world = app.sub_app(RenderApp).world();
    let view = world
        .get::<ExtractedView>(world.resource::<Route>().view)
        .unwrap();
    let rule = Settings::variants(view)[1];
    let main = Snapshot::new(world, surface);
    if mode == "edges" {
        return compare_edges(world, surface, rule, &main);
    }
    let radii = [if rule.size[1] == 1080 { 3 } else { 2 }, 5];
    if timing {
        for radius in radii {
            let trial = Trial::new(
                world,
                surface,
                rule,
                Comparison::Methods {
                    radius,
                    square: false,
                },
            );
            measure(world, METHODS, radius, 48, |encoder, method| {
                trial.dispatch(encoder, method);
            });
        }
    } else {
        let reference = Search::new(world, surface).run(world, surface, rule);
        for radius in radii {
            verify(world, surface, rule, radius, &main, &reference);
        }
    }
    if timing {
        app.update();
        memory_readings(app, "after");
    }
}

// Balanced positions and predecessors. Each interval includes all dispatches
// for one path. Compilation, readback and the frozen input are outside it.
pub(in super::super) fn measure(
    world: &World,
    methods: [&str; 4],
    radius: u32,
    frames: u32,
    dispatch: impl Fn(&mut CommandEncoder, usize),
) {
    measure_replay(world, methods, radius, frames, false, dispatch);
}

pub(in super::super) fn measure_replay(
    world: &World,
    methods: [&str; 4],
    radius: u32,
    frames: u32,
    record_cpu: bool,
    dispatch: impl Fn(&mut CommandEncoder, usize),
) {
    let marks = frames * 5;
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let gpu = device.wgpu_device();
    assert!(
        gpu.features().contains(
            WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS
        )
    );
    let stamps = gpu.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("outline search intervals"),
        ty: wgpu::QueryType::Timestamp,
        count: marks,
    });
    let result = device.create_buffer(&BufferDescriptor {
        label: Some("outline timestamps"),
        size: u64::from(marks) * 8,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    for (block, order) in [[0, 1, 3, 2], [1, 2, 0, 3], [2, 3, 1, 0], [3, 0, 2, 1]]
        .into_iter()
        .enumerate()
    {
        let mut cpu =
            [(); 4].map(|()| Vec::with_capacity(if record_cpu { frames as usize } else { 0 }));
        for frame in 0..frames + 12 {
            let mut encoder = device.create_command_encoder(&default());
            let mark = |encoder: &mut CommandEncoder, column: u32| {
                if frame >= 12 {
                    encoder.write_timestamp(&stamps, (frame - 12) * 5 + column);
                }
            };
            mark(&mut encoder, 0);
            for (i, method) in order.into_iter().enumerate() {
                // Time recording through pass drop. Exclude timestamp commands,
                // encoder creation, finish, queue submission and the GPU wait.
                if record_cpu && frame >= 12 {
                    let start = std::time::Instant::now();
                    dispatch(&mut encoder, method);
                    cpu[i].push(start.elapsed().as_secs_f64() * 1e3);
                } else {
                    dispatch(&mut encoder, method);
                }
                mark(&mut encoder, u32::try_from(i + 1).unwrap());
            }
            queue.submit([encoder.finish()]);
            gpu.poll(driver::readback_wait()).unwrap();
        }
        let mut encoder = device.create_command_encoder(&default());
        encoder.resolve_query_set(&stamps, 0..marks, &result, 0);
        queue.submit([encoder.finish()]);
        let values = read::<u64>(world, &result, result.size());
        for (i, method) in order.into_iter().enumerate() {
            let mut ms = values
                .as_chunks::<5>()
                .0
                .iter()
                .map(|row| {
                    let ticks = u32::try_from(row[i + 1] - row[i]).unwrap();
                    assert!(ticks > 0);
                    f64::from(ticks) * f64::from(queue.get_timestamp_period()) / 1e6
                })
                .collect::<Vec<_>>();
            let label = format!("{radius},{block},{i}");
            report(methods[method], &label, &mut ms);
            if record_cpu {
                report(&format!("cpu-{}", methods[method]), &label, &mut cpu[i]);
            }
        }
    }
}

#[test]
fn dilation_shaders_validate() {
    assert_eq!(STORAGE, 8736);
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

#[test]
fn one_row_winner_can_hide_a_valid_disk_edge() {
    // At radius two, the closest-in-depth seed (2,1) hides (1,1)
    // in the same horizontal row. Only the latter lies in the disk.
    let seeds = [(1, 3), (2, 4)];
    let d2 = |x: i32| x * x + 1;
    let (winner, _) = seeds.into_iter().max_by_key(|s| s.1).unwrap();
    assert!(d2(winner) > 4);
    assert!(seeds.into_iter().any(|(x, _)| d2(x) <= 4));
}
