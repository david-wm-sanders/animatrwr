//! First shared resolve. The CPU oracle is a separate, frozen shaded capture.
//! No winner or mesh readback occurs between the GPU producers and resolve.
mod tiles;
use super::*;
use reference::clouds;

pub(super) use crate::render::surface::tests::oit::SIDE;
const OUTPUT_BYTES: u64 = LANES as u64 * 8;

const FLOAT_READER: &str = include_str!("read_float.wgsl");
fn shader() -> String {
    shader_with_records(FLOAT_READER)
}

fn shader_with_records(reader: &str) -> String {
    compact::shader_source()
        + "\n"
        + reader
        + "\n"
        + include_str!("resolve.wgsl")
        + "\n"
        + include_str!("tiles.wgsl")
        + "\n"
        + include_str!("blend.wgsl")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SampleSort {
    Selection,
    InsertEight,
    NetworkFour,
    NetworkEight,
    ScatterEight,
}

fn pipeline(device: &RenderDevice, entry: &str) -> ComputePipeline {
    sort_pipeline(device, entry, SampleSort::Selection)
}

fn sort_pipeline(device: &RenderDevice, entry: &str, sort: SampleSort) -> ComputePipeline {
    sort_records(device, entry, sort, FLOAT_READER)
}

fn sort_records(
    device: &RenderDevice,
    entry: &str,
    sort: SampleSort,
    reader: &str,
) -> ComputePipeline {
    let network_keys = match sort {
        SampleSort::Selection | SampleSort::InsertEight => 0.,
        SampleSort::NetworkEight | SampleSort::ScatterEight => 8.,
        SampleSort::NetworkFour => 4.,
    };
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("mixed mesh/cloud reference"),
        source: ShaderSource::Wgsl(shader_with_records(reader).into()),
    });
    device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: PipelineCompilationOptions {
            constants: &[
                ("STORAGE_SIDE", f64::from(SIDE)),
                ("NETWORK_KEYS", network_keys),
                ("CONTIGUOUS", f64::from(sort == SampleSort::ScatterEight)),
                ("INSERT_EIGHT", f64::from(sort == SampleSort::InsertEight)),
            ],
            ..default()
        },
        cache: None,
    })
}

#[test]
fn validate_mixed_shader() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

struct Resolve<'a> {
    mesh: gpu::Trial<'a>,
    kernel: ComputePipeline,
    region: [u32; 4],
    gather: compact::Kernels,
    scratch: Scratch,
    layout: Layout,
    world: &'a World,
}

// A uniform flat background and the same private opaque depth for both inputs.
struct Case<'a> {
    name: &'a str,
    panes: &'a [Pane],
    background: Vec4,
    opaque: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Targets {
    Probe,
    Private,
    Camera,
}

impl<'a> Resolve<'a> {
    fn new(app: &'a App, targets: Targets) -> Self {
        let full_view = targets != Targets::Probe;
        let world = app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let route = world.resource::<Route>();
        let limits = device.limits();
        assert!(limits.max_storage_buffers_per_shader_stage >= 8);
        assert!(limits.max_bindings_per_bind_group >= 14);
        let mut layout = route
            .try_layout(
                app.world(),
                world,
                world.get::<ExtractedView>(route.view).unwrap(),
                WinnerFormat::DepthOwner,
                limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size),
            )
            .unwrap();
        let width = layout.size.x;
        if targets != Targets::Camera {
            assert_eq!(width, layout.size.y);
        }
        if !full_view {
            assert_eq!(width, SIZE);
        }
        // The pool clamps to the number of addressable tiles. Reserve for
        // the worst case of these two small clouds, with no sizing readback.
        let capacity = layout
            .words
            .iter()
            .map(|r| {
                let extent = sparse::extent(*r, SIDE);
                extent.x * extent.y
            })
            .sum();
        let pool = sparse::Pool::new(device, &mut layout, SIDE, capacity).unwrap();
        let scratch = Scratch::new(world, &layout, Some(pool), None);
        let kernel = pipeline(device, "resolve_mixed");
        // In the serial trial the gather finishes before mesh capture. Its
        // depth attachment can supply the sample count for the list pass.
        let depths = (targets == Targets::Camera).then(|| {
            (
                world
                    .get::<ViewDepthStencilTexture>(route.view)
                    .unwrap()
                    .texture()
                    .create_view(&default()),
                scratch.atlas.depth.default_view.clone(),
            )
        });
        Self {
            mesh: gpu::Trial::with_capture(world, full_view, layout.size, depths),
            kernel,
            region: if full_view {
                [0, 0, width, layout.size.y]
            } else {
                [X, Y, WIDTH, HEIGHT]
            },
            gather: compact::Kernels::new(device, SIDE, Scan::Full, false),
            scratch,
            layout,
            world,
        }
    }

    fn run(&self, case: &Case, order: &[u32], capacity: usize) -> Vec<[u16; 4]> {
        let device = self.world.resource::<RenderDevice>();
        let queue = self.world.resource::<RenderQueue>();
        let panes = self.mesh.scene(case.panes, case.opaque);
        let mut encoder = device.create_command_encoder(&default());
        let (heads, nodes) = self
            .mesh
            .record_lists(&mut encoder, &panes, order, capacity);
        let frame = Frame {
            world: self.world,
            layout: &self.layout,
            scratch: &self.scratch,
            fades: &[SurfaceFade::Uniform(0.5); 2],
            audit: None,
        };
        frame.gather_with(
            &mut encoder,
            &self.gather.gather,
            Gather::Batched,
            None,
            None,
        );
        let output = self.mesh.storage(OUTPUT_BYTES);
        let group = self.bind(
            &frame,
            &heads,
            &nodes,
            &output,
            case.background,
            &self.kernel,
        );
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.kernel);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(WIDTH / 8, HEIGHT / 8, 4);
        }
        queue.submit([encoder.finish()]);
        read(self.world, &output, OUTPUT_BYTES)
    }

    fn bind(
        &self,
        frame: &Frame,
        heads: &Buffer,
        nodes: &Buffer,
        output: &Buffer,
        background: Vec4,
        kernel: &ComputePipeline,
    ) -> BindGroup {
        MixedInputs {
            depth: &self.mesh.opaque,
            region: self.region,
        }
        .bind(frame, heads, nodes, output, background, kernel)
    }

    fn verify(&self, control: &Evidence, case: &Case) {
        let mut order: Vec<_> = (0..u32::try_from(case.panes.len()).unwrap()).collect();
        let capacity = LANES * case.panes.len();
        let result = self.run(case, &order, capacity);
        if order.len() > 1 {
            order.reverse();
            assert_eq!(result, self.run(case, &order, capacity));
        }
        let mut overlap = 0;
        let mut max_error = 0_f32;
        for (i, rgba) in result.iter().enumerate() {
            let p = u32::try_from(i / 4).unwrap();
            let pixel = UVec2::new(X + p % WIDTH, Y + p / WIDTH);
            let lane = u32::try_from(i % 4).unwrap();
            let mut hits = clouds(control, pixel, lane);
            let xy = pixel.as_vec2() + SAMPLES[i % 4];
            let n = hits.len();
            for (index, pane) in case.panes.iter().enumerate() {
                if let Some(hit) = pane.hit(u32::try_from(index).unwrap(), xy, case.opaque) {
                    hits.push(hit);
                }
            }
            overlap += usize::from(n > 0 && hits.len() > n);
            let expected = composite(case.background, case.opaque, &mut hits);
            let actual = Vec4::from_array(rgba.map(|bits| half::f16::from_bits(bits).to_f32()));
            assert!(
                actual.abs_diff_eq(expected, 0.0005),
                "{} {pixel:?}/{lane} {actual:?} vs {expected:?} {hits:?}",
                case.name
            );
            max_error = max_error.max((actual - expected).abs().max_element());
        }
        assert!(overlap > 0);
        eprintln!(
            "mixed,{},overlap={overlap},lanes={LANES},error={max_error},hash={}",
            case.name,
            blake3::hash(bytemuck::cast_slice(&result))
        );
    }
}

#[test]
#[ignore = "requires a supervised 4x HDR GPU trial"]
fn mixed_samples() {
    let label = supervised_case();
    assert_eq!(label, "mixed");
    let (mut app, camera, actors) = correctness::coloured_arms();
    supervision::admit(&mut app, &label).unwrap();
    for (actor, z) in actors.into_iter().zip([2., -2.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .z = z;
    }
    for z in [12., -12.] {
        let eye = Transform::from_xyz(0., 1., z).looking_at(Vec3::Y, Vec3::Y);
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = eye;
        app.update();
        let control = correctness::compare_half_opacity(&mut app, camera);
        let trial = Resolve::new(&app, Targets::Probe);
        let clip = app.world().get::<Camera>(camera).unwrap().clip_from_view();
        let depths = [96., 160.].map(|x| reference::wall_depth(clip, eye, Vec2::new(x, 128.)));
        let black = Pane::full(depths, Vec3::ZERO);
        let wall = Case {
            name: "wall",
            panes: &[black],
            background: Vec3::Y.extend(1.),
            opaque: 0.,
        };
        eprintln!("mixed_eye={z}");
        trial.verify(&control, &wall);
        let mut mirror = depths;
        mirror.reverse();
        trial.verify(
            &control,
            &Case {
                name: "crossing",
                panes: &[black, Pane::full(mirror, Vec3::Y)],
                background: Vec4::ZERO,
                opaque: 0.,
            },
        );
        trial.verify(
            &control,
            &Case {
                name: "opaque",
                opaque: 0.009,
                ..wall
            },
        );
        // The command must fail closed even if most addresses were valid.
        let rejected = trial.run(&wall, &[0], LANES - 1);
        assert!(
            rejected
                .iter()
                .all(|v| v[3] == half::f16::NEG_ONE.to_bits())
        );
    }
    driver::summary(&mut app, &label).unwrap();
}

// Bind the same GPU producers to both the frozen probes and live camera.
struct MixedInputs<'a> {
    depth: &'a TextureView,
    region: [u32; 4],
}
impl MixedInputs<'_> {
    fn bind(
        &self,
        frame: &Frame,
        heads: &Buffer,
        nodes: &Buffer,
        output: &Buffer,
        background: Vec4,
        kernel: &ComputePipeline,
    ) -> BindGroup {
        let device = frame.world.resource::<RenderDevice>();
        let route = frame.world.resource::<Route>();
        let pages = frame.world.resource::<RenderAssets<GpuShaderBuffer>>();
        // Reserve the eighth storage binding for mesh fragments. Reject
        // multiple point pages until we have a binding strategy for them.
        assert!((1..=32).contains(&route.draws.len()));
        let page = gather::point_page(frame.world, route.draws[0].0);
        assert!(
            route
                .draws
                .iter()
                .all(|(draw, _)| gather::point_page(frame.world, *draw) == page)
        );
        let points = &pages.get(page).unwrap().buffer;
        let (centres, _) = frame
            .world
            .resource::<SkinningScratch>()
            .posed_centres()
            .unwrap();
        let jobs: Vec<_> = (0..route.draws.len()).map(frame.jobs()).collect();
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("mixed cloud jobs"),
            contents: bytemuck::cast_slice(&jobs),
            usage: BufferUsages::STORAGE,
        });
        let region = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("mesh capture region"),
            contents: bytemuck::cast_slice(&[self.region, background.to_array().map(f32::to_bits)]),
            usage: BufferUsages::UNIFORM,
        });
        let slots = &frame.scratch.pool.as_ref().unwrap().slots;
        let entries = DynamicBindGroupEntries::new_with_indices((
            (2, points.as_entire_binding()),
            (3, centres.as_entire_binding()),
            (6, self.depth),
            (7, nodes.as_entire_binding()),
            (8, output.as_entire_binding()),
            (9, params.as_entire_binding()),
            (10, heads.as_entire_binding()),
            (11, slots.as_entire_binding()),
            (12, region.as_entire_binding()),
            (13, frame.scratch.winners.as_entire_binding()),
        ));
        device.create_bind_group(
            "independent mesh and cloud inputs",
            &kernel.get_bind_group_layout(0).into(),
            &entries,
        )
    }
}
