//! Independent actor surfaces for one whole-actor page. The caller
//! supplies projected records in actor order and conservative bounds.
//! Keep the directory and winners alive until all consumers have resolved.
pub(crate) mod live;
pub(crate) mod producer;
mod tests;

use super::*;
pub(crate) use crate::render::test_support::scale::atlas::{
    RasterTiles, Request, Style, single_page_bytes,
};
use crate::render::test_support::scale::{
    Limits, MIB, PAGE_POINTS, TILE_BYTES,
    atlas::{Layout, Region, bin_sizes},
    shaders::{ATLAS, DISTRIBUTE, count_flags, count_rounds},
};
use bevy::math::URect;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Traversal {
    Sample,
    Pixel,
    Split,
    Packed,
}

fn wave_audit() -> bool {
    std::env::var_os("RWR_WAVE_AUDIT").is_some()
}

fn grouped_counter(gpu: &RenderResources, style: Style, rounds: u32) -> ComputePipeline {
    let flags = count_flags(rounds, style);
    kernel(gpu, ATLAS, "bin_grouped_tiles", Some(&flags))
}

fn grouped_scatter(gpu: &RenderResources, style: Style) -> ComputePipeline {
    let flags = format!("{},GROUPED_SCATTER", count_flags(2, style));
    kernel(gpu, ATLAS, "bin_grouped_tiles", Some(&flags))
}

fn counter_inputs<'a>(
    records: &'a Buffer,
    cursors: &'a Buffer,
    status: &'a Buffer,
    directory: &'a Buffer,
) -> [(u32, &'a Buffer); 4] {
    [(3, records), (4, cursors), (7, status), (16, directory)]
}

fn wave_bytes(records: u64) -> u64 {
    records / RECORD * 8
}

pub(crate) struct Kernels {
    trace_waves: bool,
    count_rounds: u32,
    traversal: Traversal,
    pixels: ComputePipeline,
    split: ComputePipeline,
    packed: Option<ComputePipeline>,
    count: ComputePipeline,
    scatter: ComputePipeline,
    shade: ComputePipeline,
    scan: [ComputePipeline; 3],
}

impl Kernels {
    pub(crate) fn new(gpu: &RenderResources) -> Self {
        Self::for_style(gpu, Style::Classic)
    }

    fn for_style(gpu: &RenderResources, style: Style) -> Self {
        let trace_waves = wave_audit();
        let request = std::env::var("RWR_WAVE_COUNT").ok();
        let count_rounds = count_rounds(request.as_deref(), gpu.0.features());
        let scatter = count_rounds == 2 && request.as_deref() == Some("2+scatter");
        if let Some(mode) = request {
            eprintln!(
                "wave_count,{}",
                if count_rounds == 0 { "direct" } else { &mode }
            );
        }
        assert!(
            count_rounds == 0 || !trace_waves,
            "audit the direct control separately"
        );
        if trace_waves {
            assert!(
                std::env::var_os("RWR_TIER_PILOT").is_some()
                    && std::env::var_os("RWR_SAMPLE_WORK").is_some(),
                "wave instrumentation is only available for sample-work pilots"
            );
            assert!(gpu.0.features().contains(wgpu::Features::SUBGROUP));
        }
        let bins = match (style == Style::Classic, trace_waves) {
            (true, false) => None,
            (false, false) => Some("MAIN_ONLY"),
            (true, true) => Some("WAVE_AUDIT"),
            (false, true) => Some("MAIN_ONLY,WAVE_AUDIT"),
        };
        // Reading back a workgroup winner needs atomicLoad as well as
        // atomicMax. Storage min/max support alone is insufficient.
        let features = wgpu::Features::SHADER_INT64 | wgpu::Features::SHADER_INT64_ATOMIC_ALL_OPS;
        let packed = gpu.0.features().contains(features) && gpu.3.features().contains(features);
        Self {
            trace_waves,
            count_rounds,
            split: kernel(gpu, DISTRIBUTE, "shade_candidates", None),
            packed: packed.then(|| kernel(gpu, DISTRIBUTE, "shade_candidates", Some("PACKED"))),
            traversal: Traversal::Sample,
            pixels: kernel(gpu, ATLAS, "shade_actor_pixels", None),
            count: if count_rounds == 0 {
                kernel(gpu, ATLAS, "count_actor_tiles", bins)
            } else {
                grouped_counter(gpu, style, count_rounds)
            },
            scatter: if scatter {
                grouped_scatter(gpu, style)
            } else {
                kernel(gpu, ATLAS, "fill_actor_tiles", bins)
            },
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
    headers: Buffer,
    sums: Buffer,
    ids: Buffer,
    groups: [BindGroup; 8],
    wave_tags: Option<Buffer>,
    packed: Option<BindGroup>,
    // Retain the same inputs for the alternative packed shading pipeline.
    view: Buffer,
    depth: Buffer,
    local_offsets: bool,
    ordering: Option<live::ordering::OrderingPass>,
    rejection_stats: Option<Buffer>,
}

impl Page {
    fn view(gpu: &RenderResources, size: UVec2) -> Buffer {
        Draw {
            size,
            samples: 4,
            ..<Draw as bytemuck::Zeroable>::zeroed()
        }
        .uniform(&gpu.0)
    }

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
        // A short final page uses only the live prefix. The directory bounds every rank.
        if records.size() < rank_bytes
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
        let [cursors, headers, sums] = [cursor_bytes, header_bytes, sum_bytes].map(allocate);
        let status = allocate(status_bytes);
        let ids = allocate(id_bytes);
        let winners = allocate(layout.winners);
        let directory = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&layout.regions),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        });
        let view = Self::view(gpu, layout.size);
        let wave_tags = kernels
            .trace_waves
            .then(|| allocate(wave_bytes(rank_bytes)));
        // Only the direct path shares its bindings with scatter. The grouped
        // counter never touches post-scan headers or IDs.
        let counters = counter_inputs(records, &cursors, &status, &directory);
        let mut bins = counters.to_vec();
        bins.extend([(5, &headers), (8, &ids)]);
        if let Some(tags) = &wave_tags {
            bins.push((18, tags));
        }
        let surfaces = &[
            (0, &view),
            (3, records),
            (5, &headers),
            (8, &ids),
            (9, &winners),
            (11, &status),
            (16, &directory),
            (17, depth),
        ];
        let count_bins = if kernels.count_rounds != 0 {
            &counters[..]
        } else {
            &bins
        };
        let groups = [
            bind(gpu, &kernels.count, count_bins),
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
            bind(gpu, &kernels.shade, surfaces),
            bind(gpu, &kernels.pixels, surfaces),
            bind(gpu, &kernels.split, surfaces),
        ];
        Ok(Self {
            view: view.clone(),
            depth: depth.clone(),
            local_offsets: false,
            ordering: None,
            rejection_stats: None,
            packed: kernels
                .packed
                .as_ref()
                .map(|pipeline| bind(gpu, pipeline, surfaces)),
            layout,
            winners,
            directory,
            status,
            cursors,
            headers,
            sums,
            ids,
            wave_tags,
            groups,
        })
    }

    // Untimed readback only. Normalise both representations for the CPU
    // scatter oracle, projected-header hashes and final reference count.
    fn absolute_headers(&self, gpu: &RenderResources) -> Vec<u32> {
        let mut headers = words(gpu, &self.headers);
        if self.local_offsets {
            let bases = words(gpu, &self.sums);
            for (tile, pair) in headers.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                pair[0] = pair[0].checked_add(bases[tile / BLOCK as usize]).unwrap();
            }
        }
        headers
    }

    fn encode(&self, e: &mut wgpu::CommandEncoder, k: &Kernels) {
        self.encode_timed(e, k, &mut |_| {}, |_| {});
    }

    fn encode_timed(
        &self,
        e: &mut wgpu::CommandEncoder,
        k: &Kernels,
        stamp: &mut impl FnMut(&mut wgpu::CommandEncoder),
        mut bin: impl FnMut(&mut wgpu::CommandEncoder),
    ) {
        self.reset_bins(e);
        bin(e);
        self.count(e, k);
        self.scan_and_shade(e, k, stamp, bin);
    }

    fn reset_bins(&self, e: &mut wgpu::CommandEncoder) {
        if let Some(tags) = &self.wave_tags {
            e.clear_buffer(tags, 0, None);
        }
        e.clear_buffer(&self.cursors, 0, None);
        e.clear_buffer(&self.status, 0, None);
    }

    fn count(&self, e: &mut wgpu::CommandEncoder, k: &Kernels) {
        dispatch(e, &k.count, &self.groups[0], self.layout.bins);
    }

    fn scan_and_shade(
        &self,
        e: &mut wgpu::CommandEncoder,
        k: &Kernels,
        stamp: &mut impl FnMut(&mut wgpu::CommandEncoder),
        mut bin: impl FnMut(&mut wgpu::CommandEncoder),
    ) {
        let blocks = UVec3::new(
            (self.cursors.size() / 4)
                .div_ceil(u64::from(BLOCK))
                .try_into()
                .unwrap(),
            1,
            1,
        );
        let [_, local, sums, offsets, scatter, shade, pixels, split] = &self.groups;
        bin(e);
        dispatch(e, &k.scan[0], local, blocks);
        bin(e);
        dispatch(e, &k.scan[1], sums, UVec3::ONE);
        bin(e);
        // Keep both timestamps in the diagnostic replay, even when no
        // dispatch separates them. Only packed shading is rebound for 4E.
        if self.local_offsets {
            assert!(matches!(k.traversal, Traversal::Packed));
        } else {
            dispatch(e, &k.scan[2], offsets, blocks);
        }
        bin(e);
        dispatch(e, &k.scatter, scatter, self.layout.bins);
        bin(e);
        stamp(e);
        if let Some(pass) = &self.ordering {
            pass.encode(e, self);
        }
        bin(e);
        let groups = self.layout.shade;
        let mut tile_groups = groups.truncate().extend(groups.z / 4);
        if self.layout.raster != RasterTiles::Eight {
            assert!(matches!(k.traversal, Traversal::Packed));
            tile_groups.x *= 2;
            tile_groups.y *= 2;
        }
        let (pipeline, bindings, count) = match k.traversal {
            Traversal::Sample => (&k.shade, shade, groups),
            Traversal::Pixel => (&k.pixels, pixels, tile_groups),
            Traversal::Split => (&k.split, split, tile_groups),
            Traversal::Packed => (
                k.packed
                    .as_ref()
                    .expect("workgroup 64-bit atomics unavailable"),
                self.packed.as_ref().unwrap(),
                tile_groups,
            ),
        };
        if let Some(stats) = &self.rejection_stats {
            e.clear_buffer(stats, 0, None);
        }
        dispatch(e, pipeline, bindings, count);
    }
}

// Only these buffers survive a page. A failed bin allocation must never
// yield a partially usable directory, even if earlier pages succeeded.
pub(crate) struct Saved {
    pub(crate) directory: Buffer,
    pub(crate) winners: Buffer,
    slots: Vec<u32>,
}

impl Saved {
    pub(crate) fn row(&self, actor: u32) -> Option<u32> {
        self.slots
            .iter()
            .position(|&s| s == actor)
            .map(|i| u32::try_from(i).unwrap())
    }
}

impl Kernels {
    // Synchronous admission is for verification only, outside timed work.
    pub(crate) fn store(
        &self,
        renderer: &Rasteriser,
        size: UVec2,
        requests: &[Request],
        records: &Buffer,
        depth: &Buffer,
        ids: u32,
    ) -> Result<Saved, u32> {
        let gpu = &renderer.gpu;
        let l = gpu.0.limits();
        let limits = Limits {
            binding: l.max_storage_buffer_binding_size.min(l.max_buffer_size),
            groups: l.max_compute_workgroups_per_dimension,
            dimension: l.max_texture_dimension_2d,
        };
        let layout = Layout::new(size, requests, ids, &limits).unwrap();
        let page = Page::prepare(renderer, self, layout, records, depth).unwrap();
        let mut e = gpu.0.create_command_encoder(&default());
        page.encode(&mut e, self);
        gpu.1.submit([e.finish()]);
        let status = words(gpu, &page.status)[0];
        if status != 0 {
            return Err(status);
        }
        Ok(Saved {
            directory: page.directory,
            winners: page.winners,
            slots: page.layout.regions.iter().map(|r| r.actor).collect(),
        })
    }
}
