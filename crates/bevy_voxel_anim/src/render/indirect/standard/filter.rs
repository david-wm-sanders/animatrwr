//! Hardware writes multisampled integer attachments. Contour generation
//! and presentation use the same tile order and shader as the compute camera.
use bevy::render::render_resource::binding_types::{
    storage_buffer, storage_buffer_read_only, texture_2d_multisampled,
    texture_depth_2d_multisampled, uniform_buffer,
};
use bevy::{
    prelude::*,
    render::{
        render_phase::TrackedRenderPass,
        render_resource::{
            BindGroupEntries, BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            Buffer, BufferDescriptor, BufferInitDescriptor, BufferUsages, CachedComputePipelineId,
            CachedRenderPipelineId, ComputePassDescriptor, ComputePipeline,
            ComputePipelineDescriptor, Extent3d, LoadOp, Operations, PipelineCache,
            RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor,
            RenderPipeline, ShaderStages, StoreOp, TextureDescriptor, TextureDimension,
            TextureFormat, TextureFormatFeatureFlags, TextureSampleType, TextureUsages,
            TextureView,
        },
        renderer::{RenderAdapter, RenderContext, RenderDevice, RenderQueue},
        view::ViewDepthStencilTexture,
    },
};

pub(super) struct Pipelines {
    filter: CachedComputePipelineId,
    solid: CachedRenderPipelineId,
    fade: CachedRenderPipelineId,
}
pub(super) struct Ready {
    filter: ComputePipeline,
    solid: RenderPipeline,
    fade: RenderPipeline,
}
impl Pipelines {
    pub fn new(cache: &PipelineCache, server: &AssetServer) -> Self {
        let entries = BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<UVec4>(false),
                texture_2d_multisampled(TextureSampleType::Uint),
                texture_2d_multisampled(TextureSampleType::Uint),
                storage_buffer_read_only::<[u32; 5]>(false),
                texture_depth_2d_multisampled(),
                storage_buffer::<UVec2>(false),
                texture_depth_2d_multisampled(),
            ),
        );
        let filter = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("Hardware Standard contours".into()),
            layout: vec![BindGroupLayoutDescriptor::new(
                "Hardware Standard",
                &entries,
            )],
            shader: server.load("embedded://bevy_voxel_anim/shaders/raster/contours.wesl"),
            shader_defs: vec!["RINGS".into(), "VIEW_BATCH".into(), "HARDWARE".into()],
            entry_point: Some("contours".into()),
            zero_initialize_workgroup_memory: true,
            ..default()
        });
        let shader = server.load("embedded://bevy_voxel_anim/shaders/raster/camera.wesl");
        Self {
            filter,
            solid: crate::render::standard::present(cache, &shader, false),
            fade: crate::render::standard::present(cache, &shader, true),
        }
    }
    pub fn ready(&self, cache: &PipelineCache) -> Option<Ready> {
        Some(Ready {
            filter: cache.get_compute_pipeline(self.filter)?.clone(),
            solid: cache.get_render_pipeline(self.solid)?.clone(),
            fade: cache.get_render_pipeline(self.fade)?.clone(),
        })
    }
}

fn output_bytes(size: UVec2) -> u64 {
    u64::from(size.x.div_ceil(8)) * u64::from(size.y.div_ceil(8)) * 64 * 4 * 8
}
pub(super) fn supported(adapter: &RenderAdapter, device: &RenderDevice, size: UVec2) -> bool {
    let limits = device.limits();
    size.min_element() > 0
        && size.max_element() <= limits.max_texture_dimension_2d
        && output_bytes(size)
            <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
        && limits.max_compute_invocations_per_workgroup >= 256
        && [TextureFormat::R32Uint, TextureFormat::Depth32Float]
            .iter()
            .all(|&format| {
                let features = adapter.get_texture_format_features(format);
                features
                    .flags
                    .contains(TextureFormatFeatureFlags::MULTISAMPLE_X4)
                    && features
                        .allowed_usages
                        .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING)
            })
}

fn uniform(device: &RenderDevice, bytes: &[u8]) -> Buffer {
    device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("Standard uniform"),
        contents: bytes,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
    })
}
pub(super) fn opacity(device: &RenderDevice, alpha: f32) -> Buffer {
    uniform(device, bytemuck::bytes_of(&alpha))
}
struct Window {
    rect: URect,
    params: Buffer,
}

// Outward rounding covers every 8 px tile copied into the OIT pages.
// Clip only the final group to the viewport for hardware presentation.
fn aligned(rect: URect, size: UVec2) -> URect {
    URect {
        min: rect.min / 16 * 16,
        max: rect.max.map(|n| n.div_ceil(16) * 16).min(size),
    }
}

pub(super) struct Scratch {
    pub size: UVec2,
    private: Vec<Window>,
    rect: Buffer,
    owner: TextureView,
    colour: TextureView,
    pub(super) depth: TextureView,
    paint: Buffer,
    pub(super) output: Buffer,
}
fn storage(device: &RenderDevice, size: u64) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("Standard samples"),
        size,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}
impl Scratch {
    pub fn new(device: &RenderDevice, size: UVec2) -> Self {
        let attachment = |format| {
            device
                .create_texture(&TextureDescriptor {
                    label: Some("Standard surface"),
                    size: Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                    dimension: TextureDimension::D2,
                    mip_level_count: 1,
                    sample_count: 4,
                    format,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        Self {
            size,
            private: Vec::new(),
            rect: uniform(
                device,
                bytemuck::bytes_of(&UVec4::new(0, 0, size.x, size.y)),
            ),
            owner: attachment(TextureFormat::R32Uint),
            colour: attachment(TextureFormat::R32Uint),
            depth: attachment(TextureFormat::Depth32Float),
            paint: storage(device, 20),
            output: storage(device, output_bytes(size)),
        }
    }
    pub fn windows(
        &mut self,
        regions: impl ExactSizeIterator<Item = URect>,
        device: &RenderDevice,
        queue: &RenderQueue,
    ) {
        // All draws share one submission. Keep one origin per dispatch so
        // later writes cannot change the origin used by an earlier draw.
        self.private.truncate(regions.len());
        for (i, region) in regions.enumerate() {
            let rect = aligned(region, self.size);
            let params = UVec4::new(rect.min.x / 16, rect.min.y / 16, self.size.x, self.size.y);
            if let Some(window) = self.private.get_mut(i) {
                if window.rect.min != rect.min {
                    queue.write_buffer(&window.params, 0, bytemuck::bytes_of(&params));
                }
                window.rect = rect;
            } else {
                self.private.push(Window {
                    rect,
                    params: uniform(device, bytemuck::bytes_of(&params)),
                });
            }
        }
    }
    pub fn upload(&mut self, device: &RenderDevice, queue: &RenderQueue, styles: &[[u32; 5]]) {
        let bytes = bytemuck::cast_slice(styles);
        if self.paint.size() < bytes.len() as u64 {
            self.paint = storage(device, bytes.len() as u64);
        }
        queue.write_buffer(&self.paint, 0, bytes);
    }
    pub fn begin<'a>(&'a self, ctx: &'a mut RenderContext) -> TrackedRenderPass<'a> {
        let colours = [&self.owner, &self.colour].map(|view| {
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
        ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("Capture Standard surface"),
            color_attachments: &colours,
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        })
    }
    pub fn filter(
        &self,
        ctx: &mut RenderContext,
        device: &RenderDevice,
        depth: &ViewDepthStencilTexture,
        ready: &Ready,
        private: Option<usize>,
    ) {
        let (params, size) = private.map_or((&self.rect, self.size), |i| {
            let window = &self.private[i];
            (&window.params, window.rect.size())
        });
        let filter = &ready.filter;
        let group = device.create_bind_group(
            "Filter Standard",
            &filter.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                &self.owner,
                &self.colour,
                self.paint.as_entire_binding(),
                &self.depth,
                self.output.as_entire_binding(),
                &depth.attachment.texture.default_view,
            )),
        );
        {
            let mut pass = ctx
                .command_encoder()
                .begin_compute_pass(&ComputePassDescriptor {
                    label: Some("Standard contours"),
                    ..default()
                });
            pass.set_pipeline(filter);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(size.x.div_ceil(16), size.y.div_ceil(16), 4);
        }
    }
    pub fn present(
        &self,
        ctx: &mut RenderContext,
        device: &RenderDevice,
        colour: &crate::render::standard::ViewColour,
        depth: &ViewDepthStencilTexture,
        ready: &Ready,
        fade: Option<&Buffer>,
    ) {
        let pipeline = if fade.is_some() {
            &ready.fade
        } else {
            &ready.solid
        };
        let mut entries = vec![
            BindGroupEntry {
                binding: 0,
                resource: self.rect.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 3,
                resource: self.output.as_entire_binding(),
            },
        ];
        if let Some(alpha) = fade {
            entries.push(BindGroupEntry {
                binding: 4,
                resource: alpha.as_entire_binding(),
            });
        }
        let group = device.create_bind_group(
            "Present Standard",
            &pipeline.get_bind_group_layout(0).into(),
            &entries,
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("Present Standard"),
            color_attachments: &[Some(colour.surface(fade.is_some()))],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        // A solo fade bypasses OIT. The previous actor's output outside
        // the dispatched window must never be blended into the scene.
        if fade.is_some() {
            let rect = self.private[0].rect;
            pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
        }
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[test]
fn private_windows_cover_complete_tiles_up_to_the_view_edge() {
    let size = UVec2::new(333, 195);
    for (input, expected) in [
        (URect::new(31, 17, 65, 48), URect::new(16, 16, 80, 48)),
        (
            URect::new(322, 177, 331, 194),
            URect::new(320, 176, 333, 195),
        ),
        (URect::new(0, 0, 333, 195), URect::new(0, 0, 333, 195)),
    ] {
        assert_eq!(aligned(input, size), expected);
    }
}
