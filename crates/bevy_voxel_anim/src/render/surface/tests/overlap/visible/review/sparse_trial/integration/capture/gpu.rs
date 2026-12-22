//! Private 4x test targets. No viewer camera or production pass is modified.
use super::*;

const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const RGBA: TextureFormat = TextureFormat::Rgba16Float;
const ID: TextureFormat = TextureFormat::R32Uint;

#[derive(Clone, Copy)]
pub(super) enum Capture<'a> {
    Packed(&'a RenderPipeline),
    Lists,
    Marked,
    Count,
    Scatter,
}

pub(super) struct Trial<'w> {
    world: &'w World,
    size: UVec2,
    device: &'w RenderDevice,
    first: RenderPipeline,
    peel: RenderPipeline,
    collect: RenderPipeline,
    unmarked: Option<RenderPipeline>,
    count: Option<RenderPipeline>,
    scatter: Option<RenderPipeline>,
    inspect: ComputePipeline,
    pub(super) opaque: TextureView,
    pub(super) list_depth: TextureView,
}

pub(super) fn texture(device: &RenderDevice, format: TextureFormat, width: u32) -> TextureView {
    device
        .create_texture(&TextureDescriptor {
            label: Some("mesh capture"),
            size: Extent3d {
                width,
                height: width,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 4,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&default())
}

pub(super) fn depth_target(view: &TextureView, value: f32) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: LoadOp::Clear(value),
            store: StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

pub(super) fn mesh_pipeline(
    device: &RenderDevice,
    shader: &wgpu::ShaderModule,
    entry: &'static str,
    list: bool,
) -> RenderPipeline {
    mesh_pipeline_with_vertex(device, shader, "vertex", entry, list)
}

pub(super) fn mesh_pipeline_with_vertex(
    device: &RenderDevice,
    shader: &wgpu::ShaderModule,
    vertex: &'static str,
    entry: &'static str,
    list: bool,
) -> RenderPipeline {
    let targets = [RGBA, ID].map(|format| {
        Some(ColorTargetState {
            format,
            blend: None,
            write_mask: ColorWrites::ALL,
        })
    });
    device.create_render_pipeline(&RawRenderPipelineDescriptor {
        label: Some(entry),
        layout: None,
        vertex: RawVertexState {
            module: shader,
            entry_point: Some(vertex),
            buffers: &[],
            compilation_options: default(),
        },
        primitive: default(),
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(!list),
            depth_compare: Some(if list {
                CompareFunction::Always
            } else {
                CompareFunction::GreaterEqual
            }),
            stencil: default(),
            bias: default(),
        }),
        multisample: MultisampleState {
            count: 4,
            ..default()
        },
        fragment: Some(RawFragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: default(),
            targets: if list { &[] } else { &targets },
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl<'w> Trial<'w> {
    pub(super) fn new(world: &'w World) -> Self {
        Self::with_capture(world, false, UVec2::splat(SIZE), None)
    }

    pub(super) fn with_capture(
        world: &'w World,
        full_view: bool,
        size: UVec2,
        shared_depths: Option<(TextureView, TextureView)>,
    ) -> Self {
        let device = world.resource::<RenderDevice>();
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("mesh fragments"),
            source: ShaderSource::Wgsl(include_str!("capture.wgsl").into()),
        });
        let pipeline = |entry, list| mesh_pipeline(device, &shader, entry, list);
        let (opaque, list_depth) = shared_depths.unwrap_or_else(|| {
            assert_eq!(size.x, size.y);
            (
                texture(device, DEPTH, size.x),
                texture(device, DEPTH, size.x),
            )
        });
        Self {
            world,
            size,
            device,
            first: pipeline("first", false),
            peel: pipeline("peel", false),
            collect: pipeline(if full_view { "collect_view" } else { "collect" }, true),
            unmarked: full_view.then(|| pipeline("collect_dense", true)),
            count: full_view.then(|| pipeline("count_samples", true)),
            scatter: full_view.then(|| pipeline("scatter_samples", true)),
            inspect: device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some("read peel"),
                layout: None,
                module: &shader,
                entry_point: Some("inspect"),
                compilation_options: default(),
                cache: None,
            }),
            opaque,
            list_depth,
        }
    }

    pub(super) fn storage(&self, bytes: u64) -> Buffer {
        self.device.create_buffer(&BufferDescriptor {
            label: Some("mesh capture storage"),
            size: bytes,
            mapped_at_creation: false,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        })
    }

    pub(super) fn scene(&self, panes: &[Pane], opaque: f32) -> Buffer {
        let mut encoder = self.device.create_command_encoder(&default());
        drop(encoder.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(depth_target(&self.opaque, opaque)),
            ..default()
        }));
        self.world
            .resource::<RenderQueue>()
            .submit([encoder.finish()]);
        self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("selected unlit panes"),
            contents: bytemuck::cast_slice(panes),
            usage: BufferUsages::STORAGE,
        })
    }

    // The extra pass must be empty before a stack can serve as a reference.
    pub(super) fn layers(&self, panes: &Buffer, order: &[u32], limit: usize) -> Vec<Vec<Node>> {
        let mut encoder = self.device.create_command_encoder(&default());
        // Peeling is only used by the small reference, never by list capture.
        assert_eq!(self.size, UVec2::splat(SIZE));
        let depths = [self.list_depth.clone(), texture(self.device, DEPTH, SIZE)];
        let colour = texture(self.device, RGBA, SIZE);
        let key = texture(self.device, ID, SIZE);
        let mut outputs = Vec::new();
        for layer in 0..=limit {
            let pipeline = if layer == 0 { &self.first } else { &self.peel };
            let layout = pipeline.get_bind_group_layout(0).into();
            let group = if layer == 0 {
                self.device.create_bind_group(
                    "closest",
                    &layout,
                    &BindGroupEntries::sequential((panes.as_entire_binding(), &self.opaque)),
                )
            } else {
                self.device.create_bind_group(
                    "behind previous",
                    &layout,
                    &BindGroupEntries::sequential((
                        panes.as_entire_binding(),
                        &self.opaque,
                        &depths[(layer - 1) % 2],
                    )),
                )
            };
            let depth = &depths[layer % 2];
            {
                let targets = [&colour, &key].map(|view| {
                    Some(RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(default()),
                            store: StoreOp::Store,
                        },
                    })
                });
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &targets,
                    depth_stencil_attachment: Some(depth_target(depth, 0.)),
                    ..default()
                });
                draw(&mut pass, pipeline, &group, order, false);
            }
            let output = self.storage(LANES as u64 * size_of::<Node>() as u64);
            let inspect = self.device.create_bind_group(
                "sample peel",
                &self.inspect.get_bind_group_layout(0).into(),
                &BindGroupEntries::with_indices((
                    (2, depth),
                    (4, output.as_entire_binding()),
                    (5, &colour),
                    (6, &key),
                )),
            );
            {
                let mut pass = encoder.begin_compute_pass(&default());
                pass.set_pipeline(&self.inspect);
                pass.set_bind_group(0, &*inspect, &[]);
                pass.dispatch_workgroups(WIDTH / 8, HEIGHT / 8, 4);
            }
            outputs.push(output);
        }
        self.world
            .resource::<RenderQueue>()
            .submit([encoder.finish()]);
        outputs
            .iter()
            .map(|buf| read(self.world, buf, buf.size()))
            .collect()
    }

    pub(super) fn lists(
        &self,
        panes: &Buffer,
        order: &[u32],
        capacity: usize,
    ) -> (Vec<u32>, Vec<Node>) {
        let mut encoder = self.device.create_command_encoder(&default());
        let (heads, nodes) = self.record_lists(&mut encoder, panes, order, capacity);
        self.world
            .resource::<RenderQueue>()
            .submit([encoder.finish()]);
        (
            read(self.world, &heads, heads.size()),
            read(self.world, &nodes, nodes.size()),
        )
    }

    // Shared by the Stage 2 inspection and the mixed GPU resolve.
    pub(super) fn record_lists(
        &self,
        encoder: &mut CommandEncoder,
        panes: &Buffer,
        order: &[u32],
        capacity: usize,
    ) -> (Buffer, Buffer) {
        let lists = self.allocate_lists(capacity, 0);
        self.capture(encoder, panes, order, &lists, Capture::Lists);
        lists
    }

    pub(super) fn allocate_lists(&self, capacity: usize, directory_words: u32) -> (Buffer, Buffer) {
        // All full-view variants need four heads per pixel. The caller
        // chooses whether to append masks and an optional active list.
        let samples = if self.unmarked.is_some() {
            self.size.x * self.size.y * 4
        } else {
            u32::try_from(LANES).unwrap()
        };
        let words = 1 + samples + directory_words;
        let heads = self.storage(u64::from(words) * 4);
        let nodes = self.storage(u64::try_from(capacity * size_of::<Node>()).unwrap());
        (heads, nodes)
    }

    pub(super) fn capture(
        &self,
        encoder: &mut CommandEncoder,
        panes: &Buffer,
        order: &[u32],
        (heads, nodes): &(Buffer, Buffer),
        mode: Capture<'_>,
    ) {
        let pipeline = match mode {
            Capture::Packed(pipeline) => pipeline,
            Capture::Marked => &self.collect,
            Capture::Lists => self.unmarked.as_ref().unwrap_or(&self.collect),
            Capture::Count => self.count.as_ref().unwrap(),
            Capture::Scatter => self.scatter.as_ref().unwrap(),
        };
        let mut entries = DynamicBindGroupEntries::new_with_indices((
            (0, panes.as_entire_binding()),
            (1, &self.opaque),
            (3, heads.as_entire_binding()),
        ));
        if !matches!(mode, Capture::Count) {
            let binding = if matches!(mode, Capture::Packed(_)) {
                7
            } else {
                4
            };
            entries = entries.extend_with_indices(((binding, nodes.as_entire_binding()),));
        }
        let group = self.device.create_bind_group(
            "mesh capture",
            &pipeline.get_bind_group_layout(0).into(),
            &entries,
        );
        if !matches!(mode, Capture::Scatter) {
            encoder.clear_buffer(heads, 0, None);
        }
        {
            // A depth-only pass with writes disabled. Only the list receives colour.
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: Some(depth_target(&self.list_depth, 0.)),
                ..default()
            });
            draw(&mut pass, pipeline, &group, order, self.unmarked.is_some());
        }
    }
}

fn draw(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &RenderPipeline,
    group: &BindGroup,
    order: &[u32],
    full_view: bool,
) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &**group, &[]);
    if !full_view {
        pass.set_scissor_rect(X, Y, WIDTH, HEIGHT);
    }
    for &id in order {
        pass.draw(0..6, id..id + 1);
    }
}
