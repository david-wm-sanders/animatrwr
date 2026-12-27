//! Plan 38 6C. Swap one separable blur dispatch. Leave reduction,
//! propagation, the other axis and bilinear reconstruction untouched.
use super::*;

const PHASES: [&str; 8] = [
    "seed",
    "jump8",
    "jump4",
    "jump2",
    "jump1",
    "horizontal",
    "vertical",
    "reconstruct",
];

fn shader() -> String {
    super::shader() + include_str!("exchange.wgsl")
}

#[test]
fn blur_exchange_validates() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

fn paths(inputs: &Inputs<'_>, size: UVec2, vertical: bool) -> [Path; 2] {
    let device = inputs.device;
    assert!(
        device
            .wgpu_device()
            .features()
            .contains(wgpu::Features::SUBGROUP)
    );
    let module = |source: String| {
        device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("half-resolution glow trial"),
            source: ShaderSource::Wgsl(source.into()),
        })
    };
    let direct = Path::new(inputs, &module(super::shader()), size, 2, true, false);
    assert_eq!(direct.passes.len(), PHASES.len());
    let entry = if vertical { "blur_y" } else { "blur_x" };
    let kernel = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: &module(shader()),
        entry_point: Some(entry),
        compilation_options: default(),
        cache: None,
    });
    let (pipe, group) = inputs.bind(
        kernel,
        size / 2,
        u32::from(vertical),
        usize::from(vertical),
        false,
        true,
    );
    let mut passes = direct.passes.clone();
    let i = 5 + usize::from(vertical);
    passes[i] = (pipe, group, passes[i].2);
    [direct, Path { passes }]
}

// Inspect each intermediate in a separate replay. The two buffers alternate,
// starting with seed IDs in buffer 1. Only reconstruction uses the full size.
fn compare(world: &World, inputs: &Inputs<'_>, paths: &[Path; 2], fixture: &[f32]) -> Vec<f32> {
    let queue = world.resource::<RenderQueue>();
    let mut result = Vec::new();
    for end in 6..=8 {
        let [direct, share] = paths.each_ref().map(|path| {
            let start = if fixture.is_empty() {
                0
            } else {
                queue.write_buffer(&inputs.buffers[1], 0, bytemuck::cast_slice(fixture));
                5
            };
            let mut encoder = inputs.device.create_command_encoder(&default());
            Path {
                passes: path.passes[start..end].to_vec(),
            }
            .dispatch(&mut encoder);
            queue.submit([encoder.finish()]);
            let buffer = &inputs.buffers[end % 2];
            let bytes = if end == 8 {
                buffer.size()
            } else {
                buffer.size() / 4
            };
            read::<f32>(world, buffer, bytes)
        });
        let bytes = bytemuck::cast_slice::<_, u8>(&direct);
        assert!(
            bytes == bytemuck::cast_slice(&share),
            "blur mismatch after {}",
            PHASES[end - 1]
        );
        assert!(share.iter().all(|v| (0.0..=1.0).contains(v)));
        eprintln!(
            "blur_hash,{},{},{}",
            if fixture.is_empty() { "scene" } else { "edge" },
            PHASES[end - 1],
            blake3::hash(bytes)
        );
        result = share;
    }
    result
}

pub(in super::super::super::super) fn run(
    world: &World,
    surface: &Surface,
    draw: usize,
    origin: UVec2,
    size: UVec2,
    vertical: bool,
) -> Vec<f32> {
    if draw == 0 {
        // Separate samples exercise a thin diagonal, a workgroup seam and
        // opposite corners in a partially occupied final workgroup.
        let dims = UVec2::new(70, 62);
        let inputs = Inputs::new(world, surface, UVec2::ZERO, dims, 0);
        let mut taps = vec![0.; 35 * 31 * 4];
        for y in 0..31 {
            taps[(y * 35 + y) * 4] = 1.;
            taps[(y * 35 + 15) * 4 + 1] = 0.5;
        }
        taps[2] = 1.;
        *taps.last_mut().unwrap() = 0.75;
        compare(world, &inputs, &paths(&inputs, dims, vertical), &taps);
    }
    let inputs = Inputs::new(world, surface, origin, size, draw);
    let variants = paths(&inputs, size, vertical);
    let weights = compare(world, &inputs, &variants, &[]);
    if let Ok(expected) = std::env::var("RWR_BLUR_HASH") {
        assert_eq!(
            blake3::hash(bytemuck::cast_slice(&weights)).to_string(),
            expected
        );
    }
    if surface.fades.len() == 1 && std::env::var_os("RWR_TIME_BLUR").is_some() {
        let reverse = std::env::var_os("RWR_REVERSE_BLUR").is_some();
        for block in 0..8 {
            let first = block >= 4 && ((block % 2 == 1) ^ reverse);
            for (place, share) in [first, block >= 4 && !first].into_iter().enumerate() {
                let name = format!("{block}-{place}-{}", if share { "share" } else { "direct" });
                wave_review::measure(world, &name, &PHASES, |e, _, marks| {
                    variants[usize::from(share)].dispatch_profiled(e, marks);
                });
            }
        }
    }
    weights
}
