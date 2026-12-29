//! Limit packed composition to workgroups intersecting the blend scissor.
//! Keep the full viewport stride so depth, tiles and the final blend agree.
use super::*;
use visibility::footprint;
pub(super) use visibility::groups;

pub(super) struct Dispatch {
    pub origin: Buffer,
    pub groups: UVec2,
    pub pixels: URect,
}

impl Dispatch {
    // Full coverage, unknown bounds and dense retries keep the original
    // full dispatch. The final blend must only sample freshly written pixels.
    pub fn new(device: &RenderDevice, layout: &Layout, rect: URect) -> Option<Self> {
        let pixels = footprint(layout.size, rect)?;
        let origin = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("surface dispatch origin"),
            contents: bytemuck::bytes_of(&pixels.min.to_array()),
            usage: BufferUsages::UNIFORM,
        });
        Some(Self {
            origin,
            groups: groups(pixels.size()),
            pixels,
        })
    }

    // Readback only. The real blend is scissored and needs no clear.
    // Keep all GPU-written samples, including the rounded border, so any
    // disagreement with the full dispatch remains visible to verification.
    pub fn materialise(&self, size: UVec2, bytes: &mut [u8]) {
        let stride = 4 * 8;
        let row_bytes = size.x as usize * stride;
        assert_eq!(bytes.len(), row_bytes * size.y as usize);
        for (y, row) in bytes.chunks_exact_mut(row_bytes).enumerate() {
            if (self.pixels.min.y as usize..self.pixels.max.y as usize).contains(&y) {
                row[..self.pixels.min.x as usize * stride].fill(0);
                row[self.pixels.max.x as usize * stride..].fill(0);
            } else {
                row.fill(0);
            }
        }
    }
}
