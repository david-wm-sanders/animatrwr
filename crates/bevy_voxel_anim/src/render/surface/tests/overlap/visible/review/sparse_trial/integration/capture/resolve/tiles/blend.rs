//! Read the overlay in a real 4× render pass. The dense control consumes
//! every lane. Only the sparse path consults the directory before loading.
use super::*;

pub(super) struct Blend {
    full: RenderPipeline,
    tiled: RenderPipeline,
    inspect: ComputePipeline,
    target: TextureView,
    pub(super) scene: Option<scene::Scene>,
}

impl Blend {
    pub(super) fn render(device: &RenderDevice, entry: &str) -> RenderPipeline {
        Self::render_source(device, entry, shader())
    }

    pub(super) fn render_source(
        device: &RenderDevice,
        entry: &str,
        source: String,
    ) -> RenderPipeline {
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("consume mixed overlay"),
            source: ShaderSource::Wgsl(source.into()),
        });
        device.create_render_pipeline(&RawRenderPipelineDescriptor {
            label: Some(entry),
            layout: None,
            vertex: RawVertexState {
                module: &module,
                entry_point: Some("screen"),
                buffers: &[],
                compilation_options: default(),
            },
            primitive: default(),
            depth_stencil: None,
            multisample: MultisampleState {
                count: 4,
                ..default()
            },
            fragment: Some(RawFragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: PipelineCompilationOptions {
                    constants: &[("STORAGE_SIDE", f64::from(SIDE))],
                    ..default()
                },
                targets: &[Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: (entry != "scene_pattern")
                        .then_some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    pub(super) fn new(
        device: &RenderDevice,
        width: u32,
        camera: Option<&bevy::render::view::ViewTarget>,
    ) -> Self {
        Self {
            scene: camera.map(scene::Scene::camera),
            full: Self::render(device, "blend_full"),
            tiled: Self::render(device, "blend_tiles"),
            inspect: pipeline(device, "inspect_blend"),
            target: camera.map_or_else(
                || gpu::texture(device, TextureFormat::Rgba16Float, width),
                |v| {
                    let msaa = v.sampled_main_texture().unwrap();
                    assert_eq!(msaa.sample_count(), 4);
                    msaa.create_view(&default())
                },
            ),
        }
    }

    pub(super) fn record(
        &self,
        encoder: &mut CommandEncoder,
        view: &Resolve,
        overlay: &Buffer,
        heads: Option<(&Buffer, Option<&RenderPipeline>)>,
        background: Vec4,
    ) {
        let device = view.world.resource::<RenderDevice>();
        let mut entries = DynamicBindGroupEntries::new_with_indices((
            (6, &view.mesh.opaque),
            (8, overlay.as_entire_binding()),
        ));
        let pipeline = if let Some((heads, custom)) = heads {
            entries = entries.extend_with_indices(((10, heads.as_entire_binding()),));
            custom.unwrap_or(&self.tiled)
        } else {
            &self.full
        };
        let group = device.create_bind_group(
            "consume mixed overlay",
            &pipeline.get_bind_group_layout(0).into(),
            &entries,
        );
        let [r, g, b, a] = background.to_array().map(f64::from);
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.target,
                depth_slice: None,
                resolve_target: self.scene.as_ref().map(|scene| &*scene.view),
                ops: Operations {
                    load: LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: StoreOp::Store,
                },
            })],
            ..default()
        });
        if let Some(scene) = &self.scene
            && let Some(pattern) = &scene.pattern
        {
            pass.set_pipeline(pattern);
            pass.draw(0..3, 0..4);
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.draw(0..3, 0..4);
    }

    pub(super) fn inspect(
        &self,
        encoder: &mut CommandEncoder,
        view: &Resolve,
        grid: Grid,
    ) -> Buffer {
        let output = view.mesh.storage(grid.bytes);
        let group = view.world.resource::<RenderDevice>().create_bind_group(
            "inspect blended lanes",
            &self.inspect.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices(((0, &self.target), (8, output.as_entire_binding()))),
        );
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.inspect);
        pass.set_bind_group(0, &*group, &[]);
        let [x, y] = grid.workgroups();
        pass.dispatch_workgroups(x, y, 4);
        output
    }
}
