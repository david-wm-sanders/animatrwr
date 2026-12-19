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
    /// submit immediately. GPU-built draws hand the encoder to Bevy at graph startup.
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

    #[cfg(feature = "experimental-multi-draw")]
    pub(super) fn enqueue(&mut self, pending: &mut bevy::render::renderer::PendingCommandBuffers) {
        if let Some(encoder) = self.0.take() {
            pending.push_encoder(encoder, "voxel compute");
        }
    }

    pub(super) fn submit(&mut self, queue: &RenderQueue) {
        if let Some(encoder) = self.0.take() {
            // Pending queue writes precede all recorded passes on the same queue.
            queue.submit([encoder.finish()]);
        }
    }
}

/// Upload at most one contiguous span. The caller keeps the last uploaded
/// values until recording succeeds. A length change always rewrites the prefix.
#[cfg(feature = "experimental-multi-draw")]
pub(super) fn upload_changed<T: bytemuck::NoUninit + PartialEq>(
    data: &mut bevy::render::render_resource::RawBufferVec<T>,
    previous: &[T],
    device: &RenderDevice,
    queue: &RenderQueue,
) -> usize {
    let len = data.len();
    if data.buffer().is_some() && len == previous.len() {
        let Some(range) = changed_span(data.values(), previous) else {
            return 0;
        };
        let bytes = range.len() * size_of::<T>();
        if data.write_buffer_range(queue, range).is_ok() {
            return bytes;
        }
    }
    data.write_buffer(device, queue);
    len * size_of::<T>()
}

#[cfg(feature = "experimental-multi-draw")]
fn changed_span<T: PartialEq>(current: &[T], previous: &[T]) -> Option<std::ops::Range<usize>> {
    debug_assert_eq!(current.len(), previous.len());
    let start = current.iter().zip(previous).position(|(a, b)| a != b)?;
    let last = current.iter().zip(previous).rposition(|(a, b)| a != b)?;
    Some(start..last + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::tests::{new_device, read_buffer};
    use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};

    #[cfg(feature = "experimental-multi-draw")]
    #[test]
    fn upload_span_includes_gaps_but_skips_unchanged_edges() {
        let old = [0; 5];
        assert_eq!(changed_span(&old, &old), None);
        assert_eq!(changed_span(&[0, 0, 1, 0, 0], &old), Some(2..3));
        assert_eq!(changed_span(&[0, 1, 0, 1, 0], &old), Some(1..4));
        assert_eq!(changed_span(&[1, 0, 0, 0, 1], &old), Some(0..5));
    }

    fn test_buffer(device: &RenderDevice) -> Buffer {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size: 8,
            usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    #[cfg(feature = "experimental-multi-draw")]
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn pending_compute_precedes_both_camera_encoders() {
        use bevy::render::renderer::PendingCommandBuffers;
        use bevy::tasks::{ComputeTaskPool, TaskPool};

        ComputeTaskPool::get_or_init(TaskPool::new);
        let gpu = new_device();
        let source = test_buffer(&gpu.0);
        let mut commands = ComputeEncoder::default();
        let mut pending = PendingCommandBuffers::default();
        commands.begin(&gpu.0).clear_buffer(&source, 4, Some(4));
        commands.enqueue(&mut pending);
        commands.enqueue(&mut pending);
        assert_eq!(pending.len(), 1);

        let cameras = [test_buffer(&gpu.0), test_buffer(&gpu.0)];
        for result in &cameras {
            let mut camera = gpu.0.create_command_encoder(&default());
            camera.copy_buffer_to_buffer(&source, 0, result, 0, 8);
            pending.push_encoder(camera, "camera");
        }
        // The upload must precede the clear, which must precede both reads.
        gpu.1.write_buffer(&source, 0, &[7; 8]);
        gpu.1.submit(pending.finish());
        assert!(pending.is_empty());
        for result in &cameras {
            assert_eq!(read_buffer(&gpu, result), [7, 7, 7, 7, 0, 0, 0, 0]);
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn shared_passes_wait_for_one_submit_and_preserve_pending_writes() {
        let gpu = new_device();
        let (source, result) = (test_buffer(&gpu.0), test_buffer(&gpu.0));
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
