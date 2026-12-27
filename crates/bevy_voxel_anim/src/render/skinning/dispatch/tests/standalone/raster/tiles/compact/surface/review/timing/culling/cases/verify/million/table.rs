//! Pack visible actors without changing their original output ranges.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Dispatch {
    Individual,
    Padded,
    Ranges,
}

pub(super) mod fusion;
mod ranges;
use ranges::Ranges;

pub(super) struct Table {
    pipeline: ComputePipeline,
    buffer: Buffer,
    rows: Vec<Draw>,
    groups: Vec<(BindGroup, u32)>,
    batched: bool,
    ranges: Option<Ranges>,
    range_count: Option<(ComputePipeline, BindGroup)>,
}

// The padded rectangle launches idle lanes up to the widest actor. A
// flattened dispatch uses one eight-byte job per workgroup instead.
fn dimensions(draws: &[Instance], limits: &wgpu::Limits, dispatch: Dispatch) -> Option<(u32, u64)> {
    let z = u32::try_from(draws.len()).ok()?;
    let bytes = u64::from(z) * size_of::<Draw>() as u64;
    let max = limits.max_compute_workgroups_per_dimension;
    let mut x = 0u32;
    for d in draws {
        let groups = u32::try_from(d.points.len()).ok()?.div_ceil(THREADS);
        if groups == 0 {
            return None;
        }
        x = if dispatch == Dispatch::Ranges {
            x.checked_add(groups)?
        } else {
            x.max(groups)
        };
    }
    let extra = if dispatch == Dispatch::Ranges {
        Ranges::bytes(x)
    } else {
        0
    };
    // Keep the original page allowance for uniforms and bookkeeping.
    if x == 0
        || x.max(z).max(2) > max
        || bytes + extra
            > limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
                .min(512 * 1024)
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
        let dispatch = if batched {
            Dispatch::Padded
        } else {
            Dispatch::Individual
        };
        Self::with_counts(pipes, scratch, draws, dispatch, None)
    }

    pub(super) fn with_counts(
        pipes: &Pipelines,
        scratch: &Scratch,
        draws: &[Instance],
        dispatch: Dispatch,
        counts: Option<&ProjectCount>,
    ) -> Option<Self> {
        let gpu = &pipes.renderer.gpu;
        let (x, bytes) = dimensions(draws, &gpu.0.limits(), dispatch)?;
        let batched = dispatch != Dispatch::Individual;
        let ranges = (dispatch == Dispatch::Ranges).then(|| Ranges::new(gpu, x));
        let pipeline = if let Some(counts) = counts {
            assert_eq!(dispatch, Dispatch::Padded);
            counts.pipeline.clone()
        } else if ranges.is_some() {
            kernel(gpu, SOURCE, "project", Some("DRAW_TABLE,POINT_RANGES"))
        } else {
            kernel(gpu, SOURCE, "project", Some("DRAW_TABLE"))
        };
        let buffer = writable(gpu, bytes);
        // The individual control selects a row with a constant base index.
        // Each batched variant uses a single bind group for the whole page.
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
                } else if let Some(ranges) = &ranges {
                    inputs.push((19, &ranges.buffer));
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
            ranges,
            range_count: None,
        })
    }

    // 9.4F.4D keeps each rank's projection in its own slice. The ordinary
    // scratch clear must never touch another actor or the offset table.
    pub(crate) fn redirect(
        &self,
        gpu: &RenderResources,
        scratch: &Scratch,
        target: &Buffer,
        (offset, len): (u64, u64),
    ) -> BindGroup {
        let ranges = self.ranges.as_ref().unwrap();
        assert_eq!(self.groups.len(), 1);
        assert_eq!(len, scratch.records[0].size());
        let mut entries = vec![];
        for (binding, b) in [
            (0, &self.buffer),
            (1, &scratch.centres),
            (2, &scratch.points),
            (19, &ranges.buffer),
        ] {
            entries.push(wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            });
        }
        entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: target,
                offset,
                size: std::num::NonZeroU64::new(len),
            }),
        });
        gpu.0.create_bind_group(
            "Direct projection",
            &BindGroupLayout::from(self.pipeline.get_bind_group_layout(0)),
            &entries,
        )
    }

    pub(crate) fn swap_target(&mut self, group: &mut BindGroup) {
        std::mem::swap(&mut self.groups[0].0, group);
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
        let (calls, z) = if let Some(ranges) = &mut self.ranges {
            self.groups[0].1 = ranges.prepare(&pipes.renderer.gpu, &self.rows);
            replay.bytes += ranges.buffer.size();
            (usize::from(n != 0), 1)
        } else if self.batched {
            self.groups[0].1 = self
                .rows
                .iter()
                .map(|row| row.count.div_ceil(THREADS))
                .max()
                .unwrap_or(0);
            (usize::from(n != 0), count(n))
        } else {
            for ((_, groups), row) in self.groups.iter_mut().zip(&self.rows) {
                *groups = row.count.div_ceil(THREADS);
            }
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
    let flat = validate(SOURCE, Some("DRAW_TABLE,POINT_RANGES")).unwrap();
    assert_eq!(kernel_bindings(&flat, "project"), [0, 1, 2, 3, 19]);
    let mut limits = wgpu::Limits::default();
    let mut draws = vec![Instance::new(0..129); 3];
    let bytes = 3 * u64::from(stride);
    assert_eq!(dimensions(&[], &limits, Dispatch::Padded), None);
    draws[1].points.end = 128;
    assert_eq!(
        dimensions(&draws, &limits, Dispatch::Padded),
        Some((2, bytes))
    );
    assert_eq!(
        dimensions(&draws, &limits, Dispatch::Ranges),
        Some((5, bytes))
    );
    limits.max_compute_workgroups_per_dimension = 2;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Padded), None);
    limits.max_compute_workgroups_per_dimension = 3;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Ranges), None);
    limits.max_compute_workgroups_per_dimension = 5;
    limits.max_storage_buffer_binding_size = bytes + 39;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Ranges), None);
    limits.max_storage_buffer_binding_size = bytes - 1;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Padded), None);
    draws[1].points.end = 0;
    assert_eq!(
        dimensions(&draws, &wgpu::Limits::default(), Dispatch::Ranges),
        None
    );
}

#[test]
#[ignore = "supervised projection checks across changing selections"]
fn verify_projection_table() {
    profile(|app, pipes| {
        let gpu = &pipes.renderer.gpu;
        let (model, _) = running_cowboy();
        // Cross workgroup boundaries and change visible identities without
        // changing packed widths. Check both layers, including hidden ranks.
        let draws = [0..127, 127..255, 255..384, 384..641].map(Instance::new);
        let scratch = Scratch::new(&pipes.renderer, &model.points, &draws, 1);
        let bounds = vec![BoneBounds::new(&model.points); draws.len()];
        let mut scene = Scene::new(
            &draws,
            posed_bounds(&draws, &bounds),
            vec![View::new(preflight::camera(), vec![true; draws.len()])],
        );
        for dispatch in [Dispatch::Individual, Dispatch::Padded, Dispatch::Ranges] {
            let batched = dispatch != Dispatch::Individual;
            let mut table = Table::with_counts(pipes, &scratch, &draws, dispatch, None).unwrap();
            let mut run = |replay: &Replay| {
                let mut e = gpu.0.create_command_encoder(&default());
                replay.run(&mut e, &mut |_| {});
                gpu.1.submit([e.finish()]);
                app.update();
                read_buffer(gpu, &scratch.records[0])
            };
            let reference = run(&scene.replay(pipes, &scratch, Selection::All));
            for mask in [0u8, 15, 5, 6, 9, 3, 0, 8, 15] {
                scene.visible = Masks::empty(1, draws.len());
                let mut expected = reference.clone();
                let mut start = 0;
                for (i, draw) in draws.iter().enumerate() {
                    let end = start + draw.points.len() * usize::try_from(2 * RECORD).unwrap();
                    let chunk = &mut expected[start..end];
                    start = end;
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
