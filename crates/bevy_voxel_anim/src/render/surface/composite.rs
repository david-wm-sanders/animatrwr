//! Blend the selected surface once per covered sample over the stored opaque pass.
use super::{Attachments, DEPTH, SAMPLES, SurfaceRequest};
use crate::{point_buffer::VoxelPoint8, render::GpuCloudInstance};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::{
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            BlendState, Buffer, BufferId, BufferInitDescriptor, BufferUsages, ColorTargetState,
            CompareFunction, DepthStencilState, FragmentState, MultisampleState,
            RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, ShaderStages, StoreOp,
            TextureFormat, TextureSampleType, VertexState,
            binding_types::{
                storage_buffer_read_only, texture_2d_multisampled, texture_depth_2d_multisampled,
                uniform_buffer,
            },
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};

#[derive(SystemParam)]
pub(super) struct Composite<'w> {
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    assets: Res<'w, AssetServer>,
}

/// The immutable point page and the posed centres use independent offsets.
pub(super) fn parameters(
    instance: &GpuCloudInstance,
    request: &SurfaceRequest,
    centre_start: u32,
) -> [u32; 8] {
    [
        instance.point_offset,
        instance.packed_outline_color,
        instance.packed_pose_palette_bias,
        request.opacity.to_bits(),
        centre_start,
        request.edge.to_bits(),
        request.width.to_bits(),
        0,
    ]
}

/// Reuse the group until either storage buffer or a private texture changes.
/// The owning attachment pair already scopes this cache to the camera and device.
pub(super) struct Bindings {
    page: BufferId,
    centres: BufferId,
    group: BindGroup,
    buffer: Buffer,
    words: [u32; 8],
}

impl Composite<'_> {
    pub(super) fn descriptor(&self, format: TextureFormat) -> RenderPipelineDescriptor {
        let layout = BindGroupLayoutDescriptor::new(
            "voxel surface composite",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d_multisampled(TextureSampleType::Uint),
                    texture_depth_2d_multisampled(),
                    storage_buffer_read_only::<VoxelPoint8>(false),
                    uniform_buffer::<[UVec4; 2]>(false),
                    storage_buffer_read_only::<Vec4>(false),
                ),
            ),
        );
        let shader = self
            .assets
            .load("embedded://bevy_voxel_anim/surface_composite.wesl");
        RenderPipelineDescriptor {
            label: Some("voxel surface composite".into()),
            layout: vec![layout],
            vertex: VertexState {
                shader: shader.clone(),
                entry_point: Some("triangle".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader,
                entry_point: Some("composite".into()),
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: default(),
                })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState {
                count: SAMPLES,
                ..default()
            },
            ..default()
        }
    }

    pub(super) fn bind(
        &self,
        pair: &mut Attachments,
        draw: Entity,
        page: &Buffer,
        centres: &Buffer,
        words: [u32; 8],
        pipeline: &RenderPipeline,
    ) -> BindGroup {
        if let Some(bindings) = pair.bindings.get_mut(&draw)
            && bindings.page == page.id()
            && bindings.centres == centres.id()
        {
            if bindings.words != words {
                self.queue
                    .write_buffer(&bindings.buffer, 0, bytemuck::bytes_of(&words));
                bindings.words = words;
            }
            return bindings.group.clone();
        }
        let buffer = self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("voxel surface parameters"),
            contents: bytemuck::bytes_of(&words),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });
        let group = self.device.create_bind_group(
            "voxel surface composite",
            &pipeline.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                &pair.owner.default_view,
                &pair.depth.default_view,
                page.as_entire_binding(),
                buffer.as_entire_binding(),
                centres.as_entire_binding(),
            )),
        );
        pair.bindings.insert(
            draw,
            Bindings {
                page: page.id(),
                centres: centres.id(),
                group: group.clone(),
                buffer,
                words,
            },
        );
        group
    }
}

pub(super) fn blend(
    ctx: &mut RenderContext,
    target: &ViewTarget,
    depth: &ViewDepthStencilTexture,
    pipeline: &RenderPipeline,
    group: &BindGroup,
) {
    // The opaque pass has stored both multisampled attachments. Bevy loads
    // them here and resolves the modified colour a second time.
    let colours = [Some(target.get_color_attachment())];
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("voxel surface composite"),
        color_attachments: &colours,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..SAMPLES);
}
