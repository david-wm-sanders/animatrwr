//! Plan 33. Isolate the glow from the sharp contours on a frozen cloud.
use super::*;
pub(in super::super::super::super) mod exchange;

const MODES: [&str; 4] = ["full-blur", "half", "half-blur", "full"];
const REACH: u32 = 16;

fn shader() -> String {
    super::shader() + "\n" + include_str!("glow.wgsl")
}

struct Path {
    passes: Vec<(ComputePipeline, BindGroup, UVec2)>,
}

impl Path {
    fn new(
        inputs: &Inputs<'_>,
        module: &wgpu::ShaderModule,
        size: UVec2,
        scale: u32,
        blur: bool,
        quadratic: bool,
    ) -> Self {
        let radius = REACH / scale;
        let grid = size / scale;
        let kernel = |entry| {
            inputs
                .device
                .create_compute_pipeline(&RawComputePipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    module,
                    entry_point: Some(entry),
                    compilation_options: PipelineCompilationOptions {
                        constants: &[
                            ("STORAGE_SIDE", f64::from(TILE)),
                            ("REACH", f64::from(radius)),
                            ("SCALE", f64::from(scale)),
                            ("QUADRATIC", f64::from(u8::from(quadratic))),
                        ],
                        ..default()
                    },
                    cache: None,
                })
        };
        let mut passes = Vec::new();
        let mut push = |pipeline, step, dims: UVec2| {
            let first = passes.is_empty();
            let (pipe, group) =
                inputs.bind(pipeline, grid, step, 1 - passes.len() % 2, first, !first);
            passes.push((
                pipe,
                group,
                UVec2::new(dims.x.div_ceil(16), dims.y.div_ceil(16)),
            ));
        };
        push(kernel("glow_seed"), 0, grid);
        let flood = kernel("glow_jump");
        for shift in (0..=radius.ilog2()).rev() {
            push(flood.clone(), 1 << shift, grid);
        }
        if blur {
            let filter = kernel("glow_blur");
            push(filter.clone(), 0, grid);
            push(filter, 1, grid);
        }
        if scale == 2 {
            push(kernel("glow_reconstruct"), 0, size);
        }
        // Seed plus five jumps ends in buffer zero. At half resolution,
        // reconstruction replaces one jump. Filtering adds two passes.
        assert!(passes.len().is_multiple_of(2));
        Self { passes }
    }

    fn dispatch(&self, encoder: &mut CommandEncoder) {
        self.dispatch_profiled(encoder, None);
    }

    fn dispatch_profiled(
        &self,
        encoder: &mut CommandEncoder,
        marks: Option<wave_review::Marks<'_>>,
    ) {
        for (i, (pipe, group, groups)) in self.passes.iter().enumerate() {
            if i > 0
                && let Some(m) = marks
            {
                encoder.write_timestamp(m.set, m.start + u32::try_from(i).unwrap());
            }
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(groups.x, groups.y, 4);
        }
    }
}

pub(in super::super::super::super) fn run(app: &mut App, surface: &Surface) {
    assert_eq!(surface.fades.len(), 1);
    let task = std::env::var("RWR_OUTLINE_PASS").unwrap();
    let timing = matches!(task.as_str(), "glow-gpu" | "glow-profile");
    if timing {
        supervision::admit_timing(app, "glow timings").unwrap();
        app.update();
        memory_readings(app, "before");
    }
    select(app, true);
    let world = app.sub_app(RenderApp).world();
    let _main = Snapshot::new(world, surface);
    let [x, y, right, bottom, ..] = surface.layout.words[0];
    // Include the two half-size filter margins. Snap the reduction grid to
    // the viewport, so moving the character never changes its sampling phase.
    let pad = UVec2::splat(REACH + 4);
    let origin = UVec2::new(x, y).saturating_sub(pad) / 2 * 2;
    let end = (UVec2::new(right, bottom) + pad).min(surface.layout.size);
    let size = UVec2::new(end.x.next_multiple_of(2), end.y.next_multiple_of(2)) - origin;
    let inputs = Inputs::new(world, surface, origin, size, 0);
    let module = inputs
        .device
        .create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("Euclidean glow"),
            source: ShaderSource::Wgsl(shader().into()),
        });
    let paths = [(1, true), (2, false), (2, true), (1, false)]
        .map(|(scale, blur)| Path::new(&inputs, &module, size, scale, blur, false));
    eprintln!(
        "glow_window,{},{},{},{}",
        origin.x, origin.y, size.x, size.y
    );
    if timing {
        if task == "glow-profile" {
            wave_review::neighbours(world);
            let phases = [
                "seed",
                "jump8",
                "jump4",
                "jump2",
                "jump1",
                "horizontal",
                "vertical",
                "reconstruct",
            ];
            let path = &paths[2];
            assert_eq!(path.passes.len(), phases.len());
            wave_review::measure(world, "glow", &phases, |e, _, marks| {
                path.dispatch_profiled(e, marks);
            });
            let result = &inputs.buffers[0];
            let weights = read::<f32>(world, result, result.size());
            assert!(weights.iter().all(|v| (0.0..=1.0).contains(v)));
            assert!(weights.iter().any(|v| *v > 0.99));
            let path = std::path::PathBuf::from(std::env::var_os("RWR_CONTOURS").unwrap());
            std::fs::File::create_new(path.with_extension("half-blur.bin"))
                .unwrap()
                .write_all(bytemuck::cast_slice(&weights))
                .unwrap();
            eprintln!("glow_hash,{}", blake3::hash(bytemuck::cast_slice(&weights)));
        } else {
            dilation::measure(world, MODES, REACH, 24, |encoder, mode| {
                paths[mode].dispatch(encoder);
            });
        }
        app.update();
        memory_readings(app, "after");
    } else {
        let path = std::path::PathBuf::from(std::env::var_os("RWR_CONTOURS").unwrap());
        for (mode, passes) in MODES.iter().zip(paths) {
            let mut encoder = inputs.device.create_command_encoder(&default());
            passes.dispatch(&mut encoder);
            world.resource::<RenderQueue>().submit([encoder.finish()]);
            let result = &inputs.buffers[0];
            let weights = read::<f32>(world, result, result.size());
            assert!(weights.iter().all(|v| (0.0..=1.0).contains(v)));
            assert!(weights.iter().any(|v| *v > 0.99));
            std::fs::File::create_new(path.with_extension(format!("{mode}.bin")))
                .unwrap()
                .write_all(bytemuck::cast_slice(&weights))
                .unwrap();
        }
    }
}

// Resolve one independent halo from each real source before comparing
// candidate lists. Use the same aligned window and a distinct draw job.
pub(in super::super::super::super) fn halo(
    world: &World,
    surface: &Surface,
    draw: usize,
    origin: UVec2,
    size: UVec2,
    quadratic: bool,
) -> Vec<f32> {
    let inputs = Inputs::new(world, surface, origin, size, draw);
    let module = inputs
        .device
        .create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("owner glow"),
            source: ShaderSource::Wgsl(shader().into()),
        });
    let path = Path::new(&inputs, &module, size, 2, true, quadratic);
    let mut encoder = inputs.device.create_command_encoder(&default());
    path.dispatch(&mut encoder);
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    read(world, &inputs.buffers[0], inputs.buffers[0].size())
}

#[test]
fn glow_shader_validates() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
