//! Compare per-sample lists with per-pixel lists on the same multisampled triangles.
use super::*;
#[path = "mask_depth.rs"]
mod depth;

const FULL: &str = "
alias MaskRecord = MaskNode;
fn encode_mask(n: MaskNode) -> MaskRecord { return n; }
fn decode_mask(n: MaskRecord) -> MaskNode { return n; }";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Format {
    Full,
    Compact,
}

impl Format {
    pub(in super::super) fn source(self) -> String {
        let codec = match self {
            Self::Full => FULL,
            Self::Compact => include_str!("../../../mask20.wgsl"),
        };
        format!("{}\n{codec}\n", include_str!("../../../mask_node.wgsl"))
    }

    pub(in super::super) fn reader(self) -> String {
        self.source() + include_str!("../../../read_mask.wgsl")
    }

    fn writer(self, mark: bool) -> String {
        format!(
            "{}\nconst MARK_TILES: bool = {mark};\n{}{}",
            centre_shader(),
            self.source(),
            include_str!("../../../write_mask.wgsl")
        )
    }
}

pub(in super::super) fn centre_shader() -> String {
    // Sample interpolation alone forces sample-frequency shading. The
    // reference keeps sample depth, this trial requests pixel centres.
    include_str!("../../../capture.wgsl").replace(
        "@interpolate(linear, sample)",
        "@interpolate(linear, center)",
    )
}

#[test]
fn validate_coverage_shaders() {
    for source in [Format::Full, Format::Compact]
        .into_iter()
        .flat_map(|format| {
            [
                format.writer(false),
                format.writer(true),
                shader_with_records(&format.reader()),
            ]
        })
        .chain([depth::source()])
    {
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}

fn masked(trial: &Tiled, control: &Work, format: Format) -> Work {
    let reader = format.reader();
    let device = trial.view.world.resource::<RenderDevice>();
    let entry = match control.dispatch {
        Dispatch::Direct => "build_masks",
        Dispatch::Parallel => "scan_parallel",
        _ => unreachable!(),
    };
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("shared mesh samples"),
        source: ShaderSource::Wgsl(format.writer(control.dispatch == Dispatch::Direct).into()),
    });
    let kernel = |name| sort_records(device, name, SampleSort::NetworkEight, &reader);
    let words = 1 + trial.grid.samples / 4 + trial.grid.count;
    Work {
        packed: Some(gpu::mesh_pipeline(device, &shader, "collect_mask", true)),
        direct: kernel("resolve_direct"),
        pixel: Some((
            kernel(entry),
            blend::Blend::render_source(device, "blend_tiles", shader_with_records(&reader)),
        )),
        lists: (
            trial.view.mesh.storage(words as u64 * 4),
            // Hold node bytes fixed. A compact pool can fit more records.
            control.lists.1.clone(),
        ),
        ..control.clone()
    }
}

// Expand only the small pilot on the CPU. Comparing sorted identities catches
// duplicated samples even when two triangles have identical colours.
fn inspect(
    trial: &Tiled,
    work: &Work,
    count: usize,
    name: &str,
    compact: bool,
) -> Vec<(usize, u32, u32)> {
    let world = trial.view.world;
    let shared = work.pixel.is_some();
    let lanes = if shared { 1 } else { 4 };
    let words = 1 + trial.grid.samples / 4 * lanes;
    let heads = read::<u32>(world, &work.lists.0, words as u64 * 4);
    let stride = if compact { 5 } else { 8 };
    let nodes = read::<u32>(world, &work.lists.1, (count * stride * 4) as u64);
    let mut seen = vec![false; count];
    let mut hits = Vec::new();
    let mut histogram = [0_u32; 4];
    for (head, &first) in heads[1..].iter().enumerate() {
        let mut link = first;
        while link != 0 {
            let i = (link - 1) as usize;
            assert!(!std::mem::replace(&mut seen[i], true));
            let row = &nodes[i * stride..];
            let (depth, key, next, mask) = if compact {
                (row[0], row[1], row[2] & 0x0fff_ffff, row[2] >> 28)
            } else {
                (
                    row[4],
                    row[5],
                    row[6],
                    if shared { row[7] } else { 1 << (head % 4) },
                )
            };
            assert!((1..=15).contains(&mask));
            histogram[mask.count_ones() as usize - 1] += 1;
            for lane in 0..4 {
                if mask & (1 << lane) != 0 {
                    hits.push((head / lanes * 4 + lane, key, depth));
                }
            }
            link = next;
        }
    }
    assert!(seen.into_iter().all(|v| v));
    hits.sort_unstable();
    assert!(
        hits.windows(2)
            .all(|p| (p[0].0, p[0].1) != (p[1].0, p[1].1))
    );
    if shared && !compact {
        // A distinct colour for every sample ID can match at most one
        // covered lane per record. Count the unavoidable losses.
        let conflicts = hits.len() - count;
        eprintln!("lanes,{name},{histogram:?},sample_colour_conflicts={conflicts}");
    }
    hits
}

fn compare(trial: &Tiled, arms: [&Work; 3], case: &Case) -> [usize; 2] {
    let inputs = trial.prepare(case, true);
    let capture = |arm, compact| {
        let (count, pixels) = records::snapshot(trial, &inputs, arm);
        let hits =
            (trial.grid.width == SIZE).then(|| inspect(trial, arm, count, case.name, compact));
        (count, pixels, hits)
    };
    let (samples, reference, original) = capture(arms[0], false);
    let (nodes, actual, shared) = capture(arms[1], false);
    let (packed, compact, expanded) = capture(arms[2], true);
    assert_eq!(nodes, packed);
    assert!(expanded.iter().eq(&shared));
    assert!(
        actual.iter().eq(&compact),
        "compact mask colour mismatch in {}",
        case.name
    );
    let errors = actual
        .iter()
        .zip(&reference)
        .filter(|(a, b)| a != b)
        .count();
    let hash = blake3::hash(bytemuck::cast_slice(&reference));
    eprintln!("masks,{},{samples},{nodes},{errors},{hash}", case.name);
    if case.name == "slope" {
        assert!(original != shared && errors > 0);
    } else {
        assert!(nodes <= samples && samples <= 4 * nodes);
        assert_eq!(errors, 0, "{}", case.name);
        assert!(
            original.iter().eq(&shared),
            "lane identity or depth mismatch in {}",
            case.name
        );
    }
    [samples, nodes]
}

fn overflow(trial: &Tiled, arms: [&Work; 3]) {
    let case = Case {
        name: "short",
        panes: &[Pane::full([0.75; 2], Vec3::Y)],
        background: Vec4::ZERO,
        opaque: 0.,
    };
    let inputs = trial.prepare(&case, true);
    for (arm, stride) in arms.into_iter().zip([32, 32, 20]) {
        let (count, _) = records::snapshot(trial, &inputs, arm);
        let mut short = arm.clone();
        short.lists.1 = trial.view.mesh.storage((count as u64 - 1) * stride);
        let (attempts, image) = records::snapshot(trial, &inputs, &short);
        assert_eq!(attempts, count);
        assert!(image.iter().all(|p| *p == [0; 4]));
        assert!(
            read::<[u16; 4]>(trial.view.world, &short.output, trial.grid.bytes)
                .iter()
                .all(|p| p[3] == half::f16::NEG_ONE.to_bits())
        );
    }
}

fn edges(trial: &Tiled, arms: [&Work; 3]) {
    let rect = |x, y, w, h| {
        Pane::new(
            Rect::new(x, y, x + w, y + h),
            [0.75; 2],
            Vec4::new(1., 0., 1., 0.5),
        )
    };
    let mut diagonal = rect(40., 60., 0.625, 110.);
    for v in &mut diagonal.corners[2..] {
        v[0] += 0.75;
    }
    let foliage: Vec<_> = (0_u16..32)
        .map(|i| {
            let mut blade = rect(60.125 + f32::from(i) * 3., 70., 1.375, 80.);
            for v in &mut blade.corners[2..] {
                v[0] += 0.125;
            }
            blade
        })
        .collect();
    let slope = Pane::full([0.25, 0.75], Vec3::Y);
    for (name, panes, opaque) in [
        ("diagonal", std::slice::from_ref(&diagonal), 0.),
        ("foliage", foliage.as_slice(), 0.),
        ("deep", &[Pane::full([0.75; 2], Vec3::Z); 33], 0.75),
        ("slope", std::slice::from_ref(&slope), 0.502),
    ] {
        compare(
            trial,
            arms,
            &Case {
                name,
                panes,
                background: Vec4::ZERO,
                opaque,
            },
        );
    }
}

#[test]
#[ignore = "supervised 4x per-primitive coverage masks"]
fn coverage_masks() {
    let label = supervised_case();
    let (dispatch, case) = Dispatch::comparison(&label);
    let stack = Stack::parse(case);
    let (mut app, camera) = fixture_app(&label, stack.grid);
    if stack.grid.width == SIZE {
        correctness::compare_half_opacity(&mut app, camera);
    }
    let mut trial = Tiled::new(&app, stack.grid, dispatch);
    trial.direct = sort_pipeline(
        trial.view.world.resource(),
        "resolve_direct",
        SampleSort::NetworkEight,
    );
    let control = trial.work(stack.grid.nodes, dispatch);
    let candidate = masked(&trial, &control, Format::Full);
    let compact = masked(&trial, &control, Format::Compact);
    let arms = [&control, &candidate, &compact];
    if case.contains("-cost,") {
        assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
        let depth = *stack.depths.last().unwrap();
        let scene = Case {
            name: &format!("layers-{depth}"),
            panes: &stack.panes(depth),
            background: Vec4::ZERO,
            opaque: 0.,
        };
        assert_eq!(
            cost::measure(&trial, &scene, true, "aa", [&control, &control]),
            stack.grid.nodes
        );
        let mut pairs = [
            ("mask", [&control, &candidate]),
            ("compact", [&control, &compact]),
            ("packing", [&candidate, &compact]),
        ];
        if case.contains("-desc-cost,") {
            pairs.reverse();
        }
        for (name, pair) in pairs {
            eprintln!("pair,{name}");
            for series in [name, cost::STAGES] {
                let count = cost::measure(&trial, &scene, true, series, pair);
                assert!((stack.grid.nodes / 4..=stack.grid.nodes).contains(&count));
                eprintln!("attempts,{series},{count}");
            }
        }
    } else {
        for &depth in stack.depths {
            let scene = Case {
                name: &format!("layers-{depth}"),
                panes: &stack.panes(depth),
                background: Vec4::ZERO,
                opaque: 0.,
            };
            let [samples, _] = compare(&trial, arms, &scene);
            assert_eq!(samples, depth * stack.per_layer);
        }
        if stack.grid.width == SIZE {
            edges(&trial, arms);
            overflow(&trial, arms);
            depth::probe(&trial, &control);
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
