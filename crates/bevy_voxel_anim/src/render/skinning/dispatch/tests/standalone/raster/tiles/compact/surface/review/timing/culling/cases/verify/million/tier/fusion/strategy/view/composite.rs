//! Attach the existing single-actor winner page to Bevy's 4x MSAA view.
use super::*;
use bevy::render::{
    render_resource::{BindGroup as Group, RenderPassDescriptor, RenderPipeline, StoreOp},
    renderer::{RenderContext, ViewQuery},
    view::{ViewDepthStencilTexture, ViewTarget},
};
use std::sync::Mutex;

// Only one Core3d system may consume this frame's dispatch for this view.
#[derive(Component)]
pub(super) struct Frame {
    pub commands: Mutex<Option<wgpu::CommandBuffer>>,
    pub surface: Surface,
    pub control: bool,
    pub fade: Option<live::Item>,
}

#[derive(Clone)]
pub(super) struct Layer {
    pub pipeline: RenderPipeline,
    pub group: Group,
    pub params: Buffer,
}

#[derive(Clone)]
pub(super) struct Surface {
    pub pipeline: RenderPipeline,
    pub group: Group,
    rect: UVec4,
    uniform: Buffer,
    depth: Buffer,
    snapshot: ComputePipeline,
    pub(super) observed: Option<Buffer>,
    pub layer: Option<Layer>,
}

fn binding(index: u32, buffer: &Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: index,
        resource: buffer.as_entire_binding(),
    }
}

impl Surface {
    pub(super) fn presentation(
        gpu: &RenderResources,
        shader: &wgpu::ShaderModule,
        key: Key,
        fade: bool,
    ) -> RenderPipeline {
        Self::variant(gpu, shader, key, fade, false)
    }

    fn variant(
        gpu: &RenderResources,
        shader: &wgpu::ShaderModule,
        key: Key,
        fade: bool,
        grid: bool,
    ) -> RenderPipeline {
        let Key { single, format, .. } = key;
        gpu.0
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Present Standard samples"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("triangle"),
                    compilation_options: default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(if grid && single {
                        "grid_single"
                    } else if grid {
                        "grid"
                    } else if fade && key.live {
                        "live_fade"
                    } else if key.live {
                        "live_solid"
                    } else if fade {
                        "fade"
                    } else if single {
                        "surface_single"
                    } else {
                        "surface"
                    }),
                    compilation_options: default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: fade.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(!fade),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: default(),
                    bias: default(),
                }),
                primitive: default(),
                multisample: wgpu::MultisampleState {
                    count: if single { 1 } else { 4 },
                    ..default()
                },
                multiview_mask: None,
                cache: None,
            })
    }

    pub(super) fn replay_group(
        &self,
        device: &wgpu::Device,
        pipeline: &RenderPipeline,
        heads: &Buffer,
        records: &Buffer,
    ) -> Group {
        device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Isolated presentation replay"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    binding(0, &self.uniform),
                    binding(1, heads),
                    binding(2, records),
                ],
            })
            .into()
    }

    pub(super) fn new(gpu: &RenderResources, runner: &Runner, key: Key) -> Self {
        Self::from_stream(gpu, &runner.stream, &runner.scratch, key, false)
    }

    pub(super) fn from_stream(
        gpu: &RenderResources,
        stream: &Stream,
        scratch: &Scratch,
        key: Key,
        grid: bool,
    ) -> Self {
        let Key {
            rect,
            format: _,
            single,
            audit,
            ..
        } = key;
        let device = gpu.0.wgpu_device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Stage 9.1 view bridge"),
            source: wgpu::ShaderSource::Wgsl(include_str!("view.wgsl").into()),
        });
        let snapshot = gpu
            .0
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Read opaque MSAA depth"),
                layout: None,
                module: &shader,
                entry_point: Some(if single {
                    "snapshot_single"
                } else {
                    "snapshot"
                }),
                compilation_options: default(),
                cache: None,
            });
        let pipeline = Self::variant(gpu, &shader, key, false, grid);
        let uniform =
            gpu.0
                .create_buffer_with_data(&bevy::render::render_resource::BufferInitDescriptor {
                    label: Some("Physical viewport"),
                    contents: bytemuck::bytes_of(&rect),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
        let mut entries = vec![
            binding(0, &uniform),
            binding(1, &stream.live.heads),
            binding(2, &stream.saved),
        ];
        if grid {
            entries.push(binding(10, &stream.live.links));
        }
        let group = device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
            .into();
        let layer = key.live.then(|| {
            let pipeline = Self::presentation(gpu, &shader, key, true);
            let params = gpu.0.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Per-view opacity and sweep"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Independent fading surface"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[
                        binding(0, &uniform),
                        binding(1, &stream.live.heads),
                        binding(2, &stream.saved),
                        binding(6, &params),
                        binding(7, stream.live.raw_winners()),
                        binding(8, &scratch.centres),
                        binding(9, &scratch.points),
                    ],
                })
                .into();
            Layer {
                pipeline,
                group,
                params,
            }
        });
        Self {
            layer,
            pipeline,
            group,
            rect,
            uniform,
            depth: stream.live.opaque_depth.clone(),
            snapshot,
            observed: (audit || key.live).then(|| {
                gpu.0.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Depth after voxel composition"),
                    size: stream.live.opaque_depth.size(),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            }),
        }
    }

    pub(super) fn snapshot_scene(
        &self,
        gpu: &RenderResources,
        ctx: &mut RenderContext,
        depth: &ViewDepthStencilTexture,
    ) {
        self.read_depth(gpu, ctx, depth, &self.depth);
    }

    pub(super) fn read_depth(
        &self,
        gpu: &RenderResources,
        ctx: &mut RenderContext,
        depth: &ViewDepthStencilTexture,
        destination: &Buffer,
    ) {
        self.snapshot_with(gpu, ctx, depth, destination, &self.snapshot, None);
    }

    // The optional fine level is produced by the same workgroup as the
    // snapshot. The normal and post-composition reads keep their layout.
    pub(super) fn snapshot_with(
        &self,
        gpu: &RenderResources,
        ctx: &mut RenderContext,
        depth: &ViewDepthStencilTexture,
        destination: &Buffer,
        pipeline: &ComputePipeline,
        fine: Option<&Buffer>,
    ) {
        let texture = depth.texture();
        assert_eq!(texture.format(), wgpu::TextureFormat::Depth32Float);
        assert!(matches!(texture.sample_count(), 1 | 4));
        assert!(
            texture
                .usage()
                .contains(wgpu::TextureUsages::TEXTURE_BINDING)
        );
        let entries = [
            binding(0, &self.uniform),
            wgpu::BindGroupEntry {
                binding: if texture.sample_count() == 1 { 5 } else { 3 },
                resource: wgpu::BindingResource::TextureView(
                    &depth.attachment.texture.default_view,
                ),
            },
            binding(4, destination),
            binding(6, fine.unwrap_or(destination)),
        ];
        let group = gpu
            .0
            .wgpu_device()
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries[..3 + usize::from(fine.is_some())],
            });
        let mut pass = ctx
            .command_encoder()
            .begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Snapshot opaque depth"),
                ..default()
            });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(self.rect.z.div_ceil(8), self.rect.w.div_ceil(8), 1);
    }
}

pub(super) fn before(view: ViewQuery<&Frame>, mut ctx: RenderContext) {
    let frame = view.into_inner();
    if frame.control {
        // Clear on every switch back from the depth-aware route.
        ctx.command_encoder()
            .clear_buffer(&frame.surface.depth, 0, None);
        ctx.add_command_buffer(frame.commands.lock().unwrap().take().unwrap());
    }
}

pub(super) fn after(
    view: ViewQuery<(&Frame, &ViewDepthStencilTexture, &ViewTarget)>,
    host: Res<Host>,
    mut ctx: RenderContext,
) {
    let (frame, depth, target) = view.into_inner();
    if frame.control {
        return;
    }
    let surface = &frame.surface;
    surface.snapshot_scene(&host.pipes.renderer.gpu, &mut ctx, depth);
    ctx.add_command_buffer(frame.commands.lock().unwrap().take().unwrap());
    // Transparent3d owns the only colour draw for a fading character.
    if frame.fade.is_some() {
        return;
    }
    present(surface, &mut ctx, depth, target);
    if surface.layer.is_none()
        && let Some(destination) = &surface.observed
    {
        surface.read_depth(&host.pipes.renderer.gpu, &mut ctx, depth, destination);
    }
}

pub(super) fn present(
    surface: &Surface,
    ctx: &mut RenderContext,
    depth: &ViewDepthStencilTexture,
    target: &ViewTarget,
) {
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("Composite opaque voxel samples"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    let [x, y, w, h] = surface.rect.to_array();
    pass.set_scissor_rect(x, y, w, h);
    pass.set_render_pipeline(&surface.pipeline);
    pass.set_bind_group(0, &surface.group, &[]);
    pass.draw(0..3, 0..1);
}

// Probe the attachment after Transparent3d as well as the pre-compute snapshot.
pub(super) fn observe_live(
    view: ViewQuery<(&Frame, &ViewDepthStencilTexture)>,
    host: Res<Host>,
    mut ctx: RenderContext,
) {
    let (frame, depth) = view.into_inner();
    let surface = &frame.surface;
    if surface.layer.is_some() {
        surface.read_depth(
            &host.pipes.renderer.gpu,
            &mut ctx,
            depth,
            surface.observed.as_ref().unwrap(),
        );
    }
}
