//! Record voxel compute work in the render world. Only GPU-built submission
//! installs a shared encoder, spanning `PrepareBindGroups` and `RenderGraph::Begin`.
use bevy::{
    prelude::*,
    render::{
        render_resource::CommandEncoder,
        renderer::{RenderDevice, RenderQueue},
    },
};

#[derive(Resource, Default)]
pub(super) struct ComputeEncoder(Option<CommandEncoder>);

impl ComputeEncoder {
    /// Direct draws, CPU-built indirect draws and their visibility probes
    /// submit immediately. GPU-built draws defer submission until graph startup.
    pub(super) fn record<T>(
        pending: Option<&mut Self>,
        queue: &RenderQueue,
        record: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if let Some(shared) = pending {
            return record(shared);
        }
        let mut local = Self::default();
        let result = record(&mut local);
        local.submit(queue);
        result
    }

    pub(super) fn begin(&mut self, device: &RenderDevice) -> &mut CommandEncoder {
        self.0
            .get_or_insert_with(|| device.create_command_encoder(&default()))
    }

    pub(super) fn submit(&mut self, queue: &RenderQueue) {
        if let Some(encoder) = self.0.take() {
            // Pending queue writes precede all recorded passes on the same queue.
            queue.submit([encoder.finish()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::tests::{new_device, read_buffer};
    use bevy::render::render_resource::{BufferDescriptor, BufferUsages};

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn shared_passes_wait_for_one_submit_and_preserve_pending_writes() {
        let gpu = new_device();
        let buffer = || {
            gpu.0.create_buffer(&BufferDescriptor {
                label: None,
                size: 8,
                usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let (source, result) = (buffer(), buffer());
        let mut pending = ComputeEncoder::default();
        gpu.1.write_buffer(&source, 0, &[1; 8]);
        ComputeEncoder::record(Some(&mut pending), &gpu.1, |commands| {
            commands.begin(&gpu.0).clear_buffer(&source, 4, Some(4));
        });
        ComputeEncoder::record(Some(&mut pending), &gpu.1, |commands| {
            commands
                .begin(&gpu.0)
                .copy_buffer_to_buffer(&source, 0, &result, 0, 8);
        });
        // The later write must precede both operations. If either pass
        // submitted early the result would contain ones or an uncleared tail.
        gpu.1.write_buffer(&source, 0, &[2; 8]);
        pending.submit(&gpu.1);
        assert!(pending.0.is_none());
        assert_eq!(read_buffer(&gpu, &result), [2, 2, 2, 2, 0, 0, 0, 0]);

        // No compaction work this frame. Still flush the earlier pass.
        ComputeEncoder::record(Some(&mut pending), &gpu.1, |commands| {
            commands.begin(&gpu.0).clear_buffer(&result, 0, None);
        });
        pending.submit(&gpu.1);
        assert_eq!(read_buffer(&gpu, &result), [0; 8]);
    }
}
