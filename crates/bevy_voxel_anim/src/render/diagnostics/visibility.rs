//! The benchmark and the audited redraw execute this same single-setting kernel.
//! The audit places its bitset after the diagnostic planes. The benchmark
//! places it immediately after the nearest-depth plane.
use super::compaction::{Compaction, Job};
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupEntries, BindGroupLayout, Buffer, BufferInitDescriptor, BufferUsages,
            CommandEncoder, ComputePipeline, PipelineCompilationOptions,
            RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource,
        },
        renderer::RenderDevice,
        view::ExtractedView,
    },
};

pub fn pipeline(device: &RenderDevice, cutoff_px: f64) -> ComputePipeline {
    let source = concat!(
        include_str!("job.wgsl"),
        "\n",
        include_str!("projection.wgsl"),
        "\n",
        include_str!("visible.wgsl")
    );
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Conservative voxel visibility"),
        source: ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("Conservative voxel visibility"),
        layout: None,
        module: &module,
        entry_point: Some("visible"),
        compilation_options: PipelineCompilationOptions {
            constants: &[("VISIBILITY_CUTOFF_PX", cutoff_px)],
            ..default()
        },
        cache: None,
    })
}

pub(super) fn camera(view: &ExtractedView, size: UVec2, tile: u32, id: u32) -> [u32; 36] {
    let world = view.world_from_view.to_matrix();
    let clip = view
        .clip_from_world
        .unwrap_or_else(|| view.clip_from_view * world.inverse());
    let mut camera = [0u32; 36];
    camera[..32].copy_from_slice(bytemuck::cast_slice(&[
        clip.to_cols_array(),
        world.to_cols_array(),
    ]));
    camera[32..].copy_from_slice(&[size.x, size.y, tile, id]);
    camera
}

pub struct Dispatch<'a> {
    pub device: &'a RenderDevice,
    pub view: &'a ExtractedView,
    pub rows: &'a Buffer,
    pub centres: &'a Buffer,
    pub scratch: &'a Buffer,
    pub compact: &'a Compaction,
}

impl Dispatch<'_> {
    pub fn record(&self, enc: &mut CommandEncoder, kernel: &ComputePipeline, jobs: &[Job]) {
        let layout = BindGroupLayout::from(kernel.get_bind_group_layout(0));
        let groups = [0, 1].map(|id| {
            let params = self.device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Voxel visibility camera"),
                contents: bytemuck::cast_slice(&camera(self.view, self.view.viewport.zw(), 0, id)),
                usage: BufferUsages::UNIFORM,
            });
            self.device.create_bind_group(
                "Voxel visibility",
                &layout,
                &BindGroupEntries::sequential((
                    params.as_entire_binding(),
                    self.rows.as_entire_binding(),
                    self.centres.as_entire_binding(),
                    self.compact.jobs.as_entire_binding(),
                    self.scratch.as_entire_binding(),
                )),
            )
        });
        let width = jobs
            .iter()
            .map(|job| job.count)
            .max()
            .unwrap_or_default()
            .div_ceil(128);
        let height = u32::try_from(jobs.len()).unwrap_or_default() * 2;
        let mut pass = enc.begin_compute_pass(&default());
        pass.set_pipeline(kernel);
        for group in &groups {
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(width, height, 1);
        }
    }
}
