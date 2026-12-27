//! Stage 6B. Change just the last dispatch, including the cost of the
//! pipeline switch. No subgroup shader is compiled for the portable path.
use super::*;

fn shader() -> String {
    SHADER.to_owned() + include_str!("exchange.wgsl")
}

#[test]
fn final_jump_shader_validates() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

pub(super) struct LastJump {
    pub(super) pipeline: ComputePipeline,
    pub(super) group: BindGroup,
}

impl LastJump {
    pub(super) fn new(trial: &Trial, field: &Field) -> Self {
        assert_eq!(trial.mode, 2);
        assert_eq!(STEPS, [0, 16, 8, 4, 2, 1]);
        let device = trial.world.resource::<RenderDevice>();
        assert!(
            device
                .wgpu_device()
                .features()
                .contains(wgpu::Features::SUBGROUP)
        );
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("exchange outline columns"),
            source: ShaderSource::Wgsl(shader().into()),
        });
        let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some("share final jump"),
            layout: None,
            module: &module,
            entry_point: Some("exchange_columns"),
            compilation_options: PipelineCompilationOptions {
                constants: &[("RELATIVE", 1.)],
                ..default()
            },
            cache: None,
        });
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("final jump dimensions"),
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::cast_slice(&[trial.size.x, trial.size.y, 1, BASE.width]),
        });
        let group = device.create_bind_group(
            "last jump",
            &pipeline.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                field.seeds[0].as_entire_binding(),
                field.seeds[1].as_entire_binding(),
            )),
        );
        Self { pipeline, group }
    }
}

// Replay each prefix so a later jump cannot hide an earlier difference.
// Use the 9D loop as the independent oracle and check both slots in order.
pub(super) fn verify_prefixes(trial: &Trial, field: &Field, build: &Propagation, jump: &LastJump) {
    let world = trial.world;
    let reference = trial.frame(&trial.fresh, Revisions::default(), BASE);
    let device = world.resource::<RenderDevice>();
    for (index, step) in STEPS.into_iter().enumerate() {
        let mut e = device.create_command_encoder(&default());
        reference
            .build
            .dispatch_groups(&mut e, &reference.build.passes[..=index]);
        dispatch(&mut e, build, index + 1, Some(jump), None);
        world.resource::<RenderQueue>().submit([e.finish()]);
        let fetch = |f: &Field| {
            let buffer = &f.seeds[index % 2];
            read::<u32>(world, buffer, buffer.size())
        };
        let expected = fetch(&trial.fresh);
        let actual = fetch(field);
        if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "step {step}, pixel {}, sample {}, slot {}: {} vs {}",
                i / 8,
                (i / 2) % 4,
                i % 2,
                actual[i],
                expected[i]
            );
        }
    }
    eprintln!(
        "jump_prefixes,{},{},{}",
        trial.size.x,
        trial.size.y,
        STEPS.len()
    );
}

pub(super) fn fixtures(world: &World) {
    // Partial bottom/right workgroups. Independent sample planes isolate
    // a horizontal workgroup boundary, a vertical wave boundary and ties.
    let size = UVec2::new(35, 31);
    let n = (size.x * size.y * 4) as usize;
    let mut edge = Scene {
        size,
        layers: vec![vec![[0u32; 3]; n]; 3],
        wall: vec![0; n],
    };
    for (x, y, sample, owner) in [
        (16, 7, 0, 0),
        (10, 2, 1, 1),
        (14, 16, 2, 0),
        (16, 16, 2, 1),
        (15, 15, 2, 2),
        (0, 0, 3, 1),
        (34, 30, 3, 2),
    ] {
        edge.layers[owner][(y * 35 + x) * 4 + sample][0] = 1f32.to_bits();
    }
    for scene in [edge, Scene::probes()] {
        let trial = Trial::new(world, &scene, 2);
        trial.upload(&scene, true);
        let build = Propagation::new(
            world.resource::<RenderDevice>(),
            &trial.module,
            &trial.input,
            &trial.cached.seeds,
            trial.size,
            (2, BASE.width),
            SeedPath::ExplicitPair,
        );
        let jump = LastJump::new(&trial, &trial.cached);
        verify_prefixes(&trial, &trial.cached, &build, &jump);
    }
}

pub(super) fn compare(world: &World, field: &Field, frames: &[Frame; 2], jump: &LastJump) {
    // Four A/A pairs and four A/B pairs per movement. Reverse each order
    // on the second process. The cache is invalidated on every pan step.
    let reverse = std::env::var_os("RWR_REVERSE_JUMPS").is_some();
    // At 4K the DX12 replay can exceed the 15 s no-frame watchdog.
    // Split by motion and run two pairs of each kind per process. Keep
    // the warm-ups, sample count and supervision boundaries unchanged.
    let split = std::env::var("RWR_JUMP_MOTION").ok();
    assert!(matches!(split.as_deref(), None | Some("forced" | "pan")));
    let pairs = if split.is_some() { 2 } else { 4 };
    for pan in [false, true] {
        let motion = if pan { "pan" } else { "forced" };
        if split.as_deref().is_some_and(|name| name != motion) {
            continue;
        }
        for block in 0..2 * pairs {
            let first = block >= pairs && ((block % 2 == 1) ^ reverse);
            for (position, exchange) in [first, block >= pairs && !first].into_iter().enumerate() {
                let name = format!(
                    "{motion}-{block}-{position}-{}",
                    if exchange { "share" } else { "direct" }
                );
                wave_review::measure(world, &name, &PHASES, |e, n, marks| {
                    let i = if pan { 1 - n % 2 } else { 0 };
                    assert!(encode(
                        e,
                        field,
                        &frames[i],
                        !pan,
                        marks,
                        exchange.then_some(jump)
                    ));
                });
            }
        }
    }
}
