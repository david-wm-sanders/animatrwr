//! CPU index for the stored control. A composition tile references only
//! overlapping instances. Each reference addresses a rectangle of 8 px
//! tiles in the shared winner buffer, independent of the insertion order.
use super::*;

const SAMPLES: u64 = 8 * 8 * 4;
const TILE_BYTES: u64 = SAMPLES * 8;

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct Region {
    rank: u32,
    base: u32,
    first: UVec2,
    end: UVec2,
}

pub(super) struct Directory {
    size: UVec2,
    grid: UVec2,
    bins: Vec<Vec<Region>>,
    rows: Vec<Region>,
    tiles: u32,
}

impl Directory {
    pub(super) fn new(size: UVec2) -> Self {
        let grid = size.map(|n| n.div_ceil(16));
        Self {
            size,
            grid,
            bins: vec![vec![]; grid.element_product() as usize],
            rows: Vec::new(),
            tiles: 0,
        }
    }

    // Input bounds are viewport-local. Round out once to retain the four
    // possible child tiles, even when the contour crosses a parent edge.
    pub(super) fn add(&mut self, rank: u32, bounds: URect) {
        let first = bounds.min / 8;
        let end = bounds.max.map(|n| n.div_ceil(8));
        let region = Region {
            rank,
            base: self.tiles,
            first,
            end,
        };
        self.tiles = self
            .tiles
            .checked_add((end - first).element_product())
            .unwrap();
        self.rows.push(region);
        for y in first.y / 2..end.y.div_ceil(2) {
            for x in first.x / 2..end.x.div_ceil(2) {
                self.bins[(y * self.grid.x + x) as usize].push(region);
            }
        }
    }

    // First two words are the first mesh rank and the tile row stride.
    // The final sentinel lets even an empty tile consume a half-open range.
    pub(super) fn flatten(&self) -> (Vec<u32>, Vec<Region>) {
        let mut offsets = vec![count(self.rows.len()), self.grid.x];
        let mut refs = Vec::new();
        for bin in &self.bins {
            offsets.push(count(refs.len()));
            refs.extend_from_slice(bin);
        }
        offsets.push(count(refs.len()));
        (offsets, refs)
    }

    pub(super) fn upload(
        self,
        gpu: &RenderResources,
        account: &budget::Account,
        grant: &budget::Grant,
    ) -> Option<Pages> {
        let (offsets, mut references) = self.flatten();
        let active = references.len();
        if references.is_empty() {
            references.push(bytemuck::Zeroable::zeroed());
        }
        let bytes = (u64::from(self.tiles) * TILE_BYTES).max(8);
        let lease = grant.pages(
            &account.shared,
            &gpu.0.limits(),
            self.size,
            [
                size_of_val(offsets.as_slice()) as u64,
                size_of_val(references.as_slice()) as u64,
                bytes,
            ],
        )?;
        let upload = |contents| {
            gpu.0.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Stored cloud directory"),
                contents,
                usage: BufferUsages::STORAGE,
            })
        };
        let hits = gpu.0.create_buffer(&BufferDescriptor {
            label: Some("Shared independent winners"),
            size: bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(Pages {
            size: self.size,
            _lease: lease,
            offsets: upload(bytemuck::cast_slice(&offsets)),
            regions: upload(bytemuck::cast_slice(&references)),
            hits,
            rows: self.rows,
            active,
        })
    }
}

pub(super) struct Pages {
    size: UVec2,
    _lease: crate::render::surface::tests::admission::Lease,
    offsets: Buffer,
    regions: Buffer,
    hits: Buffer,
    rows: Vec<Region>,
    pub(super) active: usize,
}

impl Pages {
    pub(super) fn bounds(&self) -> Option<URect> {
        self.rows
            .iter()
            .map(|r| URect::from_corners(r.first * 8, r.end * 8))
            .reduce(|a, b| a.union(b))
    }

    pub(super) fn directory(&self) -> Directory {
        let mut dir = Directory::new(self.size);
        for r in &self.rows {
            dir.add(r.rank, URect::from_corners(r.first * 8, r.end * 8));
        }
        dir
    }

    // Stage 9.4F.1 keeps the full reference pages for the independent
    // oracle. Copy only covered tile rows, without a CPU readback.
    pub(super) fn gather(&self, encoder: &mut CommandEncoder, clouds: &[State]) {
        for row in &self.rows {
            let source = &clouds[row.rank as usize].runner.stream.saved;
            self.copy_row(encoder, row, source);
        }
    }

    pub(super) fn gather_actor(&self, encoder: &mut CommandEncoder, rank: usize, source: &Buffer) {
        let row = &self.rows[self.rows.len() - 1 - rank];
        assert_eq!(row.rank, count(rank));
        self.copy_row(encoder, row, source);
    }

    fn copy_row(&self, encoder: &mut CommandEncoder, row: &Region, source: &Buffer) {
        let width = row.end.x - row.first.x;
        for y in row.first.y..row.end.y {
            let src = y * self.size.x.div_ceil(8) + row.first.x;
            let dst = row.base + (y - row.first.y) * width;
            encoder.copy_buffer_to_buffer(
                source,
                u64::from(src) * TILE_BYTES,
                &self.hits,
                u64::from(dst) * TILE_BYTES,
                u64::from(width) * TILE_BYTES,
            );
        }
    }

    pub(super) fn bind(&self, device: &RenderDevice, layout: &Layout) -> Group {
        device.create_bind_group(
            "Stored surfaces",
            layout,
            &BindGroupEntries::sequential((
                self.offsets.as_entire_binding(),
                self.regions.as_entire_binding(),
                self.hits.as_entire_binding(),
            )),
        )
    }
}

#[test]
fn partial_edges_and_viewport_offsets() {
    let origin = UVec2::new(7, 19);
    let size = UVec2::new(35, 17);
    let mut dir = Directory::new(size);
    let rect = URect::new(22, 34, 42, 36);
    dir.add(1, URect::from_corners(rect.min - origin, rect.max - origin));
    dir.add(0, URect::new(0, 0, 8, 8));
    let (offsets, rows) = dir.flatten();
    assert_eq!(offsets, [2, 3, 0, 2, 3, 4, 5, 6, 7]);
    assert_eq!(rows[0].first, UVec2::ONE);
    assert_eq!(rows[0].end, UVec2::new(5, 3));
    assert_eq!(rows[1].base, 8);
    assert_eq!(rows[1].rank, 0);
    assert_eq!(dir.tiles, 9);
    assert_eq!(size_of::<Region>(), 24);
}

#[test]
fn empty_and_disjoint_tiles() {
    let mut dir = Directory::new(UVec2::new(48, 16));
    assert_eq!(dir.flatten().0, [0, 3, 0, 0, 0, 0]);
    dir.add(0, URect::new(0, 0, 16, 16));
    dir.add(1, URect::new(32, 0, 48, 16));
    assert_eq!(dir.flatten().0, [2, 3, 0, 1, 1, 2]);
}
