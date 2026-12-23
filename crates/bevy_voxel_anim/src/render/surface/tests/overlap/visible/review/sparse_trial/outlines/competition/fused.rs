//! Stage 9C. Keep the dense relative prefix (seed, 16, 8) identical.
//! Compare three global jumps with one workgroup-local dispatch.
use super::*;

const PREFIX: usize = 3;
const EDGE: usize = 16;
const PATCH: usize = EDGE + 2 * (4 + 2 + 1);

fn shader(slots: u32) -> String {
    assert!((1..=2).contains(&slots));
    let words = 2 * PATCH * PATCH * slots as usize;
    format!(
        "{SHADER}\nconst PATCH_WORDS: u32 = {words}u;\n{}",
        include_str!("fused.wgsl")
    )
}

fn kernel(device: &RenderDevice, slots: u32) -> ComputePipeline {
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("fused outline jumps"),
        source: ShaderSource::Wgsl(shader(slots).into()),
    });
    device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("fused 4/2/1"),
        layout: None,
        module: &module,
        entry_point: Some("fuse_late"),
        compilation_options: PipelineCompilationOptions {
            constants: &[("K", f64::from(slots)), ("RELATIVE", 1.)],
            ..default()
        },
        cache: None,
    })
}

// Freeze the result of jump 8 for isolated tail timings. The earlier
// global passes overwrite scratch[0] during both complete replays.
fn bindings(
    device: &RenderDevice,
    pipe: &ComputePipeline,
    size: UVec2,
    src: &Buffer,
    dst: &Buffer,
) -> BindGroup {
    let params = device.create_buffer_with_data(&BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&[size.x, size.y, 4, 12]),
        usage: BufferUsages::UNIFORM,
    });
    device.create_bind_group(
        "late outline jumps",
        &pipe.get_bind_group_layout(0).into(),
        &BindGroupEntries::sequential((
            params.as_entire_binding(),
            src.as_entire_binding(),
            dst.as_entire_binding(),
        )),
    )
}

struct Replay<'a> {
    world: &'a World,
    size: UVec2,
    dense: Propagation,
    fused: Propagation,
    scratch: [Buffer; 2],
}

impl<'a> Replay<'a> {
    fn new(world: &'a World, size: UVec2, masks: &[u32], slots: u32) -> Self {
        assert_eq!(STEPS, [0, 16, 8, 4, 2, 1]);
        assert!(relative::fits(&STEPS));
        let device = world.resource::<RenderDevice>();
        let limits = device.limits();
        let bytes = 4 * u64::from(slots) * u64::try_from(masks.len()).unwrap();
        assert!(bytes <= limits.max_storage_buffer_binding_size);
        assert!(2 * 30 * 30 * slots * 4 <= limits.max_compute_workgroup_storage_size);
        assert!(limits.max_compute_invocations_per_workgroup >= 256);
        let input = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("exposed owners"),
            contents: bytemuck::cast_slice(masks),
            usage: BufferUsages::STORAGE,
        });
        let scratch = std::array::from_fn(|_| {
            device.create_buffer(&BufferDescriptor {
                label: Some("outline field"),
                size: bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("separate outline jumps"),
            source: ShaderSource::Wgsl(SHADER.into()),
        });
        let mode = if slots == 1 { 0 } else { 2 };
        let dense = Propagation::new(
            device,
            &module,
            &input,
            &scratch,
            size,
            (mode, 12),
            SeedPath::Relative,
        );
        let kernel = kernel(device, slots);
        let pass = bindings(device, &kernel, size, &scratch[0], &scratch[1]);
        let fused = Propagation {
            kernel,
            passes: vec![pass],
            groups: dense.groups,
        };
        Self {
            world,
            size,
            dense,
            fused,
            scratch,
        }
    }

    fn capture(&self, encode: impl FnOnce(&mut CommandEncoder), index: usize) -> Vec<u32> {
        let mut encoder = self
            .world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        encode(&mut encoder);
        self.world
            .resource::<RenderQueue>()
            .submit([encoder.finish()]);
        let buffer = &self.scratch[index];
        read(self.world, buffer, buffer.size())
    }

    fn prefix(&self, encoder: &mut CommandEncoder) {
        self.dense
            .dispatch_groups(encoder, &self.dense.passes[..PREFIX]);
    }

    fn complete(&self, encoder: &mut CommandEncoder) {
        self.prefix(encoder);
        self.fused.dispatch(encoder);
    }

    fn verify(&self, slots: u32) -> Vec<u32> {
        let expected = self.capture(|e| self.dense.dispatch(e), 1);
        // Poison the destination so a missing partial workgroup cannot
        // appear to pass by leaving the preceding reference untouched.
        let mut actual = self.capture(
            |e| {
                self.prefix(e);
                e.clear_buffer(&self.scratch[1], 0, None);
                self.fused.dispatch(e);
            },
            1,
        );
        verify_words(&expected, &actual, slots, self.size);
        for (i, seed) in actual.iter_mut().enumerate() {
            let pixel = u32::try_from(i).unwrap() / (4 * slots);
            let at = UVec2::new(pixel % self.size.x, pixel / self.size.x);
            *seed = relative::decode(*seed, at, self.size);
        }
        actual
    }

    fn profile(&self, slots: u32) {
        let device = self.world.resource::<RenderDevice>();
        let prefix = self.capture(|e| self.prefix(e), 0);
        let frozen = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("frozen jump 8"),
            contents: bytemuck::cast_slice(&prefix),
            usage: BufferUsages::STORAGE,
        });
        let separate = bindings(
            device,
            &self.dense.kernel,
            self.size,
            &frozen,
            &self.scratch[1],
        );
        let together = bindings(
            device,
            &self.fused.kernel,
            self.size,
            &frozen,
            &self.scratch[1],
        );
        let tail = |encoder: &mut CommandEncoder| {
            self.dense.dispatch_groups(
                encoder,
                std::iter::once(&separate).chain(&self.dense.passes[PREFIX + 1..]),
            );
        };
        let fused = |encoder: &mut CommandEncoder| self.fused.dispatch_groups(encoder, [&together]);
        let expected = self.capture(tail, 1);
        let actual = self.capture(fused, 1);
        verify_words(&expected, &actual, slots, self.size);

        // Count logical global traffic before the measured series. A dense
        // neighbour read stops after the first EMPTY word for that lane.
        let four = self.capture(|e| self.dense.dispatch_groups(e, [&separate]), 1);
        let two = self.capture(
            |e| self.dense.dispatch_groups(e, [&self.dense.passes[4]]),
            0,
        );
        traffic(self.size, slots, [&prefix, &four, &two]);
        contours::dilation::measure(
            self.world,
            ["separate", "fused", "separate-tail", "fused-tail"],
            16,
            8,
            |encoder, i| match i {
                0 => self.dense.dispatch(encoder),
                1 => self.complete(encoder),
                2 => tail(encoder),
                _ => fused(encoder),
            },
        );
    }
}

fn verify_words(expected: &[u32], actual: &[u32], slots: u32, size: UVec2) {
    assert_eq!(expected.len(), actual.len());
    if let Some(i) = expected.iter().zip(actual).position(|(a, b)| a != b) {
        let p = i / slots as usize / 4;
        panic!(
            "mismatch at ({},{}), lane {}, slot {}: {:08x} vs {:08x}",
            p % size.x as usize,
            p / size.x as usize,
            i / slots as usize % 4,
            i % slots as usize,
            expected[i],
            actual[i]
        );
    }
}

fn expanded_axis(n: usize, pad: usize) -> usize {
    (0..n)
        .step_by(EDGE)
        .map(|start| (start + EDGE + pad).min(n) - start.saturating_sub(pad))
        .sum()
}

fn traffic(size: UVec2, slots: u32, fields: [&[u32]; 3]) {
    let (w, h) = (size.x as usize, size.y as usize);
    let mut reads = 0usize;
    for (words, jump) in fields.into_iter().zip([4, 2, 1]) {
        for (i, seeds) in words.chunks_exact(slots as usize).enumerate() {
            let x = i / 4 % w;
            let y = i / 4 / w;
            let neighbours =
                |v: usize, n: usize| 1 + usize::from(v >= jump) + usize::from(v + jump < n);
            let count = 1 + usize::from(slots == 2 && seeds[0] != u32::MAX);
            reads += neighbours(x, w) * neighbours(y, h) * count;
        }
    }
    let expanded = |pad| expanded_axis(w, pad) * expanded_axis(h, pad);
    let samples = 4 * slots as usize;
    let separate = 4 * (reads + 3 * w * h * samples);
    let fused = 4 * (expanded(7) + w * h) * samples;
    eprintln!(
        "traffic,{separate},{fused},{},{},{}",
        expanded(7),
        expanded(3),
        expanded(1)
    );
}

pub(super) fn run(world: &World, scene: &Scene, timing: bool) {
    let masks = scene.boundaries();
    let size = scene.size;
    for slots in [1, 2] {
        if timing && (slots == 1) != (scene.layers.len() == 1) {
            continue;
        }
        let trial = Replay::new(world, size, &masks, slots);
        let decoded = trial.verify(slots);
        eprintln!("fused,{},{},{},{}", size.x, size.y, slots, decoded.len());
        if timing {
            trial.profile(slots);
        } else {
            combined::save(
                if slots == 1 { "nearest-12" } else { "two-12" },
                bytemuck::cast_slice(&decoded),
            );
        }
    }
    if !timing {
        // One pixel of the last workgroup remains in each dimension.
        // Lane 3 is empty. Lanes 0..2 exercise corners, a tie across the
        // x=16 boundary and five coincident sources around the centre.
        let size = UVec2::new(65, 33);
        let at = |x: usize, y: usize| (65 * y + x) * 4;
        let mut board = vec![0u32; 65 * 33 * 4];
        board[0] = 1;
        board[at(64, 32)] = 1 << 31;
        board[at(15, 16) + 1] = 1;
        board[at(17, 16) + 1] = 1;
        board[at(32, 16) + 2] = 31;
        for slots in [1, 2] {
            let result = Replay::new(world, size, &board, slots).verify(slots);
            let first = |i: usize| result[i * slots as usize];
            assert_eq!(first(at(31, 31)), 0);
            assert_eq!(first(at(16, 16) + 1), 16 * 65 + 15);
            assert_eq!(first(at(32, 16) + 3), u32::MAX);
        }
    }
}

#[test]
fn fused_shaders_fit_the_patch() {
    assert_eq!(PATCH, 30);
    for slots in [1, 2] {
        let module = naga::front::wgsl::parse_str(&shader(slots)).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
    assert_eq!(expanded_axis(16, 7), 16);
    assert_eq!(expanded_axis(17, 7), 17 + 8);
    assert_eq!(expanded_axis(48, 7), 48 + 28);
}
