//! Test-only extraction of individual samples. Multisampled attachments cannot
//! be copied straight to a buffer, and resolving would lose the winning IDs.
pub(super) mod chunks;
pub(super) mod stream;
use super::super::Attachments;
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupEntries, BindGroupLayout, BufferDescriptor, BufferUsages, MapMode,
            RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource, TextureView,
        },
        renderer::{RenderDevice, RenderQueue},
    },
};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Sample {
    pub owner: u32,
    pub depth: f32,
}

pub(super) fn samples(world: &World, pair: &Attachments) -> Vec<[Sample; 4]> {
    with_depth(world, pair, &pair.depth.default_view)
}

pub(super) fn with_depth(
    world: &World,
    pair: &Attachments,
    depth: &TextureView,
) -> Vec<[Sample; 4]> {
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("read private surface samples"),
        source: ShaderSource::Wgsl(include_str!("readback.wgsl").into()),
    });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("read_samples"),
        compilation_options: default(),
        cache: None,
    });
    let size = pair.owner.texture.size();
    let bytes = u64::from(size.width) * u64::from(size.height) * size_of::<[Sample; 4]>() as u64;
    let allocate = |usage| {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size: bytes,
            usage,
            mapped_at_creation: false,
        })
    };
    let output = allocate(BufferUsages::STORAGE | BufferUsages::COPY_SRC);
    let staging = allocate(BufferUsages::COPY_DST | BufferUsages::MAP_READ);
    let group = device.create_bind_group(
        "read private surface samples",
        &BindGroupLayout::from(pipeline.get_bind_group_layout(0)),
        &BindGroupEntries::sequential((
            &pair.owner.default_view,
            depth,
            output.as_entire_binding(),
        )),
    );
    let mut encoder = device.create_command_encoder(&default());
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, bytes);
    queue.submit([encoder.finish()]);
    staging
        .slice(..)
        .map_async(MapMode::Read, |result| result.unwrap());
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let mapped = staging.slice(..).get_mapped_range().unwrap();
    bytemuck::cast_slice(&mapped).to_vec()
}
