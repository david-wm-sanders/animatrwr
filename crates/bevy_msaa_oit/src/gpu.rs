//! A single ordered command stream reuses the tile pool. Only the per-sample
//! overlay and sticky failure flag survive between tiles.
mod batches;
mod deep;
mod queued;
use crate::{
    MsaaOitError as Error,
    experimental::{
        BatchObserver, BatchPoint, CpuProfile, Gather, Registration, ResolveShader, StatusBatch,
        TileBatching, TileQueue,
    },
    geometry::{Bins, CaptureMask},
    render::Report,
};
pub(crate) use batches::MAX_TILES;
use batches::{BatchPlan, HEADS_OFFSET};
use bevy::{
    prelude::*,
    render::{
        diagnostic::{DiagnosticsRecorder, RecordDiagnostics},
        render_resource::{
            BindGroup, BindGroupEntries, BlendState, Buffer, BufferDescriptor,
            BufferInitDescriptor, BufferUsages, ColorTargetState, ColorWrites, CommandEncoder,
            CompareFunction, ComputePassDescriptor, ComputePipeline, DepthStencilState, MapMode,
            MultisampleState, RawComputePipelineDescriptor, RawFragmentState,
            RawRenderPipelineDescriptor, RawVertexState, RenderPassDepthStencilAttachment,
            RenderPassDescriptor, RenderPipeline, ShaderModuleDescriptor, ShaderSource,
            TextureFormat,
        },
        renderer::{CurrentView, RenderDevice},
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};
pub(crate) use deep::supports_deep;
pub(crate) use queued::{origin_capacity, supports_queue};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct QueueLayout {
    pub slots: u32,
    pub split: bool,
    pub cooperative: bool,
    pub rectangular: bool,
    pub replay: crate::experimental::QueueReplay,
}

impl QueueLayout {
    fn source(self, extra: &str, lanes: Option<u32>) -> String {
        if let Some(width) = lanes {
            ResolveShader::wave_source(extra, self.slots, width)
        } else {
            ResolveShader::queued_source(extra, self.slots, self.replay, self.split)
        }
    }
}

pub(crate) struct Pipelines {
    rectangular: bool,
    gather: Option<Gather>,
    capture: RenderPipeline,
    resolve: ComputePipeline,
    deep: Option<deep::Pipes>,
    blend: RenderPipeline,
}

impl Pipelines {
    pub fn new(
        device: &RenderDevice,
        input: Option<&Registration>,
        queue_layout: Option<QueueLayout>,
    ) -> Self {
        let traversal = input.map(|provider| (provider.shader)());
        let source = traversal
            .as_deref()
            .map_or(ResolveShader::MeshOnly, ResolveShader::Mixed);
        let lanes = queue_layout
            .filter(|q| q.split && q.cooperative)
            .and_then(|_| ResolveShader::wave_width(device));
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("MSAA OIT mesh"),
            source: ShaderSource::Wgsl(
                if let (Some(capacity), ResolveShader::Mixed(extra)) = (queue_layout, source) {
                    let mixed = capacity.source(extra, lanes);
                    format!("{mixed}\n{}", include_str!("gpu/queued.wgsl")).into()
                } else if let (Some(provider), ResolveShader::Mixed(extra)) = (input, source) {
                    ResolveShader::mixed_source(extra, MAX_TILES, provider.cpu_replay).into()
                } else {
                    source.source()
                },
            ),
        });
        let colour = [Some(ColorTargetState {
            format: TextureFormat::Rgba16Float,
            blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: ColorWrites::ALL,
        })];
        let raster = |vertex, entry, capture: bool| {
            device.create_render_pipeline(&RawRenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: RawVertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    buffers: &[],
                    compilation_options: default(),
                },
                fragment: Some(RawFragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: default(),
                    targets: if capture { &[] } else { &colour },
                }),
                primitive: default(),
                depth_stencil: capture.then_some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(CompareFunction::Always),
                    stencil: default(),
                    bias: default(),
                }),
                multisample: MultisampleState {
                    count: 4,
                    ..default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let compute = |entry| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: default(),
                cache: None,
            })
        };
        let rectangular = queue_layout.is_some_and(|l| l.rectangular);
        Self {
            rectangular,
            gather: input.map(|provider| provider.gather),
            capture: raster(
                if queue_layout.is_some() && !rectangular {
                    "queued_vertex"
                } else {
                    "vertex"
                },
                if rectangular {
                    "capture_batch"
                } else {
                    "capture"
                },
                true,
            ),
            resolve: compute("resolve"),
            deep: queue_layout.filter(|q| q.split).map(|_| deep::Pipes {
                arguments: compute(if lanes.is_some() {
                    "wave_arguments"
                } else {
                    "deep_arguments"
                }),
                consume: compute(if lanes.is_some() {
                    "wave_consume"
                } else {
                    "deep_consume"
                }),
            }),
            blend: raster("fullscreen", "blend", false),
        }
    }
}

pub(crate) struct Work {
    plan: BatchPlan,
    capture_mask: CaptureMask,
    triangle_count: u32,
    queue: Option<(u32, TileQueue)>,
    size: UVec2,
    headers: Buffer,
    lists: Buffer,
    output: Buffer,
    capture: BindGroup,
    resolve: BindGroup,
    deep: Option<deep::Batch>,
    blend: BindGroup,
    report: Report,
}

pub(crate) fn validate(
    device: &RenderDevice,
    size: UVec2,
    bins: &Bins,
    budget: u32,
    batching: bool,
) -> Result<(), Error> {
    let limits = device.limits();
    let max = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    // The mixed extension checks its extra group when creating its pipeline.
    ResolveShader::check_limits(&limits, None)?;
    // Validate the largest batch this view can admit before allocating
    // its lists. Each tile consumes four dispatch slices (one per sample).
    let slots = batches::tile_limit(budget, batching);
    if size.min_element() == 0
        || slots == 0
        || 4 * slots > limits.max_compute_workgroups_per_dimension
        || HEADS_OFFSET + batches::head_bytes(slots) > max
        || (1 + u64::from(size.x) * u64::from(size.y) * 4) * 8 > max
        || std::mem::size_of_val(bins.triangles.as_slice()) as u64 > max
        || u64::from(budget) > max
    {
        return Err(Error::Capacity);
    }
    Ok(())
}

fn buffer(device: &RenderDevice, size: u64, usage: BufferUsages) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("MSAA OIT"),
        size,
        usage,
        mapped_at_creation: false,
    })
}

fn upload_triangles(
    device: &RenderDevice,
    triangles: &[crate::geometry::Triangle],
) -> (Buffer, u32) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Projection validates every triangle rank and the storage binding size bounds the count"
    )]
    let triangle_count = triangles.len() as u32;
    let geometry = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("OIT triangles"),
        usage: BufferUsages::STORAGE,
        contents: bytemuck::cast_slice(triangles),
    });
    (geometry, triangle_count)
}

fn prepare_batches(
    device: &RenderDevice,
    tiles: crate::experimental::TileLists,
    budget: u32,
    batching: Option<&TileBatching>,
    queue: Option<&(u32, TileQueue)>,
    profile: Option<&CpuProfile>,
) -> (BatchPlan, Buffer) {
    let header_start = profile.map(|_| std::time::Instant::now());
    let (plan, words) = if queue.is_some() {
        (BatchPlan::default(), Vec::new())
    } else {
        BatchPlan::build(tiles, budget, batching.is_some())
    };
    if let (Some(cpu), Some(start)) = (profile, header_start) {
        cpu.record("cpu_batch_plan", start);
    }
    if let Some(trial) = batching {
        trial.record(plan.tiles.len(), plan.sizes.len());
    }
    let headers = queue.map_or_else(
        || {
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("OIT tile origins"),
                usage: BufferUsages::COPY_SRC,
                contents: bytemuck::cast_slice(&words),
            })
        },
        |(_, q)| q.headers.clone(),
    );
    if let (Some(cpu), Some(start)) = (profile, header_start) {
        cpu.record("cpu_headers", start);
    }
    (plan, headers)
}

pub(crate) struct WorkSettings<'a> {
    pub budget: u32,
    pub report: Report,
    pub batching: Option<&'a TileBatching>,
    pub queue: Option<(u32, TileQueue)>,
    pub deep: Option<&'a crate::experimental::DeepQueue>,
    pub previous: Option<Buffer>,
    pub profile: Option<&'a CpuProfile>,
}

impl Work {
    pub fn new(
        device: &RenderDevice,
        pipelines: &Pipelines,
        depth: &ViewDepthStencilTexture,
        bins: Bins,
        settings: WorkSettings<'_>,
    ) -> Self {
        let WorkSettings {
            budget,
            report,
            batching,
            queue,
            deep,
            previous,
            profile,
        } = settings;
        let size = UVec2::new(depth.texture().width(), depth.texture().height());
        let scene = depth.texture().create_view(&default());
        let (plan, headers) = prepare_batches(
            device,
            bins.tiles,
            budget,
            batching,
            queue.as_ref(),
            profile,
        );
        let geometry_start = profile.map(|_| std::time::Instant::now());
        let (geometry, triangle_count) = upload_triangles(device, &bins.triangles);
        if let (Some(cpu), Some(start)) = (profile, geometry_start) {
            cpu.record("cpu_geometry", start);
        }
        let bind_start = profile.map(|_| std::time::Instant::now());
        let rw = BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC;
        let lists = buffer(
            device,
            queue.as_ref().map_or_else(
                || plan.list_bytes(),
                |(width, _)| queued::heads_offset(*width) + batches::head_bytes(*width),
            ),
            rw,
        );
        let nodes = buffer(device, u64::from(budget / 32) * 32, BufferUsages::STORAGE);
        let output = previous.unwrap_or_else(|| {
            buffer(
                device,
                8 * (1 + u64::from(size.x) * u64::from(size.y) * 4),
                rw,
            )
        });
        let capture = if let Some((_, q)) = &queue {
            queued::capture_group(device, pipelines, q, &geometry, &scene, &lists, &nodes)
        } else {
            device.create_bind_group(
                "OIT capture",
                &pipelines.capture.get_bind_group_layout(0).into(),
                &BindGroupEntries::sequential((
                    geometry.as_entire_binding(),
                    &scene,
                    lists.as_entire_binding(),
                    nodes.as_entire_binding(),
                )),
            )
        };
        let deep = pipelines.deep.as_ref().zip(deep).zip(queue.as_ref()).map(
            |((pipes, config), (width, _))| {
                deep::Batch::new(device, pipes, config, *width, &scene, &nodes, &output)
            },
        );
        let resolve = if let Some(split) = &deep {
            split.resolve_group(device, &pipelines.resolve, &scene, &lists, &nodes, &output)
        } else {
            device.create_bind_group(
                "OIT resolve",
                &pipelines.resolve.get_bind_group_layout(0).into(),
                &BindGroupEntries::with_indices((
                    (1, &scene),
                    (2, lists.as_entire_binding()),
                    (3, nodes.as_entire_binding()),
                    (4, output.as_entire_binding()),
                )),
            )
        };
        let blend = device.create_bind_group(
            "OIT blend",
            &pipelines.blend.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices(((1, &scene), (5, output.as_entire_binding()))),
        );
        if let (Some(cpu), Some(start)) = (profile, bind_start) {
            cpu.record("cpu_scratch_bind", start);
        }
        Self {
            plan,
            capture_mask: bins.capture_mask,
            triangle_count,
            queue,
            size,
            headers,
            lists,
            output,
            capture,
            resolve,
            deep,
            blend,
            report,
        }
    }

    pub fn into_output(self) -> (UVec2, Buffer) {
        (self.size, self.output)
    }

    fn tiles(
        &self,
        world: &World,
        encoder: &mut CommandEncoder,
        pipelines: &Pipelines,
        depth: &ViewDepthStencilTexture,
        extra: Option<&BindGroup>,
        trial: Option<&TileBatching>,
    ) -> u32 {
        let merge = trial.is_some_and(|config| config.merge_runs);
        let instance = trial.is_some_and(|config| config.instance_triangles);
        let (mut runs, mut scissors, mut draws) = (0, 0, 0);
        let view = depth.texture().create_view(&default());
        encoder.clear_buffer(&self.output, 0, None);
        if let Some(queue) = &self.queue {
            return self.queued_tiles(world, encoder, pipelines, &view, extra, queue);
        }
        encoder.clear_buffer(&self.lists, 0, Some(4));
        let mut offset = 0;
        let mut remaining = self.plan.tiles.as_slice();
        // A repeated diagnostic path would only expose the last batch.
        // The bounded comparison sums one or two distinct resolve spans.
        let recorder = world
            .get_resource::<DiagnosticsRecorder>()
            .filter(|_| trial.is_some() && self.plan.sizes.len() <= 2);
        let observer = world.get_resource::<BatchObserver>();
        for (batch, &count) in self.plan.sizes.iter().enumerate() {
            let (tiles, tail) = remaining.split_at(count as usize);
            remaining = tail;
            // Leave the sticky failure word untouched. Reset the spill cursor
            // and only the origins and heads addressed by this batch.
            let bytes = 4 + 8 * u64::from(count);
            encoder.copy_buffer_to_buffer(&self.headers, offset, &self.lists, 4, bytes);
            offset += bytes;
            encoder.clear_buffer(&self.lists, HEADS_OFFSET, Some(batches::head_bytes(count)));
            if tiles.iter().any(|tile| !tile.ids.is_empty()) {
                // Read-only depth keeps hardware sample locations and lets
                // the shader compare against the same opaque depth texture.
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("OIT capture"),
                    depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                        view: &view,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    ..default()
                });
                pass.set_pipeline(&pipelines.capture);
                pass.set_bind_group(0, &*self.capture, &[]);
                // The first vertex identifies the run's first tile. The
                // original triangle IDs still determine exact depth ties.
                for run in batches::capture_runs(tiles, self.size.to_array(), merge) {
                    if merge && run.ids.is_empty() {
                        continue;
                    }
                    let [x, y, width, height] = run.scissor;
                    pass.set_scissor_rect(x, y, width, height);
                    scissors += 1;
                    runs += usize::from(!run.ids.is_empty());
                    let first = run.first_slot * 3;
                    for range in batches::triangle_ranges(run.ids, instance) {
                        pass.draw(first..first + 3, range);
                        draws += 1;
                    }
                }
            }
            if let Some(observer) = observer {
                (observer.0)(world, encoder, BatchPoint::Resolve);
            }
            let resolve =
                recorder.time_span(encoder, if batch == 0 { "resolve_0" } else { "resolve_1" });
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("OIT order"),
                ..default()
            });
            pass.set_pipeline(&pipelines.resolve);
            pass.set_bind_group(0, &*self.resolve, &[]);
            if let Some(group) = extra {
                pass.set_bind_group(1, &**group, &[]);
            }
            pass.dispatch_workgroups(2, 2, 4 * count);
            drop(pass);
            resolve.end(encoder);
            if let Some(observer) = observer {
                (observer.0)(world, encoder, BatchPoint::Resolved);
            }
        }
        if let Some(trial) = trial {
            trial.record_capture(runs, scissors, draws);
        }
        0
    }

    pub fn record(
        &self,
        world: &World,
        encoder: &mut CommandEncoder,
        pipelines: &Pipelines,
        depth: &ViewDepthStencilTexture,
        target: &ViewTarget,
    ) {
        let device = world.resource::<RenderDevice>();
        // Gather before the first tile on this same command stream. No CPU
        // staging or separate submission is needed between the two passes.
        let view = world.resource::<CurrentView>().0;
        let extra = pipelines.gather.map(|gather| {
            let layout = pipelines.resolve.get_bind_group_layout(1).into();
            gather(world, view, encoder, &layout)
        });
        let recorder = world.get_resource::<DiagnosticsRecorder>();
        let profile = world.get_resource::<CpuProfile>();
        let trial = world.get::<TileBatching>(view);
        let started = profile.map(|_| std::time::Instant::now());
        let tiles = recorder.time_span(encoder, "mesh_batches");
        let queued_draws = self.tiles(world, encoder, pipelines, depth, extra.as_ref(), trial);
        tiles.end(encoder);
        if let (Some(cpu), Some(start)) = (profile, started) {
            cpu.record("cpu_encode", start);
            cpu.queued_draws
                .store(queued_draws, std::sync::atomic::Ordering::Relaxed);
            let instances = if pipelines.rectangular {
                u64::from(queued_draws) * u64::from(self.triangle_count)
            } else {
                0
            };
            cpu.batch_instances
                .store(instances, std::sync::atomic::Ordering::Relaxed);
            let replay = std::time::Instant::now();
            self.plan.replay_groups(
                self.size.to_array(),
                trial.is_some_and(|config| config.merge_runs),
                trial.is_some_and(|config| config.instance_triangles),
            );
            cpu.record("cpu_group_replay", replay);
        }
        // Reject the whole overlay on GPU, including tiles that completed
        // before a later allocation failed. Read back only the status word.
        encoder.copy_buffer_to_buffer(&self.lists, 0, &self.output, 0, 4);
        let started = profile.map(|_| std::time::Instant::now());
        if !world
            .get_resource::<StatusBatch>()
            .is_some_and(|batch| batch.record(encoder, &self.lists, &self.report))
        {
            self.report_status(device, encoder);
        }
        if let (Some(cpu), Some(start)) = (profile, started) {
            cpu.record("cpu_status", start);
        }
        let observer = world.get_resource::<BatchObserver>();
        if let Some(observer) = observer {
            (observer.0)(world, encoder, BatchPoint::Blend);
        }
        let blend = recorder.time_span(encoder, "surface_blend");
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("OIT blend"),
            color_attachments: &[Some(target.get_color_attachment())],
            ..default()
        });
        pass.set_pipeline(&pipelines.blend);
        pass.set_bind_group(0, &*self.blend, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        blend.end(encoder);
        if let Some(observer) = observer {
            (observer.0)(world, encoder, BatchPoint::Done);
        }
    }

    fn report_status(&self, device: &RenderDevice, encoder: &mut CommandEncoder) {
        let status = buffer(device, 4, BufferUsages::MAP_READ | BufferUsages::COPY_DST);
        encoder.copy_buffer_to_buffer(&self.lists, 0, &status, 0, 4);
        let read = status.clone();
        let report = self.report.clone();
        encoder.map_buffer_on_submit(&status, MapMode::Read, .., move |mapped| {
            let result = mapped
                .ok()
                .and_then(|()| read.get_mapped_range(..).ok())
                .map_or(Err(Error::Readback), |bytes| {
                    if bytes[0] == 0 {
                        Ok(())
                    } else {
                        Err(Error::Overflow)
                    }
                });
            report.finish(result);
        });
    }
}
