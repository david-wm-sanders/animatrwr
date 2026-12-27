//! Batch-local replay for samples which overflow the eight-key network.
//! Arguments have their own buffer so the consumer can read jobs while
//! using the arguments as an indirect dispatch source.
use super::{
    BindGroup, BindGroupEntries, Buffer, BufferUsages, CommandEncoder, ComputePassDescriptor,
    ComputePipeline, CurrentView, DiagnosticsRecorder, RecordDiagnostics, RenderDevice, World,
    buffer, default,
};
use crate::experimental::{DeepQueue, ProviderView};
use bevy::render::render_resource::TextureView;

fn job_bytes(width: u32, capacity: u32) -> u64 {
    // Aligned counter followed by (one-based output index, mesh head).
    8 + 8 * u64::from(capacity.min(width * 1024))
}

pub(crate) fn supports_deep(device: &RenderDevice, provider: &ProviderView, width: u32) -> bool {
    let Some(config) = &provider.deep else {
        return false;
    };
    let limits = device.limits();
    limits.max_bindings_per_bind_group > 10
        && limits.max_storage_buffers_per_shader_stage >= 4 + provider.input.storage
        && limits.max_compute_workgroup_size_x >= 64
        && limits.max_compute_workgroups_per_dimension >= width * 16
        && job_bytes(width, config.capacity.get())
            <= limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
}

pub(super) struct Pipes {
    pub arguments: ComputePipeline,
    pub consume: ComputePipeline,
}

pub(super) struct Batch {
    config: DeepQueue,
    jobs: Buffer,
    dispatch: Buffer,
    arguments: BindGroup,
    consume: BindGroup,
}

impl Batch {
    pub fn new(
        device: &RenderDevice,
        pipes: &Pipes,
        config: &DeepQueue,
        width: u32,
        scene: &TextureView,
        nodes: &Buffer,
        output: &Buffer,
    ) -> Self {
        let jobs = buffer(
            device,
            job_bytes(width, config.capacity.get()),
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        );
        let dispatch = buffer(
            device,
            16,
            BufferUsages::STORAGE | BufferUsages::INDIRECT | BufferUsages::COPY_SRC,
        );
        let arguments = device.create_bind_group(
            "Deep job count",
            &pipes.arguments.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (9, jobs.as_entire_binding()),
                (10, dispatch.as_entire_binding()),
            )),
        );
        let consume = device.create_bind_group(
            "Deep replay",
            &pipes.consume.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (1, scene),
                (3, nodes.as_entire_binding()),
                (4, output.as_entire_binding()),
                (9, jobs.as_entire_binding()),
            )),
        );
        Self {
            config: config.clone(),
            jobs,
            dispatch,
            arguments,
            consume,
        }
    }

    pub fn resolve_group(
        &self,
        device: &RenderDevice,
        pipeline: &ComputePipeline,
        scene: &TextureView,
        lists: &Buffer,
        nodes: &Buffer,
        output: &Buffer,
    ) -> BindGroup {
        device.create_bind_group(
            "OIT resolve and enqueue",
            &pipeline.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (1, scene),
                (2, lists.as_entire_binding()),
                (3, nodes.as_entire_binding()),
                (4, output.as_entire_binding()),
                (9, self.jobs.as_entire_binding()),
            )),
        )
    }

    pub fn bind(&self, world: &World, pipes: &Pipes) -> BindGroup {
        (self.config.bind)(
            world,
            world.resource::<CurrentView>().0,
            &pipes.consume.get_bind_group_layout(1).into(),
        )
    }

    pub fn reset(&self, encoder: &mut CommandEncoder) {
        encoder.clear_buffer(&self.jobs, 0, Some(4));
    }

    pub fn drain(
        &self,
        encoder: &mut CommandEncoder,
        pipes: &Pipes,
        pages: &BindGroup,
        recorder: Option<&DiagnosticsRecorder>,
        batch: u32,
    ) {
        let interval = recorder.time_span(encoder, "deep_arguments");
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("Deep arguments"),
                ..default()
            });
            pass.set_pipeline(&pipes.arguments);
            pass.set_bind_group(0, &*self.arguments, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        interval.end(encoder);
        let interval = recorder.time_span(encoder, "deep_consume");
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("Deep replay"),
                ..default()
            });
            pass.set_pipeline(&pipes.consume);
            pass.set_bind_group(0, &*self.consume, &[]);
            pass.set_bind_group(1, &**pages, &[]);
            pass.dispatch_workgroups_indirect(&self.dispatch, 0);
        }
        interval.end(encoder);
        if let Some(destination) = &self.config.evidence {
            let offset = 16 * u64::from(batch);
            if offset + 16 <= destination.size() {
                encoder.copy_buffer_to_buffer(&self.dispatch, 0, destination, offset, 16);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_cooperative_variants() {
        use naga::valid::{Capabilities, ValidationFlags, Validator};
        for width in [16, 32, 64] {
            let source = crate::experimental::ResolveShader::wave_source(
                include_str!("../mesh_only.wgsl"),
                256,
                width,
            );
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        }
    }

    #[test]
    fn jobs_cover_at_most_one_batch() {
        assert_eq!(job_bytes(256, u32::MAX), 2 * 1024 * 1024 + 8);
        assert_eq!(job_bytes(32, u32::MAX), 256 * 1024 + 8);
        assert_eq!(job_bytes(32, 37), 304);
    }
}
