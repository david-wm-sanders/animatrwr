//! Independent actor surfaces for one whole-actor page. The caller
//! supplies projected records in actor order and conservative bounds.
//! Keep the directory and winners alive until all consumers have resolved.
pub(crate) mod live;
pub(crate) mod producer;
mod tests;

use super::*;
use bevy::math::URect;

const ATLAS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/shaders/raster/atlas.wesl"
));
const DISTRIBUTE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/shaders/raster/distribute.wesl"
));

pub(crate) struct Request {
    pub(crate) actor: u32,
    pub(crate) points: u32,
    // Clipped, half-open, including both layers. Omit culled actors.
    pub(crate) pixels: URect,
}

impl Request {
    // Count whole allocated tiles even where only a sliver of the
    // clipped, padded rectangle crosses the first or last tile.
    pub(crate) fn tile_span(&self) -> UVec2 {
        self.pixels.max.map(|n| n.div_ceil(SIDE)) - self.pixels.min / SIDE
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Classic,
    Main,
    Standard,
    Enhanced,
    StandardReject,
    EnhancedReject,
    StandardCompact,
    EnhancedCompact,
}

impl Style {
    pub(crate) fn filtered(self) -> bool {
        !matches!(self, Self::Classic | Self::Main)
    }

    fn reject_empty(self) -> bool {
        matches!(self, Self::StandardReject | Self::EnhancedReject)
    }

    fn compact(self) -> bool {
        matches!(self, Self::StandardCompact | Self::EnhancedCompact)
    }

    fn glow(self) -> bool {
        matches!(
            self,
            Self::Enhanced | Self::EnhancedReject | Self::EnhancedCompact
        )
    }

    pub(crate) fn layers(self) -> u32 {
        if self == Self::Classic { 2 } else { 1 }
    }
}

// The global bin grid can be finer than the 8 px surface directory.
// Only the packed Standard trial opts in. The scan reads buffer lengths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterTiles {
    Eight,
    Reject,
    AuditReject,
    Four,
    FourShort,
    Local,
    Reuse,
    ByWidth,
    ByLength,
}

impl RasterTiles {
    // Local trials differ only at shading. All upstream buffers,
    // occupancy tests and reference counts retain the 8 px layout.
    pub(crate) fn bins(self) -> Self {
        match self {
            Self::Reject
            | Self::AuditReject
            | Self::Local
            | Self::Reuse
            | Self::ByWidth
            | Self::ByLength => Self::Eight,
            other => other,
        }
    }

    fn entry(self) -> &'static str {
        match self {
            Self::Eight | Self::Reject | Self::AuditReject => "shade_candidates",
            Self::Four | Self::FourShort => "shade_quadrant",
            Self::Local | Self::Reuse | Self::ByWidth | Self::ByLength => "shade_local",
        }
    }

    fn flags(self, flags: &str) -> String {
        let extra = match self {
            Self::Eight => "",
            Self::Reject => ",DEPTH_REJECT",
            Self::AuditReject => ",DEPTH_REJECT,AUDIT_REJECT",
            Self::Four => ",FOUR_PX",
            Self::FourShort => ",FOUR_PX,SHORT_GROUP",
            Self::Local => ",LOCAL_TILE",
            Self::Reuse => ",LOCAL_TILE,REUSE",
            Self::ByWidth => ",LOCAL_TILE,BY_WIDTH",
            Self::ByLength => ",LOCAL_TILE,BY_LENGTH",
        };
        format!("{flags}{extra}")
    }
}

struct Layout {
    raster: RasterTiles,
    style: Style,
    size: UVec2,
    regions: Vec<Region>,
    buffers: [u64; 6],
    winners: u64,
    bins: UVec3,
    shade: UVec3,
}

impl Layout {
    // Keep the surface directory at 8 px. Only the count, scan and
    // scatter buffers are indexed on the finer grid.
    fn subdivide(&mut self, raster: RasterTiles, ids: u32, limit: u32, binding: u64) {
        assert_eq!(self.raster, RasterTiles::Eight);
        assert_ne!(raster.bins(), RasterTiles::Eight);
        let [records, cursors, ..] = self.buffers;
        // Each 4-byte parent cursor becomes four child cursors.
        let tiles = u32::try_from(cursors).unwrap();
        assert!(self.shade.truncate().max_element() <= limit / 2);
        assert!(tiles.div_ceil(BLOCK) <= limit);
        self.buffers = budget(
            tiles,
            u32::try_from(records / RECORD).unwrap(),
            ids,
            binding,
        )
        .expect("4 px bin allocation exceeds binding limit");
        self.raster = raster;
    }

    fn new(size: UVec2, requests: &[Request], ids: u32, limits: &Limits) -> Result<Self, Stop> {
        Self::for_style(size, requests, ids, limits, Style::Classic)
    }

    fn for_style(
        size: UVec2,
        requests: &[Request],
        ids: u32,
        limits: &Limits,
        style: Style,
    ) -> Result<Self, Stop> {
        let layers = style.layers();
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
        let mut blocks = 0u32;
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
            let span = request.tile_span();
            let end = end_rank(ranks, request.points, layers).ok_or(Stop::Overflow)?;
            if end > layers * PAGE_POINTS {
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
            if style.compact() {
                // At most one entry per 2 x 2 tiles (round each axis up).
                // The indirect dispatch consumes the entire list along X.
                blocks += span.x.div_ceil(2) * span.y.div_ceil(2);
                if blocks > limits.groups {
                    return Err(Stop::Dispatch);
                }
            }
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
            raster: RasterTiles::Eight,
            style,
            size,
            regions,
            buffers,
            winners,
            bins,
            shade,
        })
    }
}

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

fn count_rounds(request: Option<&str>, features: wgpu::Features) -> u32 {
    let rounds = match request {
        None | Some("direct") => 0,
        Some("first") => 1,
        Some("2" | "2+scatter") => 2,
        Some("3") => 3,
        Some("4") => 4,
        Some(other) => panic!("unknown RWR_WAVE_COUNT {other}"),
    };
    if features.contains(wgpu::Features::SUBGROUP) {
        rounds
    } else {
        0
    }
}

fn count_flags(rounds: u32, style: Style) -> String {
    let layers = if style == Style::Classic {
        ""
    } else {
        ",MAIN_ONLY"
    };
    format!("GROUPED_COUNT,ROUNDS_{rounds}{layers}")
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

// One live page only. Reserve every ID for the worst legal footprint,
// even when this particular pose uses far fewer. Recheck before every
// upload. A larger fixture needs a separate multi-page lifetime model.
pub(crate) fn single_page_bytes(
    size: UVec2,
    requests: &[Request],
    source: u64,
    poses: u64,
    ceiling: u64,
) -> Result<(u64, u64), Stop> {
    let limits = Limits {
        binding: 128 * MIB,
        groups: 65_535,
        dimension: 8192,
    };
    let points = requests
        .iter()
        .try_fold(0u32, |n, r| n.checked_add(r.points).ok_or(Stop::Overflow))?;
    if points > PAGE_POINTS {
        return Err(Stop::Budget);
    }
    let layout = Layout::new(size, requests, points * 2 * 4, &limits)?;
    let actors = u64::try_from(requests.len()).map_err(|_| Stop::Overflow)?;
    let jobs = actors * 16;
    let draws = actors * size_of::<Draw>() as u64;
    let directory = actors * size_of::<Region>() as u64;
    let view = u64::from(size.element_product()) * 16;
    let centres = u64::from(points) * 16;
    let params = size_of::<Draw>() as u64;
    // Live sources and changing pose, job, directory and projection uploads
    // must fit the existing 32 MiB transfer allowance without extra staging.
    let upload = [source, poses, jobs, draws, directory, params]
        .into_iter()
        .try_fold(0u64, |n, bytes| n.checked_add(bytes).ok_or(Stop::Overflow))?;
    if upload > 32 * MIB {
        return Err(Stop::Budget);
    }
    let total = layout
        .buffers
        .into_iter()
        .chain([upload, centres, view, view, layout.winners, 64 * MIB])
        .try_fold(0u64, |n, bytes| n.checked_add(bytes).ok_or(Stop::Overflow))?;
    if total > ceiling {
        return Err(Stop::Budget);
    }
    Ok((layout.winners / TILE_BYTES, total))
}
