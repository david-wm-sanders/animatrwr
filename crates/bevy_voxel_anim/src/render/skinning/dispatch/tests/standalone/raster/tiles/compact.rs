//! Stage 4D.1. Count, scan and scatter into a flat array of point ranks.
//! The mask and compact trials share projection, sample locations and output.
mod grid;
mod profile;
mod regions;
mod scale;
mod surface;

use super::*;

const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/shaders/raster/compact.wesl"
));
const BLOCK: u32 = 256;
const THREADS: u32 = 128;
const PROJECT: usize = 0;
const COUNT: usize = 1;
const SCAN: usize = 2;
const TOTALS: usize = 3;
const OFFSETS: usize = 4;
const SCATTER: usize = 5;
const SHADE: usize = 6;
const ENTRIES: [&str; 7] = [
    "project",
    "count_tiles",
    "local_scan",
    "scan_sums",
    "global_offsets",
    "fill_tiles",
    "shade_lists",
];

struct Compact([ComputePipeline; 7]);

// The fine list owns projection, including when a coarse region pass runs
// first. A surface trial dispatches one character at a time in draw order.
enum PointProjection<'a> {
    Default,
    Probe(&'a ComputePipeline),
    Sweep(&'a ComputePipeline, &'a Buffer),
}

impl PointProjection<'_> {
    fn bindings(
        self,
        gpu: &RenderResources,
        frame: &Frame,
        records: &Buffer,
        default_kernel: &ComputePipeline,
    ) -> (ComputePipeline, Vec<BindGroup>) {
        let kernel = match self {
            Self::Default => default_kernel,
            Self::Probe(kernel) | Self::Sweep(kernel, _) => kernel,
        };
        let groups = frame
            .batches
            .iter()
            .map(|b| {
                let source = match (&frame.centres, &self) {
                    (Some(centres), Self::Default) => (1, centres),
                    _ => (14, &b.poses),
                };
                let inputs = [(0, &b.params), source, (2, &b.points), (3, records)];
                if let Self::Sweep(_, sweep) = self {
                    let [draw, poses, points, output] = inputs;
                    bind(gpu, kernel, &[draw, poses, points, output, (15, sweep)])
                } else {
                    bind(gpu, kernel, &inputs)
                }
            })
            .collect();
        (kernel.clone(), groups)
    }
}

struct Lists {
    projector: ComputePipeline,
    projection: Vec<BindGroup>,
    groups: [BindGroup; 6],
    dispatch: [UVec3; 6],
    records: Buffer,
    cursors: Buffer,
    headers: Buffer,
    sums: Buffer,
    status: Buffer,
    ids: Buffer,
}

#[derive(Debug, PartialEq)]
enum Rejection {
    ScanOverflow,
    Capacity,
}

fn budget(tiles: u32, ranks: u32, capacity: u32, limit: u64) -> Option<[u64; 6]> {
    let bytes = [
        u64::from(ranks) * RECORD,
        u64::from(tiles) * 4,
        u64::from(tiles) * 8,
        u64::from(tiles.div_ceil(BLOCK)) * 4,
        4,
        u64::from(capacity) * 4,
    ];
    bytes.iter().all(|&n| n > 0 && n <= limit).then_some(bytes)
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

impl Compact {
    fn new(renderer: &Rasteriser) -> Self {
        assert!(matches!(renderer.coverage, Coverage::Billboards { .. }));
        Self(ENTRIES.map(|name| kernel(&renderer.gpu, SOURCE, name, None)))
    }

    fn layout(
        renderer: &Rasteriser,
        frame: &Frame,
        capacity: u32,
        side: u32,
    ) -> ([u64; 6], [UVec3; 6]) {
        let device = &renderer.gpu.0;
        let limits = device.limits();
        let grid = frame.size.map(|n| n.div_ceil(side));
        let tiles = grid.x.checked_mul(grid.y).unwrap();
        let ranks = frame.batches.iter().map(|b| b.count * b.layers).sum();
        let bytes = budget(
            tiles,
            ranks,
            capacity,
            limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
        )
        .expect("compact lists exceed binding limit or empty input");
        let groups_x = |n| UVec3::new(n, 1, 1);
        let points = groups_x(ranks.div_ceil(THREADS));
        let blocks = groups_x(tiles.div_ceil(BLOCK));
        let dispatch = [
            points,
            blocks,
            UVec3::ONE,
            blocks,
            points,
            grid.extend(renderer.coverage.samples()),
        ];
        assert!(
            dispatch
                .iter()
                .all(|n| n.max_element() <= limits.max_compute_workgroups_per_dimension)
        );
        (bytes, dispatch)
    }

    fn prepare(&self, renderer: &Rasteriser, frame: &Frame, capacity: u32) -> Lists {
        self.prepare_level(renderer, frame, capacity, None, PointProjection::Default)
    }

    fn allocate(renderer: &Rasteriser, bytes: [u64; 6], shared: Option<&Lists>) -> [Buffer; 6] {
        let device = &renderer.gpu.0;
        let [
            record_bytes,
            cursor_bytes,
            header_bytes,
            sum_bytes,
            status_bytes,
            id_bytes,
        ] = bytes;
        let allocate = |size| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let [cursors, headers, sums, ids] =
            [cursor_bytes, header_bytes, sum_bytes, id_bytes].map(allocate);
        // A failed coarse scan must inhibit both refinement and shading.
        let (records, status) = shared.map_or_else(
            || (allocate(record_bytes), allocate(status_bytes)),
            |fine| (fine.records.clone(), fine.status.clone()),
        );
        [records, cursors, headers, sums, status, ids]
    }

    fn prepare_level(
        &self,
        renderer: &Rasteriser,
        frame: &Frame,
        capacity: u32,
        shared: Option<&Lists>,
        mode: PointProjection,
    ) -> Lists {
        let device = &renderer.gpu.0;
        let side = if shared.is_some() {
            regions::SIDE_PX
        } else {
            SIDE
        };
        let (bytes, dispatch) = Self::layout(renderer, frame, capacity, side);
        let [records, cursors, headers, sums, status, ids] =
            Self::allocate(renderer, bytes, shared);
        let bind = |step: usize, bindings: &[(u32, &Buffer)]| {
            let entries: Vec<_> = bindings
                .iter()
                .map(|&(binding, buffer)| wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                })
                .collect();
            device.create_bind_group(
                ENTRIES[step],
                &BindGroupLayout::from(self.0[step].get_bind_group_layout(0)),
                &entries,
            )
        };
        let (projector, projection) =
            mode.bindings(&renderer.gpu, frame, &records, &self.0[PROJECT]);
        let view = &frame.batches[0].params;
        let groups = [
            bind(
                COUNT,
                &[
                    (0, view),
                    (3, &records),
                    (4, &cursors),
                    (5, &headers),
                    (8, &ids),
                ],
            ),
            bind(
                SCAN,
                &[(4, &cursors), (5, &headers), (6, &sums), (7, &status)],
            ),
            bind(TOTALS, &[(6, &sums), (7, &status), (8, &ids)]),
            bind(OFFSETS, &[(5, &headers), (6, &sums), (11, &status)]),
            bind(
                SCATTER,
                &[
                    (0, view),
                    (3, &records),
                    (4, &cursors),
                    (5, &headers),
                    (8, &ids),
                    (11, &status),
                ],
            ),
            bind(
                SHADE,
                &[
                    (0, view),
                    (3, &records),
                    (5, &headers),
                    (8, &ids),
                    (9, &frame.winners),
                    (10, &frame.colors),
                    (11, &status),
                ],
            ),
        ];
        Lists {
            projector,
            projection,
            groups,
            dispatch,
            records,
            cursors,
            headers,
            sums,
            status,
            ids,
        }
    }

    fn step(&self, encoder: &mut wgpu::CommandEncoder, lists: &Lists, i: usize) {
        dispatch(
            encoder,
            &self.0[i],
            &lists.groups[i - 1],
            lists.dispatch[i - 1],
        );
    }

    fn run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        lists: &Lists,
        mut mark: impl FnMut(&mut wgpu::CommandEncoder, u32),
    ) {
        mark(encoder, 0);
        encoder.clear_buffer(&lists.cursors, 0, None);
        encoder.clear_buffer(&lists.status, 0, None);
        mark(encoder, 1);
        lists.project(encoder, frame);
        mark(encoder, 2);
        self.step(encoder, lists, COUNT);
        mark(encoder, 3);
        for i in SCAN..=OFFSETS {
            self.step(encoder, lists, i);
        }
        mark(encoder, 4);
        self.step(encoder, lists, SCATTER);
        mark(encoder, 5);
        self.step(encoder, lists, SHADE);
        mark(encoder, 6);
    }
}

fn dispatch(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &ComputePipeline,
    group: &BindGroup,
    n: UVec3,
) {
    let mut pass = encoder.begin_compute_pass(&default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &**group, &[]);
    pass.dispatch_workgroups(n.x, n.y, n.z);
}

fn words(gpu: &RenderResources, buf: &Buffer) -> Vec<u32> {
    read_buffer(gpu, buf)
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect()
}

impl Lists {
    fn project(&self, encoder: &mut wgpu::CommandEncoder, frame: &Frame) {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.projector);
        for (b, group) in frame.batches.iter().zip(&self.projection) {
            pass.set_bind_group(0, &**group, &[]);
            let y = if frame.centres.is_some() { b.layers } else { 1 };
            pass.dispatch_workgroups(b.count.div_ceil(THREADS), y, 1);
        }
    }

    fn result(&self, gpu: &RenderResources) -> Result<(), Rejection> {
        match words(gpu, &self.status)[0] {
            0 => Ok(()),
            1 => Err(Rejection::ScanOverflow),
            2 => Err(Rejection::Capacity),
            n => panic!("unknown list error {n}"),
        }
    }

    fn audit(&self, gpu: &RenderResources, name: &str, dense: Option<&Tiled>) {
        self.result(gpu).unwrap();
        let headers = words(gpu, &self.headers);
        let ids = words(gpu, &self.ids);
        let mut counts = words(gpu, &self.cursors);
        let masks = dense.map(|d| words(gpu, &d.masks));
        let ranks = u32::try_from(self.records.size() / RECORD).unwrap();
        let stride = ranks.div_ceil(32) as usize;
        let mut end = 0;
        let mut seen = vec![usize::MAX; ranks as usize];
        for (i, &[offset, count]) in headers.as_chunks::<2>().0.iter().enumerate() {
            assert_eq!(offset, end);
            assert_eq!(count, counts[i]);
            end = offset.checked_add(count).unwrap();
            let mut mask = masks
                .as_ref()
                .map(|m| m[i * stride..(i + 1) * stride].to_vec());
            for &id in &ids[offset as usize..end as usize] {
                assert!(id < ranks);
                assert_ne!(seen[id as usize], i, "duplicate rank");
                seen[id as usize] = i;
                if let Some(bits) = mask.as_mut() {
                    bits[id as usize / 32] ^= 1 << (id % 32);
                }
            }
            if let Some(bits) = mask {
                assert!(bits.iter().all(|&v| v == 0));
            }
        }
        counts.sort_unstable();
        let nonempty = &counts[counts.partition_point(|&n| n == 0)..];
        let percentile = |q: usize| {
            if nonempty.is_empty() {
                0
            } else {
                nonempty[(q * nonempty.len()).div_ceil(100) - 1]
            }
        };
        let payload = self.headers.size() + u64::from(end) * 4;
        let spare = self.ids.size() - u64::from(end) * 4;
        let scratch = self.status.size() + self.sums.size();
        let peak = payload + spare + scratch + self.cursors.size() + self.records.size();
        eprintln!(
            "lists,{name},{ranks},{end},{},{},{},{},{},{payload},{},{scratch},{},{spare},{peak}",
            counts.len(),
            nonempty.len(),
            percentile(50),
            percentile(95),
            percentile(100),
            self.records.size(),
            self.cursors.size()
        );
    }
}

fn compare(
    renderer: &Rasteriser,
    compact: &Compact,
    frame: &Frame,
    lists: &Lists,
    expected: &[Pixel],
) {
    let gpu = &renderer.gpu;
    for buffer in [&frame.winners, &frame.colors] {
        gpu.1.write_buffer(
            buffer,
            0,
            &vec![0xcd; usize::try_from(buffer.size()).unwrap()],
        );
    }
    let mut encoder = gpu.0.create_command_encoder(&default());
    compact.run(&mut encoder, frame, lists, |_, _| {});
    gpu.1.submit([encoder.finish()]);
    lists.result(gpu).unwrap();
    let actual = frame.read(gpu);
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(a, b, "compact mismatch at sample {i}");
    }
}

pub(super) fn check_edges(renderer: &Rasteriser, frame: &Frame, dense: &Tiled, expected: &[Pixel]) {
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
    let renderer = Rasteriser::with_coverage(Coverage::Billboards {
        samples: 4,
        right: Vec3::X,
        up: Vec3::Y,
    });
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
}
