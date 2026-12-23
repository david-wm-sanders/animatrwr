//! Stage 9A. Keep the Stage 6 dense kernel as the control and change
//! only which tiles participate and how many owners each lane tracks.
use super::*;

const CLASSIFIER: &str = include_str!("classify.wgsl");
const TILE_EDGE: u32 = 8;
const REACH: u32 = 16 + 8 + 4 + 2 + 1;
const HALO: u32 = REACH.div_ceil(TILE_EDGE);

struct Work {
    grid: UVec2,
    collect: (ComputePipeline, BindGroup),
    classify: (ComputePipeline, BindGroup),
    masks: Buffer,
    lists: Buffer,
    reset: Buffer,
    args: Buffer,
}

impl Work {
    fn new(device: &RenderDevice, scene: &Scene, scratch: &[Buffer; 2]) -> Self {
        let size = scene.size;
        let grid = (size + UVec2::splat(TILE_EDGE - 1)) / TILE_EDGE;
        let count = grid.x * grid.y;
        assert!(count <= device.limits().max_compute_workgroups_per_dimension);
        // As in Stage 6, prepare the frozen input outside GPU timings.
        // Include interior and obscured samples for independent expansion.
        assert!(scene.layers.len() <= 32);
        let mut pixels = vec![0u32; scene.wall.len() / 4];
        for (owner, layer) in scene.layers.iter().enumerate() {
            for (bits, lanes) in pixels.iter_mut().zip(layer.as_chunks::<4>().0) {
                if lanes.iter().any(|hit| hit[0] != 0) {
                    *bits |= 1 << owner;
                }
            }
        }
        let init = |words: &[u32], usage| {
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(words),
                usage,
            })
        };
        let buffer = |words, usage| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size: u64::from(words) * 4,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | usage,
            })
        };
        let params = init(&[size.x, size.y, grid.x, grid.y], BufferUsages::UNIFORM);
        let input = init(&pixels, BufferUsages::STORAGE);
        let sources = buffer(count, BufferUsages::empty());
        let masks = buffer(count, BufferUsages::empty());
        let lists = buffer(2 * count, BufferUsages::empty());
        let reset = init(&[0, 1, 4, 0, 1, 4], BufferUsages::COPY_SRC);
        let args = buffer(6, BufferUsages::COPY_DST | BufferUsages::INDIRECT);
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("outline tile classifier"),
            source: ShaderSource::Wgsl(CLASSIFIER.into()),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: default(),
                cache: None,
            })
        };
        let collect = pipeline("collect");
        let first = device.create_bind_group(
            "source tiles",
            &collect.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                input.as_entire_binding(),
                sources.as_entire_binding(),
            )),
        );
        let classify = pipeline("classify");
        let second = device.create_bind_group(
            "expanded tiles",
            &classify.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (0, params.as_entire_binding()),
                (2, sources.as_entire_binding()),
                (3, masks.as_entire_binding()),
                (4, lists.as_entire_binding()),
                (5, args.as_entire_binding()),
                (6, scratch[0].as_entire_binding()),
                (7, scratch[1].as_entire_binding()),
            )),
        );
        Self {
            grid,
            collect: (collect, first),
            classify: (classify, second),
            masks,
            lists,
            reset,
            args,
        }
    }

    fn prepare(&self, encoder: &mut CommandEncoder) {
        encoder.copy_buffer_to_buffer(&self.reset, 0, &self.args, 0, self.reset.size());
        for (kernel, group) in [&self.collect, &self.classify] {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(kernel);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(self.grid.x, self.grid.y, 1);
        }
    }

    fn propagate(&self, encoder: &mut CommandEncoder, kernels: &[Propagation; 2]) {
        for step in 0..STEPS.len() {
            let mut pass = encoder.begin_compute_pass(&default());
            for (path, offset) in kernels.iter().zip([0, 12]) {
                pass.set_pipeline(&path.kernel);
                pass.set_bind_group(0, &*path.passes[step], &[]);
                pass.dispatch_workgroups_indirect(&self.args, offset);
            }
        }
    }

    fn verify(&self, world: &World, scene: &Scene) -> Vec<u32> {
        let masks = read::<u32>(world, &self.masks, self.masks.size());
        let args = read::<u32>(world, &self.args, self.args.size());
        let lists = read::<u32>(world, &self.lists, self.lists.size());
        let expected = expanded(scene);
        assert_eq!(masks.len(), expected.len());
        let mut counts = [0; 4];
        for (i, (&actual, want)) in masks.iter().zip(expected).enumerate() {
            assert_eq!(actual, want, "owner mask at tile {i}");
            counts[actual.count_ones().min(3) as usize] += 1;
        }
        assert_eq!(args, [counts[1], 1, 4, counts[2] + counts[3], 1, 4]);
        for (bucket, chunk) in lists.chunks_exact(masks.len()).enumerate() {
            let mut actual = chunk[..args[3 * bucket] as usize].to_vec();
            actual.sort_unstable();
            let want = masks
                .iter()
                .enumerate()
                .filter(|(_, m)| m.count_ones().min(2) as usize == bucket + 1)
                .map(|(i, _)| u32::try_from(i).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(actual, want);
        }
        eprintln!(
            "tiles,{},{},{},{},{},{}",
            self.grid.x, self.grid.y, counts[0], counts[1], counts[2], counts[3]
        );
        masks
    }
}

// CPU scatter is deliberately independent of the GPU's neighbourhood gather.
fn expanded(scene: &Scene) -> Vec<u32> {
    let stride = scene.size.x as usize;
    let w = stride.div_ceil(8);
    let h = (scene.size.y as usize).div_ceil(8);
    let mut masks = vec![0; w * h];
    let pad = HALO as usize;
    for (owner, layer) in scene.layers.iter().enumerate() {
        let mut marked = vec![false; w * h];
        for (i, hit) in layer.iter().enumerate() {
            if hit[0] == 0 {
                continue;
            }
            let x = i / 4 % stride / 8;
            let y = i / 4 / stride / 8;
            if std::mem::replace(&mut marked[y * w + x], true) {
                continue;
            }
            for row in y.saturating_sub(pad)..=(y + pad).min(h - 1) {
                for col in x.saturating_sub(pad)..=(x + pad).min(w - 1) {
                    masks[row * w + col] |= 1 << owner;
                }
            }
        }
    }
    masks
}

// Run the dense reference and the classifier on exactly the same frozen input.
// Clear to zero (a valid red seed) before replay so skipped tiles must actively
// remove stale values. No readback or validation enters a measured interval.
pub(super) fn run(world: &World, scene: &Scene, timing: bool) -> Vec<u32> {
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let size = scene.size;
    let bytes = u64::try_from(scene.wall.len()).unwrap() * 8;
    assert!(scene.wall.len() / 4 < 1 << 24);
    assert!(bytes <= device.limits().max_storage_buffer_binding_size);
    let allocate = |size| {
        std::array::from_fn(|_| {
            device.create_buffer(&BufferDescriptor {
                label: Some("owner lanes"),
                size,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            })
        })
    };
    let scratch = allocate(bytes);
    let work = Work::new(device, scene, &scratch);
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("outline owner propagation"),
        source: ShaderSource::Wgsl(SHADER.into()),
    });
    let input = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("exposed outline owners"),
        contents: bytemuck::cast_slice(&scene.boundaries()),
        usage: BufferUsages::STORAGE,
    });
    let build = |buffers: &[Buffer; 2], mode, path| {
        Propagation::new(device, &module, &input, buffers, size, (mode, 12), path)
    };
    let dense = build(&scratch, 2, SeedPath::Dense);
    let tiled = [0, 2].map(|mode| build(&scratch, mode, SeedPath::Tiles(&work.lists)));
    let mut encoder = device.create_command_encoder(&default());
    dense.dispatch(&mut encoder);
    queue.submit([encoder.finish()]);
    let expected = read::<u32>(world, &scratch[1], bytes);
    let mut encoder = device.create_command_encoder(&default());
    for buf in &scratch {
        encoder.clear_buffer(buf, 0, None);
    }
    work.prepare(&mut encoder);
    work.propagate(&mut encoder, &tiled);
    queue.submit([encoder.finish()]);
    let masks = work.verify(world, scene);
    let actual = read::<u32>(world, &scratch[1], bytes);
    if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
        panic!(
            "seed changed at pixel {}, lane {}, slot {}: {} vs {}",
            i / 8,
            i / 2 % 4,
            i % 2,
            actual[i],
            expected[i]
        );
    }
    eprintln!(
        "tile_check,{},{},{},{}",
        size.x,
        size.y,
        scene.layers.len(),
        actual.len()
    );
    if timing {
        // A known solo character needs no classifier to select K=1. Use
        // separate storage so its smaller stride cannot pollute skipped tiles.
        let (baseline, control) = if scene.layers.len() == 1 {
            let solo = allocate(bytes / 2);
            let path = build(&solo, 0, SeedPath::Dense);
            let mut encoder = device.create_command_encoder(&default());
            path.dispatch(&mut encoder);
            queue.submit([encoder.finish()]);
            let one = read::<u32>(world, &solo[1], bytes / 2);
            assert!(
                one.iter()
                    .zip(actual.as_chunks::<2>().0)
                    .all(|(&a, &b)| b == [a, u32::MAX])
            );
            ("dense-one", path)
        } else {
            ("dense-two", dense)
        };
        contours::dilation::measure(
            world,
            [baseline, "classify", "indirect", "tiled"],
            16,
            8,
            |encoder, i| match i {
                0 => control.dispatch(encoder),
                1 => work.prepare(encoder),
                2 => work.propagate(encoder, &tiled),
                _ => {
                    work.prepare(encoder);
                    work.propagate(encoder, &tiled);
                }
            },
        );
    } else {
        combined::save("two-12", bytemuck::cast_slice(&actual));
    }
    masks
}

#[test]
fn classifier_covers_last_jump_and_partial_tiles() {
    assert_eq!(REACH, STEPS.iter().sum::<u32>());
    let module = naga::front::wgsl::parse_str(CLASSIFIER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
    let mut scene = Scene {
        size: UVec2::new(41, 1),
        layers: vec![vec![[0; 3]; 41 * 4]; 3],
        wall: vec![0; 41 * 4],
    };
    scene.layers[0][7 * 4 + 3][0] = 1;
    scene.layers[1][40 * 4][0] = 1;
    scene.layers[2][40 * 4 + 1][0] = 1;
    assert_eq!(expanded(&scene), [1, 7, 7, 7, 7, 6]);
}
