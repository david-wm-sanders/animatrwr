//! Plan 25. Queue capture can use per-tile scissors or one hardware
//! rectangle per batch. Both feed the same compact sample resolver.
use super::{
    BindGroup, BindGroupEntries, Buffer, CommandEncoder, ComputePassDescriptor, Pipelines,
    RecordDiagnostics, RenderDevice, RenderPassDepthStencilAttachment, RenderPassDescriptor,
    TileQueue, Work, default,
};
use crate::{MsaaOit, experimental::CaptureGrid, geometry::SIDE};
use bevy::render::render_resource::{TextureView, WgpuLimits};

// The 256-tile pilot needs a distinct shader layout. All smaller
// batches retain the ordinary compositor's 128-origin prefix.
pub(crate) fn origin_capacity(width: u32) -> u32 {
    if width > super::MAX_TILES {
        256
    } else {
        super::MAX_TILES
    }
}

pub(super) fn heads_offset(width: u32) -> u64 {
    super::batches::heads_offset(origin_capacity(width))
}

pub(crate) fn supports_queue(device: &RenderDevice, budget: u32, width: u32) -> bool {
    fits_queue(&device.limits(), budget, width)
}

fn fits_queue(limits: &WgpuLimits, budget: u32, width: u32) -> bool {
    (1..=256).contains(&width)
        && budget >= width * MsaaOit::MIN_FRAGMENT_POOL_BYTES
        && limits.max_compute_workgroups_per_dimension >= width * 4
        && heads_offset(width) + super::batches::head_bytes(width)
            <= limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        && limits.max_bindings_per_bind_group > 8
        && limits.max_storage_buffers_per_shader_stage >= 4
}

#[test]
fn queue_limits_include_all_sample_dispatches_and_the_origin_table() {
    let defaults = WgpuLimits::default();
    for width in [0, 257, u32::MAX] {
        assert!(!fits_queue(&defaults, u32::MAX, width));
    }
    for width in [32, 64, 128, 256] {
        let budget = width * MsaaOit::MIN_FRAGMENT_POOL_BYTES;
        let bytes = heads_offset(width) + super::batches::head_bytes(width);
        let mut limits = WgpuLimits {
            max_compute_workgroups_per_dimension: 4 * width,
            max_storage_buffer_binding_size: bytes,
            max_buffer_size: bytes,
            ..WgpuLimits::default()
        };
        assert!(fits_queue(&limits, budget, width));
        assert!(!fits_queue(&limits, budget - 1, width));
        limits.max_compute_workgroups_per_dimension -= 1;
        assert!(!fits_queue(&limits, budget, width));
        limits.max_compute_workgroups_per_dimension += 1;
        limits.max_storage_buffer_binding_size -= 1;
        assert!(!fits_queue(&limits, budget, width));
        limits.max_storage_buffer_binding_size += 1;
        limits.max_buffer_size -= 1;
        assert!(!fits_queue(&limits, budget, width));
    }
}

pub(super) fn capture_group(
    device: &RenderDevice,
    pipelines: &Pipelines,
    queue: &TileQueue,
    geometry: &Buffer,
    scene: &TextureView,
    lists: &Buffer,
    nodes: &Buffer,
) -> BindGroup {
    if pipelines.rectangular {
        // No triangle list reads. The fragment shader looks up its slot.
        return device.create_bind_group(
            "OIT batch capture",
            &pipelines.capture.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (0, geometry.as_entire_binding()),
                (1, scene),
                (2, lists.as_entire_binding()),
                (3, nodes.as_entire_binding()),
                (6, queue.mapping.as_entire_binding()),
            )),
        );
    }
    device.create_bind_group(
        "OIT queued capture",
        &pipelines.capture.get_bind_group_layout(0).into(),
        &BindGroupEntries::with_indices((
            (0, geometry.as_entire_binding()),
            (1, scene),
            (2, lists.as_entire_binding()),
            (3, nodes.as_entire_binding()),
            (6, queue.mapping.as_entire_binding()),
            (7, queue.ids[0].as_entire_binding()),
            (8, queue.ids[1].as_entire_binding()),
        )),
    )
}

impl Work {
    pub(super) fn queued_tiles(
        &self,
        world: &super::World,
        encoder: &mut CommandEncoder,
        pipelines: &Pipelines,
        depth: &TextureView,
        extra: Option<&BindGroup>,
        batch_queue: &(u32, TileQueue),
    ) -> u32 {
        let mut draws = 0;
        let &(width, ref queue) = batch_queue;
        let columns = self.size.x.div_ceil(SIDE);
        let rows = self.size.y.div_ceil(SIDE);
        let tiles = columns * rows;
        let rectangles = if pipelines.rectangular {
            CaptureGrid::new(bevy::prelude::UVec2::new(columns, rows), width)
        } else {
            None
        };
        let batches = rectangles.map_or_else(|| tiles.div_ceil(width), CaptureGrid::batches);
        let stride = 4 + 8 * u64::from(width);
        encoder.copy_buffer_to_buffer(&queue.failed, 0, &self.lists, 0, 4);
        let split = self
            .deep
            .as_ref()
            .zip(pipelines.deep.as_ref())
            .map(|(jobs, pipes)| (jobs, pipes, jobs.bind(world, pipes)));
        // Per-pass timestamps identify a single dispatch. Multiple batches
        // share the outer interval and must not exhaust the query budget.
        let recorder = world
            .get_resource::<super::DiagnosticsRecorder>()
            .filter(|_| batches == 1);

        let observer = world.get_resource::<super::BatchObserver>();
        for batch in 0..batches {
            encoder.copy_buffer_to_buffer(
                &self.headers,
                stride * u64::from(batch),
                &self.lists,
                4,
                stride,
            );
            encoder.clear_buffer(&self.lists, heads_offset(width), None);
            // Preserve physical offsets. A cloud-only batch must still
            // clear heads and resolve, even when it has no capture pass.
            let mut capture = (batch * width..tiles.min((batch + 1) * width))
                .filter(|&tile| self.capture_mask.includes(tile))
                .peekable();
            if rectangles.is_some() || capture.peek().is_some() {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("OIT queued capture"),
                    depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    ..default()
                });
                pass.set_pipeline(&pipelines.capture);
                pass.set_bind_group(0, &*self.capture, &[]);
                if let Some(grid) = rectangles {
                    let rect = grid.scissor(batch, self.size);
                    pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
                    let first = 3 * batch;
                    pass.draw(first..first + 3, 0..self.triangle_count);
                    draws += 1;
                } else {
                    for tile in capture {
                        draws += 1;
                        let x = tile % columns * SIDE;
                        let y = tile / columns * SIDE;
                        pass.set_scissor_rect(
                            x,
                            y,
                            SIDE.min(self.size.x - x),
                            SIDE.min(self.size.y - y),
                        );
                        pass.draw_indirect(&queue.commands, 16 * u64::from(batches + tile));
                    }
                }
            }
            if let Some((jobs, ..)) = &split {
                jobs.reset(encoder);
            }
            if let Some(observer) = observer {
                (observer.0)(world, encoder, super::BatchPoint::Resolve);
            }
            let interval = recorder.time_span(encoder, "ordinary");
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("OIT queued resolve"),
                ..default()
            });
            pass.set_pipeline(&pipelines.resolve);
            pass.set_bind_group(0, &*self.resolve, &[]);
            if let Some(group) = extra {
                pass.set_bind_group(1, &**group, &[]);
            }
            if queue.indirect {
                pass.dispatch_workgroups_indirect(&queue.commands, 16 * u64::from(batch));
            } else {
                // Unused origins are safely outside the viewport.
                pass.dispatch_workgroups(2, 2, 4 * width);
            }
            drop(pass);
            interval.end(encoder);
            if let Some(observer) = observer {
                (observer.0)(world, encoder, super::BatchPoint::Resolved);
            }
            if let Some((jobs, pipes, pages)) = &split {
                jobs.drain(encoder, pipes, pages, recorder, batch);
            }
        }
        draws
    }
}
