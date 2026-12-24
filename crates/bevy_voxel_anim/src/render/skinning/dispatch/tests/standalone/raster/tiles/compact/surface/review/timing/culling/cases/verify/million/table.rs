//! 8B.6c. One tightly packed Draw per visible actor. Compare one dispatch
//! per row and one dispatch for all rows with exactly the same shader.
use super::*;

pub(super) struct Table {
    pipeline: ComputePipeline,
    buffer: Buffer,
    rows: Vec<Draw>,
    groups: Vec<(BindGroup, u32)>,
    batched: bool,
}

fn dimensions(draws: &[Instance], limits: &wgpu::Limits) -> Option<(u32, u64)> {
    let points = draws.first()?.points.len();
    let x = u32::try_from(points).ok()?.div_ceil(THREADS);
    let z = u32::try_from(draws.len()).ok()?;
    let bytes = u64::from(z) * size_of::<Draw>() as u64;
    let max = limits.max_compute_workgroups_per_dimension;
    // Keep the original page allowance for uniforms and bookkeeping.
    if x == 0
        || x.max(z).max(2) > max
        || bytes
            > limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
                .min(512 * 1024)
        || draws.iter().any(|d| d.points.len() != points)
    {
        return None;
    }
    Some((x, bytes))
}

impl Table {
    pub(super) fn new(
        pipes: &Pipelines,
        scratch: &Scratch,
        draws: &[Instance],
        batched: bool,
    ) -> Option<Self> {
        Self::with_counts(pipes, scratch, draws, batched, None)
    }

    pub(super) fn with_counts(
        pipes: &Pipelines,
        scratch: &Scratch,
        draws: &[Instance],
        batched: bool,
        counts: Option<&ProjectCount>,
    ) -> Option<Self> {
        let gpu = &pipes.renderer.gpu;
        let (x, bytes) = dimensions(draws, &gpu.0.limits())?;
        let pipeline = if let Some(counts) = counts {
            assert!(batched);
            counts.pipeline.clone()
        } else {
            kernel(gpu, SOURCE, "project", Some("DRAW_TABLE"))
        };
        let buffer = writable(gpu, bytes);
        // The individual control selects a row with a constant base index.
        // The batch binds just row zero and advances through Z instead.
        let count_groups = if batched { 1 } else { draws.len() };
        let groups = (0..count_groups)
            .map(|row| {
                let first;
                let mut inputs = vec![
                    (0, &buffer),
                    (1, &scratch.centres),
                    (2, &scratch.points),
                    (3, &scratch.records[0]),
                ];
                if let Some(counts) = counts {
                    inputs.extend(counts.inputs);
                } else {
                    first = uniform(gpu, &count(row));
                    inputs.push((16, &first));
                }
                (bind(gpu, &pipeline, &inputs), x)
            })
            .collect();
        Some(Self {
            pipeline,
            buffer,
            rows: Vec::with_capacity(draws.len()),
            groups,
            batched,
        })
    }

    pub(super) fn project(
        &mut self,
        pipes: &Pipelines,
        scratch: &Scratch,
        scene: &Scene,
        replay: &mut Replay,
    ) {
        assert_eq!(scene.views.len(), 1);
        let camera = &scene.views[0].camera;
        self.rows.clear();
        for (i, draw) in scene.draws.iter().enumerate() {
            if scene.visible.has(1, i) {
                // Compact only the input. Output ranks and centre starts
                // belong to the original actor, even after a rejection.
                // Preserve the original directory slot after row compaction.
                self.rows
                    .push(scratch.projection_draw(camera, i, draw, count(i)));
            }
        }
        let n = self.rows.len();
        let mut clear = Vec::new();
        if n != scene.draws.len() {
            clear.push(scratch.records[0].clone());
        }
        if n != 0 {
            pipes
                .renderer
                .gpu
                .1
                .write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.rows));
        }
        let (calls, z) = if self.batched {
            (usize::from(n != 0), count(n))
        } else {
            (n, 1)
        };
        replay.bytes += self.buffer.size() + scratch.records[0].size();
        queue_projection(
            replay,
            self.pipeline.clone(),
            self.groups[..calls].to_vec(),
            clear,
            z,
            scratch.layers,
        );
    }

    pub(super) fn report(&self) {
        eprintln!(
            "table,{},{},{}",
            self.rows.len(),
            self.buffer.size(),
            self.groups.len()
        );
    }
}

#[test]
fn draw_table_matches_shader_and_dispatch_limits() {
    let module = validate(SOURCE, Some("DRAW_TABLE")).unwrap();
    assert_eq!(kernel_bindings(&module, "project"), [0, 1, 2, 3, 16]);
    let (_, binding) = module
        .global_variables
        .iter()
        .find(|(_, v)| v.binding.as_ref().is_some_and(|b| b.binding == 0))
        .unwrap();
    let naga::TypeInner::Array { stride, .. } = module.types[binding.ty].inner else {
        panic!("projection needs a draw array")
    };
    assert_eq!(stride as usize, size_of::<Draw>());
    let mut limits = wgpu::Limits::default();
    let mut draws = vec![Instance::new(0..129); 3];
    assert_eq!(
        dimensions(&draws, &limits),
        Some((2, 3 * u64::from(stride)))
    );
    assert_eq!(dimensions(&[], &limits), None);
    limits.max_compute_workgroups_per_dimension = 2;
    assert_eq!(dimensions(&draws, &limits), None);
    limits.max_compute_workgroups_per_dimension = 3;
    limits.max_storage_buffer_binding_size = 3 * u64::from(stride) - 1;
    assert_eq!(dimensions(&draws, &limits), None);
    draws[1].points.end = 128;
    assert_eq!(dimensions(&draws, &wgpu::Limits::default()), None);
}

#[test]
#[ignore = "supervised projection checks across changing selections"]
fn verify_projection_table() {
    profile(|app, pipes| {
        let gpu = &pipes.renderer.gpu;
        let (model, _) = running_cowboy();
        // One lane in the last workgroup. Distinct source and centre offsets
        // catch accidental addressing by packed row after the middle vanishes.
        let draws: Vec<_> = (0..3)
            .map(|i| Instance::new(i * 129..(i + 1) * 129))
            .collect();
        let scratch = Scratch::new(&pipes.renderer, &model.points, &draws, 1);
        let bounds = vec![BoneBounds::new(&model.points); draws.len()];
        let mut scene = Scene::new(
            &draws,
            posed_bounds(&draws, &bounds),
            vec![View::new(preflight::camera(), vec![true; draws.len()])],
        );
        for batched in [false, true] {
            let mut table = Table::new(pipes, &scratch, &draws, batched).unwrap();
            let mut run = |replay: &Replay| {
                let mut e = gpu.0.create_command_encoder(&default());
                replay.run(&mut e, &mut |_| {});
                gpu.1.submit([e.finish()]);
                app.update();
                read_buffer(gpu, &scratch.records[0])
            };
            let reference = run(&scene.replay(pipes, &scratch, Selection::All));
            let bytes = usize::try_from(2 * 129 * RECORD).unwrap();
            for mask in [0u8, 7, 5, 0, 2, 7] {
                scene.visible = Masks::empty(1, draws.len());
                let mut expected = reference.clone();
                for (i, chunk) in expected.chunks_exact_mut(bytes).enumerate() {
                    assert!(chunk.iter().any(|&b| b != 0));
                    if mask & (1 << i) == 0 {
                        chunk.fill(0);
                    } else {
                        scene.visible.retain(0, i);
                    }
                }
                let mut replay = Replay::default();
                table.project(pipes, &scratch, &scene, &mut replay);
                assert_eq!(
                    replay.calls,
                    if batched {
                        u32::from(mask != 0)
                    } else {
                        mask.count_ones()
                    }
                );
                assert!(run(&replay) == expected, "mask {mask}, batched {batched}");
            }
        }
    });
}
