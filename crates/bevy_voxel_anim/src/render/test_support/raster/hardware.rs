//! Native `R32Uint` sample owners, including clear samples along the edges.
use super::{Frame, RASTER, Rasteriser};
use crate::{
    point_pool::tests::read_buffer,
    render::test_support::shader::{DECODER, compile, kernel},
};
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupEntries, BindGroupLayout, Buffer, BufferUsages, ComputePipeline, ShaderSource,
        },
        settings::RenderResources,
    },
};
use wgpu as w;

pub const HARDWARE: &str = include_str!("hardware.wesl");

pub struct Hardware {
    draw: w::RenderPipeline,
    read: ComputePipeline,
    ids: w::TextureView,
    depth: w::TextureView,
    output: Buffer,
    pub size: UVec2,
}

impl Hardware {
    pub fn new(renderer: &Rasteriser, size: UVec2) -> Self {
        let gpu = &renderer.gpu;
        let device = gpu.0.wgpu_device();
        let count = renderer.coverage.samples();
        let msaa = (count == 4).then_some("MSAA");
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Hardware billboard reference"),
            source: ShaderSource::Wgsl(compile(RASTER, None, Some(DECODER)).unwrap().into()),
        });
        let draw = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Hardware billboard reference"),
            layout: None,
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("quad"),
                compilation_options: default(),
                buffers: &[],
            },
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("owner"),
                compilation_options: default(),
                targets: &[Some(w::TextureFormat::R32Uint.into())],
            }),
            primitive: default(),
            multisample: w::MultisampleState { count, ..default() },
            depth_stencil: Some(w::DepthStencilState {
                format: w::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(w::CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let attachment = |format| {
            device
                .create_texture(&w::TextureDescriptor {
                    label: None,
                    size: w::Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: count,
                    dimension: w::TextureDimension::D2,
                    format,
                    usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        Self {
            draw,
            read: kernel(gpu, HARDWARE, "read_ids", msaa),
            ids: attachment(w::TextureFormat::R32Uint),
            depth: attachment(w::TextureFormat::Depth32Float),
            output: gpu.0.create_buffer(&w::BufferDescriptor {
                label: None,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                size: u64::from(size.element_product()) * u64::from(count) * 8,
                mapped_at_creation: false,
            }),
            size,
        }
    }

    pub fn owners(&self, gpu: &RenderResources, frame: &Frame) -> Vec<u32> {
        self.samples(gpu, frame)
            .into_iter()
            .map(|[id, _]| id)
            .collect()
    }

    pub fn samples(&self, gpu: &RenderResources, frame: &Frame) -> Vec<[u32; 2]> {
        let device = &gpu.0;
        let read_group = device.create_bind_group(
            "Hardware sample readback",
            &BindGroupLayout::from(self.read.get_bind_group_layout(0)),
            &BindGroupEntries::with_indices((
                (1, w::BindingResource::TextureView(&self.ids)),
                (2, self.output.as_entire_binding()),
                (3, w::BindingResource::TextureView(&self.depth)),
            )),
        );
        let mut encoder = device.create_command_encoder(&default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &self.ids,
                    depth_slice: None,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::TRANSPARENT),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: w::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..default()
            });
            pass.set_pipeline(&self.draw);
            let layout = BindGroupLayout::from(self.draw.get_bind_group_layout(0));
            for batch in &frame.batches {
                let group = device.create_bind_group(
                    "Hardware reference draw",
                    &layout,
                    &BindGroupEntries::sequential((
                        batch.params.as_entire_binding(),
                        frame.staged_centres().as_entire_binding(),
                    )),
                );
                pass.set_bind_group(0, &*group, &[]);
                pass.draw(0..batch.count * 6, 0..batch.layers);
            }
        }
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.read);
            pass.set_bind_group(0, &*read_group, &[]);
            pass.dispatch_workgroups(self.size.x.div_ceil(8), self.size.y.div_ceil(8), 1);
        }
        gpu.1.submit([encoder.finish()]);
        read_buffer(gpu, &self.output)
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| bytemuck::pod_read_unaligned(v))
            .collect()
    }
}
