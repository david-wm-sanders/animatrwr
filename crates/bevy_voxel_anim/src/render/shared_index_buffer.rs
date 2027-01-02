//! One immutable triangle list per device. A larger allocation replaces the
//! whole list before rendering, so all views in a frame use the same format.
use super::BillboardBuffers;
use crate::VoxelGeometryCache;
use bevy::{
    mesh::Indices,
    prelude::*,
    render::{
        MainWorld,
        render_resource::{Buffer, BufferInitDescriptor, BufferUsages, IndexFormat},
        renderer::RenderDevice,
    },
};

// With four vertices per quad, the last u16 triangle can use vertex 65,535.
const U16_QUADS: u32 = (u16::MAX as u32 + 1) / 4;

#[derive(Resource, Default)]
pub(super) struct SharedIndexBuffer {
    allocation: Option<Allocation>,
    allocations: usize,
}

struct Allocation {
    buffer: Buffer,
    format: IndexFormat,
    capacity: u32,
    bytes: usize,
}

// Both draw_indexed's range and the packed last vertex must fit in u32.
fn index_count(quads: u32) -> Option<u32> {
    quads.checked_sub(1)?.checked_mul(4)?.checked_add(3)?;
    quads.checked_mul(6)
}

// Round up to avoid rebuilding for each slightly larger model. Near the
// device limit, use the largest legal capacity rather than rejecting a fit.
fn capacity_for(points: usize, max_bytes: u64) -> Option<u32> {
    let quads = u32::try_from(points).ok()?;
    index_count(quads)?;
    let (width, maximum) = if quads <= U16_QUADS {
        (2, U16_QUADS)
    } else {
        (4, u32::MAX / 6)
    };
    let limit = u32::try_from(max_bytes / (6 * width))
        .unwrap_or(u32::MAX)
        .min(maximum);
    let capacity = quads.next_power_of_two().max(U16_QUADS).min(limit);
    (capacity >= quads).then_some(capacity)
}

// Each fetched index packs the point number above the two corner bits.
fn quad_indices(point_count: u32) -> Indices {
    let indices = (0..point_count).flat_map(|point_index| {
        let base = point_index << 2;
        [base, base + 1, base + 2, base + 2, base + 1, base + 3]
    });
    if point_count <= U16_QUADS {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "At most 16,384 quads, so the largest vertex index is 65,535"
        )]
        let narrow = indices.map(|index| index as u16).collect();
        Indices::U16(narrow)
    } else {
        Indices::U32(indices.collect())
    }
}

impl SharedIndexBuffer {
    pub(super) fn prefix(&self, points: usize) -> Option<(&Buffer, IndexFormat, u32)> {
        let allocation = self.allocation.as_ref()?;
        let quads = u32::try_from(points).ok()?;
        if quads > allocation.capacity {
            return None;
        }
        Some((&allocation.buffer, allocation.format, index_count(quads)?))
    }

    fn grow(&mut self, device: &RenderDevice, capacity: u32) {
        let indices = quad_indices(capacity);
        let contents = match &indices {
            Indices::U16(data) => bytemuck::cast_slice(data),
            Indices::U32(data) => bytemuck::cast_slice(data),
        };
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("voxel billboard shared index buffer"),
            contents,
            usage: BufferUsages::INDEX,
        });
        let format = IndexFormat::from(&indices);
        self.allocations += 1;
        let previous_bytes = self.allocation.as_ref().map_or(0, |old| old.buffer.size());
        info!(
            "Shared index buffer capacity_quads={capacity} format={format:?} bytes={} allocations={} previous_bytes={previous_bytes}",
            buffer.size(),
            self.allocations,
        );
        // Dropping the old handle lets wgpu retain it for in-flight commands.
        self.allocation = Some(Allocation {
            buffer,
            format,
            capacity,
            bytes: contents.len(),
        });
    }
}

pub(super) fn prepare(
    mut indices: ResMut<SharedIndexBuffer>,
    #[cfg(feature = "static-cloud")] statics: Option<Res<super::static_cloud::Clouds>>,
    draws: Query<&BillboardBuffers>,
    candidates: Option<Res<super::visibility::Candidates>>,
    device: Res<RenderDevice>,
) {
    let current = indices.allocation.as_ref().map_or(0, |a| a.capacity);
    let mut required = current;
    let buffers = draws.iter();
    let buffers = buffers.chain(candidates.iter().flat_map(|all| all.buffers()));
    let sizes = buffers.map(|b| b.points.point_count());
    #[cfg(feature = "static-cloud")]
    let sizes = sizes.chain(
        statics
            .iter()
            .flat_map(|s| s.ready.values().map(|c| c.points.point_count())),
    );
    for points in sizes {
        if points <= required as usize {
            continue;
        }
        let limit = device.limits().max_buffer_size;
        if let Some(capacity) = capacity_for(points, limit) {
            required = capacity;
        } else {
            error_once!(
                "Skipping voxel draw with {points} quads outside the index range or device limit ({limit} bytes)"
            );
        }
    }
    if required > current {
        indices.grow(&device, required);
    }
}

// Report the last prepared device allocation once, independently of cache
// eviction. A headless app without a renderer reports only its point buffers.
pub(super) fn report(indices: Res<SharedIndexBuffer>, mut main: ResMut<MainWorld>) {
    if indices.is_changed() {
        let mut cache = main.resource_mut::<VoxelGeometryCache>();
        let allocation = indices.allocation.as_ref();
        cache.shared_index_buffer_capacity = allocation.map_or(0, |a| a.capacity as usize);
        cache.shared_index_buffer_bytes = allocation.map_or(0, |a| a.bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_preserve_the_first_and_last_quad_at_the_width_boundary() {
        for n in [1, 16_383, 16_384, 16_385] {
            let capacity = capacity_for(n, u64::MAX).unwrap();
            let indices = quad_indices(capacity);
            let (expected_capacity, format) = if n <= 16_384 {
                (16_384, IndexFormat::Uint16)
            } else {
                (32_768, IndexFormat::Uint32)
            };
            assert_eq!(capacity, expected_capacity);
            assert_eq!(IndexFormat::from(&indices), format);
            let count = index_count(u32::try_from(n).unwrap()).unwrap() as usize;
            assert_eq!(count, 6 * n);
            assert_eq!(
                indices.iter().take(6).collect::<Vec<_>>(),
                [0, 1, 2, 2, 1, 3]
            );
            let base = 4 * (n - 1);
            assert_eq!(
                indices.iter().skip(count - 6).take(6).collect::<Vec<_>>(),
                [base, base + 1, base + 2, base + 2, base + 1, base + 3]
            );
        }
    }

    #[test]
    fn reject_empty_or_unrepresentable_ranges_before_building_indices() {
        assert_eq!(capacity_for(0, u64::MAX), None);
        assert_eq!(capacity_for(usize::MAX, u64::MAX), None);
        assert_eq!(index_count(u32::MAX / 6 + 1), None);
        assert_eq!(index_count((1 << 30) + 1), None);
        assert_eq!(capacity_for(16_384, 196_607), None);
        assert_eq!(capacity_for(16_384, 196_608), Some(16_384));
        assert_eq!(capacity_for(16_385, 16_385 * 24 - 1), None);
        assert_eq!(capacity_for(16_385, 16_385 * 24), Some(16_385));
        assert_eq!(capacity_for(16_385, 32_768 * 24), Some(32_768));
    }
}
