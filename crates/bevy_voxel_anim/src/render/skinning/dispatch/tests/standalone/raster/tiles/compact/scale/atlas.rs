//! Independent Classic surfaces for one whole-actor page. The caller
//! supplies projected records in actor order and conservative bounds.
//! Keep the directory and winners alive until all consumers have resolved.
mod tests;

use super::*;
use bevy::math::URect;

const ATLAS: &str = include_str!("atlas.wesl");

struct Request {
    actor: u32,
    points: u32,
    // Clipped, half-open, including both layers. Omit culled actors.
    pixels: URect,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Region {
    origin: UVec2,
    extent: UVec2,
    base: u32,
    first: u32,
    count: u32,
    actor: u32,
}

struct Layout {
    size: UVec2,
    regions: Vec<Region>,
    buffers: [u64; 6],
    winners: u64,
    bins: UVec3,
    shade: UVec3,
}

impl Layout {
    fn new(size: UVec2, requests: &[Request], ids: u32, limits: &Limits) -> Result<Self, Stop> {
        let actors = u32::try_from(requests.len()).map_err(|_| Stop::Overflow)?;
        let samples = u64::from(size.x) * u64::from(size.y);
        if size.min_element() == 0
            || size.max_element() > limits.dimension
            || size.max_element() > u32::MAX / 256
            || samples > u64::from(u32::MAX) / SAMPLES
        {
            return Err(Stop::View);
        }
        if actors == 0 || actors > limits.groups / 4 {
            return Err(Stop::Dispatch);
        }
        if samples * 16 > limits.binding
            || u64::from(actors) * size_of::<Region>() as u64 > limits.binding
        {
            return Err(Stop::Binding);
        }
        let mut regions = Vec::with_capacity(requests.len());
        let mut ranks = 0;
        let mut tiles = 0u32;
        let mut widest = 0;
        let mut extent = UVec2::ZERO;
        let mut seen = std::collections::HashSet::new();
        for request in requests {
            let rect = request.pixels;
            if rect.min.cmpge(rect.max).any()
                || rect.max.cmpgt(size).any()
                || request.points == 0
                || !seen.insert(request.actor)
            {
                return Err(Stop::View);
            }
            let origin = rect.min / SIDE;
            let span = rect.max.map(|n| n.div_ceil(SIDE)) - origin;
            let end = end_rank(ranks, request.points, 2).ok_or(Stop::Overflow)?;
            if end > 2 * PAGE_POINTS {
                return Err(Stop::Budget);
            }
            regions.push(Region {
                origin,
                extent: span,
                base: tiles,
                first: ranks,
                count: request.points,
                actor: request.actor,
            });
            tiles = tiles
                .checked_add(span.x.checked_mul(span.y).ok_or(Stop::Overflow)?)
                .ok_or(Stop::Overflow)?;
            extent = extent.max(span);
            widest = widest.max(end - ranks);
            ranks = end;
        }
        let bins = UVec3::new(widest.div_ceil(THREADS), actors, 1);
        let shade = extent.extend(actors * 4);
        if bins.max_element() > limits.groups
            || shade.max_element() > limits.groups
            || tiles.div_ceil(BLOCK) > limits.groups
        {
            return Err(Stop::Dispatch);
        }
        let buffers = budget(tiles, ranks, ids, limits.binding).ok_or(Stop::Binding)?;
        let winners = u64::from(tiles) * TILE_BYTES;
        if winners > limits.binding || winners / 8 > u64::from(u32::MAX) {
            return Err(Stop::Binding);
        }
        Ok(Self {
            size,
            regions,
            buffers,
            winners,
            bins,
            shade,
        })
    }
}

struct Kernels {
    count: ComputePipeline,
    scatter: ComputePipeline,
    shade: ComputePipeline,
    scan: [ComputePipeline; 3],
}

impl Kernels {
    fn new(gpu: &RenderResources) -> Self {
        Self {
            count: kernel(gpu, ATLAS, "count_actor_tiles", None),
            scatter: kernel(gpu, ATLAS, "fill_actor_tiles", None),
            shade: kernel(gpu, ATLAS, "shade_actor_tiles", None),
            scan: [SCAN, TOTALS, OFFSETS].map(|i| kernel(gpu, SOURCE, ENTRIES[i], None)),
        }
    }
}

// Projection and depth belong to the caller. The page owns its compact
// output and status separately from the transient scan bindings.
struct Page {
    layout: Layout,
    winners: Buffer,
    directory: Buffer,
    status: Buffer,
    cursors: Buffer,
    groups: [BindGroup; 6],
}

impl Page {
    fn prepare(
        renderer: &Rasteriser,
        kernels: &Kernels,
        layout: Layout,
        records: &Buffer,
        depth: &Buffer,
    ) -> Result<Self, Stop> {
        let gpu = &renderer.gpu;
        let [
            rank_bytes,
            cursor_bytes,
            header_bytes,
            sum_bytes,
            status_bytes,
            id_bytes,
        ] = layout.buffers;
        if records.size() != rank_bytes
            || depth.size() != u64::from(layout.size.element_product()) * 16
        {
            return Err(Stop::Binding);
        }
        let allocate = |size| {
            gpu.0.create_buffer(&BufferDescriptor {
                label: None,
                size,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            })
        };
        let cursors = allocate(cursor_bytes);
        let headers = allocate(header_bytes);
        let sums = allocate(sum_bytes);
        let status = allocate(status_bytes);
        let ids = allocate(id_bytes);
        let winners = allocate(layout.winners);
        let directory = renderer.storage(bytemuck::cast_slice(&layout.regions));
        let view = Draw {
            size: layout.size,
            samples: 4,
            ..<Draw as bytemuck::Zeroable>::zeroed()
        }
        .uniform(&gpu.0);
        let bins = [
            (3, records),
            (4, &cursors),
            (5, &headers),
            (7, &status),
            (8, &ids),
            (16, &directory),
        ];
        let groups = [
            bind(gpu, &kernels.count, &bins),
            bind(
                gpu,
                &kernels.scan[0],
                &[(4, &cursors), (5, &headers), (6, &sums), (7, &status)],
            ),
            bind(
                gpu,
                &kernels.scan[1],
                &[(6, &sums), (7, &status), (8, &ids)],
            ),
            bind(
                gpu,
                &kernels.scan[2],
                &[(5, &headers), (6, &sums), (11, &status)],
            ),
            bind(gpu, &kernels.scatter, &bins),
            bind(
                gpu,
                &kernels.shade,
                &[
                    (0, &view),
                    (3, records),
                    (5, &headers),
                    (8, &ids),
                    (9, &winners),
                    (11, &status),
                    (16, &directory),
                    (17, depth),
                ],
            ),
        ];
        Ok(Self {
            layout,
            winners,
            directory,
            status,
            cursors,
            groups,
        })
    }

    fn encode(&self, e: &mut wgpu::CommandEncoder, k: &Kernels) {
        e.clear_buffer(&self.cursors, 0, None);
        e.clear_buffer(&self.status, 0, None);
        let blocks = UVec3::new(
            (self.cursors.size() / 4)
                .div_ceil(u64::from(BLOCK))
                .try_into()
                .unwrap(),
            1,
            1,
        );
        let [count, local, sums, offsets, scatter, shade] = &self.groups;
        dispatch(e, &k.count, count, self.layout.bins);
        dispatch(e, &k.scan[0], local, blocks);
        dispatch(e, &k.scan[1], sums, UVec3::ONE);
        dispatch(e, &k.scan[2], offsets, blocks);
        dispatch(e, &k.scatter, scatter, self.layout.bins);
        dispatch(e, &k.shade, shade, self.layout.shade);
    }
}
