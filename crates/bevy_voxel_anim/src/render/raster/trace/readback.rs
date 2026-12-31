//! Full tracing alone adds copy sources and asynchronous staging reads.
use super::super::{pass::CameraPass, pipelines::Slot};
use super::Trace;
use bevy::{
    prelude::*,
    render::{
        render_resource::{BufferDescriptor, BufferUsages, CommandEncoder, MapMode},
        renderer::RenderDevice,
    },
};
use std::sync::Arc;

// Sample at most 16 strips of 32 consecutive 8x8 tiles across the viewport.
// Vary the horizontal position so the samples include both edges and centre.
const TILE_BYTES: u64 = 8 * 8 * 4 * 8;
const MAX_POINTS: u32 = 8192;
const RECORD_BYTES: u64 = 24;

fn strips(tiles: UVec2) -> impl Iterator<Item = (u64, u64)> {
    let rows = tiles.y.min(16);
    let width = tiles.x.min(32);
    (0..rows).map(move |i| {
        let y = (2 * i + 1) * tiles.y / (2 * rows);
        let x = ((i * 7) % rows) * (tiles.x - width) / (rows - 1).max(1);
        (
            u64::from(y * tiles.x + x) * TILE_BYTES,
            u64::from(width) * TILE_BYTES,
        )
    })
}

impl Trace {
    pub fn record(
        &self,
        id: Entity,
        pass: &CameraPass,
        private: bool,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
    ) {
        let Some(route) = self.samples.get(&id).and_then(|s| s.route.as_ref()) else {
            return;
        };
        if route.factor == 0. || private != (route.factor < 1.) {
            return;
        }
        let seq = self.sequence;
        if Arc::strong_count(&self.pending) != 1 {
            info!("ultra-fade sample={seq} view={id} gpu=busy");
            return;
        }
        let layout = pass.reservation.layout;
        let first = route.first;
        let count = route.count;
        let n = count.min(MAX_POINTS);
        let header = 8;
        let records_end = header + u64::from(n) * RECORD_BYTES;
        let size = records_end + strips(layout.tiles).map(|(_, size)| size).sum::<u64>();
        let staging = device.create_buffer(&BufferDescriptor {
            label: Some("Ultra fade trace"),
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut copy = |slot, src, dst, len| {
            encoder.copy_buffer_to_buffer(&pass.buffers[&slot], src, &staging, dst, len);
        };
        copy(Slot::Status, 0, 0, 4);
        if private {
            copy(Slot::Opacity, 0, 4, 4);
        }
        copy(
            Slot::Records,
            u64::from(first) * RECORD_BYTES,
            header,
            records_end - header,
        );
        let mut dst = records_end;
        for (src, len) in strips(layout.tiles) {
            copy(Slot::Raw, src, dst, len);
            dst += len;
        }
        let pending = self.pending.clone();
        let read = staging.clone();
        let size = pass.reservation.size;
        encoder.map_buffer_on_submit(&staging, MapMode::Read, .., move |result| {
            if result.is_err() {
                warn!("ultra-fade sample={seq} view={id} map failed");
                return;
            }
            if let Ok(bytes) = read.slice(..).get_mapped_range() {
                let [status, bits]: [u32; 2] = bytemuck::pod_read_unaligned(&bytes[..8]);
                let alpha = private.then(|| f32::from_bits(bits));
                let (records, raw) = bytes[8..].split_at(n as usize * 24);
                let (projected, large) = projection_counts(records);
                let wins = winner_count(raw, first, count);
                info!("ultra-fade sample={seq} view={id} gpu size={size:?} status={status} ids={} private_alpha={alpha:?} projected={projected}/{n} oversized={large} sampled_wins={wins}/{}", layout.ids, raw.len()/8);
            } else {
                warn!("ultra-fade sample={seq} view={id} mapped range unavailable");
            }
            read.unmap();
            drop(pending);
        });
    }
}

// Mirror the half-open 1/256 px rectangles in atlas.wesl.
fn projection_counts(records: &[u8]) -> (usize, usize) {
    let mut projected = 0;
    let mut oversized = 0;
    for record in records.as_chunks::<24>().0 {
        let [x, y, right, bottom, _, _]: [u32; 6] = bytemuck::pod_read_unaligned(record);
        if right > x && bottom > y {
            projected += 1;
            let span = |lo, hi| (hi - 1u32) / 2048u32 - lo / 2048u32 + 1u32;
            oversized += usize::from(span(x, right) * span(y, bottom) > 64);
        }
    }
    (projected, oversized)
}

fn winner_count(raw: &[u8], first: u32, count: u32) -> usize {
    raw.as_chunks::<8>()
        .0
        .iter()
        .filter(|hit| {
            let [_, owner]: [u32; 2] = bytemuck::pod_read_unaligned(*hit);
            // surface_key encodes 1 + 2 * rank in the main-only view.
            owner != 0 && (first..first + count).contains(&((owner - 1) / 2))
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::super::Sample;
    use super::*;

    #[test]
    fn projection_uses_half_open_tile_bounds() {
        let edge = 64 * 256u32;
        let records = [
            [0, 0, 0, 0, 0, 0],
            [0, 0, edge, edge, 0, 0],
            [0, 0, edge + 1, edge, 0, 0],
        ];
        assert_eq!(projection_counts(bytemuck::cast_slice(&records)), (2, 1));
    }

    #[test]
    fn raw_ids_follow_the_opaque_prefix_or_restart_for_private() {
        let mut sample = Sample {
            camera: Entity::PLACEHOLDER,
            draw: Entity::PLACEHOLDER,
            label: String::new(),
            route: None,
        };
        let hits = [[0u32, 0], [0, 1], [0, 5], [0, 7], [0, 9], [0, 11]];
        for (alpha, first, wins) in [(None, 3, 2), (Some(0.5), 0, 1)] {
            sample.route(alpha, &[1, 2], 7, 900, 2);
            let route = sample.route.as_ref().unwrap();
            assert_eq!(route.first, first);
            assert_eq!(
                winner_count(bytemuck::cast_slice(&hits), route.first, route.count),
                wins
            );
        }
    }

    #[test]
    fn readback_is_bounded_and_stays_inside_raw_tiles() {
        for tiles in [UVec2::ONE, UVec2::new(100, 75), UVec2::new(480, 270)] {
            let mut end = 0;
            let mut bytes = 0;
            for (start, len) in strips(tiles) {
                assert!(start >= end);
                end = start + len;
                bytes += len;
            }
            assert!(end <= u64::from(tiles.element_product()) * TILE_BYTES);
            assert!((1..=1024 * 1024).contains(&bytes));
        }
    }
}
