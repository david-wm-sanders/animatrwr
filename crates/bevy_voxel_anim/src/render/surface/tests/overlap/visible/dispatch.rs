//! Limit packed composition to workgroups intersecting the blend scissor.
//! Keep the full viewport stride so depth, tiles and the final blend agree.
use super::*;

const GROUP: UVec2 = UVec2::splat(8);

pub(super) fn groups(size: UVec2) -> UVec2 {
    UVec2::new(size.x.div_ceil(GROUP.x), size.y.div_ceil(GROUP.y))
}

impl Layout {
    pub(super) fn bounds(&self) -> URect {
        // pack rejects empty layouts. An uncertain projection already
        // contributes a full-view rectangle in Route::try_layout.
        self.regions
            .iter()
            .map(|r| r.screen)
            .reduce(|a, b| a.union(b))
            .unwrap()
    }
}

fn footprint(size: UVec2, rect: URect) -> Option<URect> {
    if rect.is_empty() || rect.max.cmpgt(size).any() {
        return None;
    }
    let min = rect.min / GROUP * GROUP;
    let max = (groups(rect.max) * GROUP).min(size);
    (min != UVec2::ZERO || max != size).then(|| URect::from_corners(min, max))
}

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

#[test]
fn region_covers_partial_groups_and_clips_at_odd_view_edges() {
    let size = UVec2::new(513, 387);
    assert_eq!(
        footprint(size, URect::new(9, 17, 512, 385)),
        Some(URect::new(8, 16, 512, 387))
    );
    assert_eq!(
        footprint(size, URect::new(512, 386, 513, 387)),
        Some(URect::new(512, 384, 513, 387))
    );
    assert_eq!(footprint(size, URect::new(1, 1, 513, 387)), None);
    assert_eq!(footprint(size, URect::new(0, 0, 514, 1)), None);
    assert_eq!(footprint(size, URect::default()), None);
}
