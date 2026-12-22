//! Compare linked node formats with identical 4x coverage and eight-key sort.
//! Only the node allocation, its writer and its reader vary between arms.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Packing {
    Unorm8,
    Half,
    Interleaved,
}

const FORMATS: [Packing; 3] = [Packing::Unorm8, Packing::Half, Packing::Interleaved];

impl Packing {
    const fn stride(self) -> u64 {
        match self {
            Self::Unorm8 => 16,
            Self::Half | Self::Interleaved => 20,
        }
    }

    fn layout(self) -> String {
        format!(
            "const HALF_COLOUR: bool = {};\nconst INTERLEAVED_COLOUR: bool = {};\n{}",
            self != Self::Unorm8,
            self == Self::Interleaved,
            include_str!("../../../packed.wgsl")
        )
    }

    fn writer(self, mark: bool) -> String {
        format!(
            "{}\n{}\nconst MARK_TILES: bool = {mark};\n{}",
            include_str!("../../../capture.wgsl"),
            self.layout(),
            include_str!("../../../write_packed.wgsl")
        )
    }

    fn reader(self) -> String {
        self.layout() + "\n" + include_str!("../../../read_packed.wgsl")
    }

    fn work(self, trial: &Tiled, control: &Work, nodes: Buffer) -> Work {
        let device = trial.view.world.resource::<RenderDevice>();
        assert!(matches!(
            control.dispatch,
            Dispatch::Direct | Dispatch::Parallel
        ));
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("packed mesh capture"),
            source: ShaderSource::Wgsl(self.writer(control.dispatch == Dispatch::Direct).into()),
        });
        let capacity = control.lists.1.size() / size_of::<Node>() as u64;
        assert_eq!(nodes.size(), capacity * self.stride());
        Work {
            direct: sort_records(
                device,
                "resolve_direct",
                SampleSort::NetworkEight,
                &self.reader(),
            ),
            lists: (control.lists.0.clone(), nodes),
            packed: Some(gpu::mesh_pipeline(device, &shader, "collect_packed", true)),
            ..control.clone()
        }
    }
}

#[test]
fn validate_mesh_formats() {
    for format in FORMATS {
        for source in [
            format.writer(false),
            format.writer(true),
            shader_with_records(&format.reader()),
        ] {
            let module = naga::front::wgsl::parse_str(&source).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap();
        }
    }
}

pub(in super::super) type Pixel = [u16; 4];

fn image(trial: &Tiled, inputs: &Inputs, work: &Work, attempts: usize) -> Vec<Pixel> {
    let (count, pixels) = snapshot(trial, inputs, work);
    assert_eq!(count, attempts);
    pixels
}

pub(in super::super) fn snapshot(
    trial: &Tiled,
    inputs: &Inputs,
    work: &Work,
) -> (usize, Vec<Pixel>) {
    let world = trial.view.world;
    let mut encoder = world
        .resource::<RenderDevice>()
        .create_command_encoder(&default());
    trial.record(&mut encoder, inputs, work, |_| {});
    let image = trial.blend.inspect(&mut encoder, &trial.view, trial.grid);
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let count = read::<u32>(world, &work.lists.0, 4)[0] as usize;
    (count, read(world, &image, trial.grid.bytes))
}

fn difference(a: &[Pixel], b: &[Pixel]) -> (usize, f32) {
    assert_eq!(a.len(), b.len());
    let mut outside = 0;
    let mut worst = 0.0_f32;
    let unpack = |p: Pixel| Vec4::from_array(p.map(|c| half::f16::from_bits(c).to_f32()));
    for (&x, &y) in a.iter().zip(b) {
        let error = (unpack(x) - unpack(y)).abs();
        assert!(error.is_finite());
        worst = worst.max(error.max_element());
        outside += usize::from(error.max_element() > 0.0005);
    }
    (outside, worst)
}

fn verify(trial: &Tiled, work: &[Work; 4], case: &Case, attempts: usize, exact_half: bool) {
    let inputs = trial.prepare(case, true);
    let reference = image(trial, &inputs, &work[0], attempts);
    let hash = blake3::hash(bytemuck::cast_slice(&reference));
    let mut half_hash = None;
    for (format, arm) in FORMATS.into_iter().zip(&work[1..]) {
        let actual = image(trial, &inputs, arm, attempts);
        let (outside, worst) = difference(&reference, &actual);
        let same = reference == actual;
        eprintln!(
            "records,{},{format:?},{attempts},{outside},{worst},{same},{hash}",
            case.name
        );
        if format != Packing::Unorm8 {
            // Layout must be bit-exact even when half precision rounds the reference.
            let digest = blake3::hash(bytemuck::cast_slice(&actual));
            assert_eq!(*half_hash.get_or_insert(digest), digest, "{}", case.name);
            // Non-binary alpha can round once during capture and again
            // at output. The existing linear tolerance still applies.
            assert_eq!(outside, 0, "{} worst channel error {worst}", case.name);
            if exact_half {
                assert!(same, "{}", case.name);
            }
        }
        if case.name == "hdr" && format == Packing::Unorm8 {
            assert!(worst > 0.5);
        }
    }
}

fn stress(trial: &Tiled, work: &[Work; 4], control: &Evidence) {
    let z = clouds(control, UVec2::splat(SIZE / 2), 0)[0].depth;
    for (name, count, rgb, alpha) in [
        ("hdr", 1, Vec3::new(4., 1., 0.5), 0.5),
        ("faint", 33, Vec3::ONE, 0.001),
        ("repeated", 33, Vec3::new(0.9, 0.25, 0.6), 0.01),
        ("ties", 33, Vec3::ONE, 0.5),
    ] {
        let panes: Vec<_> = (0..count)
            .map(|i| {
                let colour = if name == "ties" {
                    LAYERS[i % LAYERS.len()].1
                } else {
                    rgb
                };
                let mut pane = Pane::full([if name == "ties" { z } else { 0.9 }; 2], colour);
                pane.colour[3] = alpha;
                pane
            })
            .collect();
        let case = Case {
            name,
            panes: &panes,
            background: Vec4::ZERO,
            opaque: 0.,
        };
        verify(
            trial,
            work,
            &case,
            count * LANES,
            name == "ties" || name == "hdr",
        );
    }
    // Force one missing node with a non-round capacity. The split colour
    // base must follow the actual binding, including its unused tail.
    let panes = [Pane::full([0.9; 2], Vec3::Y)];
    let inputs = trial.prepare(
        &Case {
            name: "short",
            panes: &panes,
            background: Vec4::ZERO,
            opaque: 0.,
        },
        true,
    );
    let strides = std::iter::once(size_of::<Node>() as u64).chain(FORMATS.map(Packing::stride));
    for (arm, stride) in work.iter().zip(strides) {
        let mut short = arm.clone();
        short.lists.1 = trial.view.mesh.storage((LANES as u64 - 1) * stride);
        assert!(
            image(trial, &inputs, &short, LANES)
                .iter()
                .all(|p| *p == [0; 4])
        );
        assert!(
            read::<Pixel>(trial.view.world, &short.output, trial.grid.bytes)
                .iter()
                .all(|p| p[3] == half::f16::NEG_ONE.to_bits())
        );
    }
}

fn time_records(trial: &Tiled, stack: &Stack, work: &[Work; 4], descending: bool) {
    let [reference, bytes, half, interleaved] = work;
    let depth = *stack.depths.last().unwrap();
    let case = Case {
        name: &format!("layers-{depth}"),
        panes: &stack.panes(depth),
        background: Vec4::ZERO,
        opaque: 0.,
    };
    // Alternating layouts in one allocation can change reuse between
    // captures. Repeat the same pair with distinct buffers as a control.
    let mut separate = interleaved.clone();
    separate.lists.1 = trial.view.mesh.storage(interleaved.lists.1.size());
    let mut variants = [
        ("unorm", reference, bytes),
        ("half", reference, half),
        ("interleaved", reference, interleaved),
        ("layout", half, interleaved),
        ("separate", half, &separate),
    ];
    if descending {
        variants.reverse();
    }
    assert_eq!(
        cost::measure(trial, &case, true, "aa", [reference, reference]),
        stack.grid.nodes
    );
    for (name, baseline, arm) in variants {
        eprintln!("pair,{name}");
        for series in [name, cost::STAGES] {
            assert_eq!(
                cost::measure(trial, &case, true, series, [baseline, arm]),
                stack.grid.nodes
            );
        }
    }
}

#[test]
#[ignore = "supervised HDR 4x linked mesh records"]
fn packed_nodes() {
    let label = supervised_case();
    let (dispatch, case) = Dispatch::comparison(&label);
    let stack = Stack::parse(case);
    let timed = case.contains("-cost,");
    let (mut app, camera) = fixture_app(&label, stack.grid);
    let control = (!timed && stack.grid.width == SIZE)
        .then(|| correctness::compare_half_opacity(&mut app, camera));
    let mut trial = Tiled::new(&app, stack.grid, dispatch);
    trial.direct = sort_pipeline(
        trial.view.world.resource(),
        "resolve_direct",
        SampleSort::NetworkEight,
    );
    let reference = trial.work(stack.grid.nodes, dispatch);
    let allocate = |format: Packing| {
        trial
            .view
            .mesh
            .storage(stack.grid.nodes as u64 * format.stride())
    };
    let bytes = Packing::Unorm8.work(&trial, &reference, allocate(Packing::Unorm8));
    // Each capture rebuilds the lists before resolve. Reuse the exact same
    // allocation for both 20-byte layouts to control for GPU address and size.
    let nodes = allocate(Packing::Half);
    let half = Packing::Half.work(&trial, &reference, nodes.clone());
    let interleaved = Packing::Interleaved.work(&trial, &reference, nodes);
    let work = [reference, bytes, half, interleaved];
    eprintln!(
        "record_bytes,{},{},{},heads={}",
        work[0].lists.1.size(),
        work[1].lists.1.size(),
        work[2].lists.1.size(),
        work[0].lists.0.size()
    );
    if timed {
        assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
        time_records(&trial, &stack, &work, case.contains("-desc-cost,"));
    } else {
        for &depth in stack.depths {
            let panes = stack.panes(depth);
            let case = Case {
                name: &format!("layers-{depth}"),
                panes: &panes,
                background: Vec4::ZERO,
                opaque: 0.,
            };
            verify(&trial, &work, &case, depth * stack.per_layer, true);
        }
        if let Some(control) = control {
            stress(&trial, &work, &control);
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
