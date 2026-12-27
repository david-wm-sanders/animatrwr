//! 8B.4. One resident actor page. Reserve the largest verified layout
//! once and clear the entire cursor capacity before each padded scan.
mod blocks;
pub(super) mod contours;
pub(crate) mod ordering;
pub(crate) mod stream;
pub(crate) mod waves;
pub(crate) mod work;
use super::*;

const RESOLVE: &str = include_str!("live.wesl");

#[test]
fn screen_resolve_bindings() {
    let module = validate(RESOLVE, None).unwrap();
    assert_eq!(
        kernel_bindings(&module, "resolve_screen"),
        [0, 1, 2, 3, 4, 5, 6]
    );
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct PageLoad {
    pub(crate) points: u32,
    pub(crate) tiles: u32,
}

pub(crate) struct Plan {
    layout: Layout,
    pub(crate) visible: Option<PageLoad>,
}

impl Plan {
    pub(crate) fn actor_groups(&self) -> u32 {
        self.layout.bins.element_product()
    }

    // Pilot oracle. Sum actual allocation sizes independently of the predictor.
    pub(crate) fn visible_tiles(&self, visible: impl Fn(usize) -> bool) -> u32 {
        self.layout
            .regions
            .iter()
            .enumerate()
            .filter(|(slot, _)| visible(*slot))
            .map(|(_, r)| r.extent.element_product())
            .sum()
    }

    pub(crate) fn new(size: UVec2, requests: &[Request], limits: &wgpu::Limits) -> Self {
        Self::for_style(size, requests, limits, Style::Classic)
    }

    pub(crate) fn for_style(
        size: UVec2,
        requests: &[Request],
        limits: &wgpu::Limits,
        style: Style,
    ) -> Self {
        let points: u32 = requests.iter().map(|r| r.points).sum();
        assert!(points <= PAGE_POINTS);
        let limits = Limits {
            binding: limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
            groups: limits.max_compute_workgroups_per_dimension,
            dimension: limits.max_texture_dimension_2d,
        };
        // The scale fixture caps each footprint at one tile width per axis.
        Self {
            layout: Layout::for_style(size, requests, points * 4 * style.layers(), &limits, style)
                .unwrap(),
            visible: None,
        }
    }

    // Close-up cowboy fixtures may span several tiles per axis. Reserve
    // 8 x 8 references per candidate and bound that assumption in the oracle.
    pub(crate) fn reserve_close_up(&mut self, limits: &wgpu::Limits) {
        let ids = self.layout.buffers[5].checked_mul(16).unwrap();
        assert!(
            ids <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
        );
        self.layout.buffers[5] = ids;
    }

    // Four children per allocated surface tile. An existing reference
    // touches at most four children, including the close-up reservation.
    pub(crate) fn subdivide(&mut self, raster: RasterTiles, limits: &wgpu::Limits) {
        let layout = &mut self.layout;
        assert!(matches!(
            layout.style,
            Style::Standard | Style::StandardReject
        ));
        // Reserve four child IDs per parent ID (four bytes each).
        let child_ids = u32::try_from(layout.buffers[5]).unwrap();
        layout.subdivide(
            raster,
            child_ids,
            limits.max_compute_workgroups_per_dimension,
            limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size),
        );
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.layout.winners
    }
}

pub(crate) struct Live {
    page: Page,
    filter: Option<contours::Filter>,
    view: Buffer,
    kernels: Kernels,
    resolve: ComputePipeline,
    group: BindGroup,
    pub(crate) heads: Buffer,
    pub(crate) opaque_depth: Buffer,
    pub(crate) links: Buffer,
    pub(crate) output: Buffer,
}

fn append_links(layout: &Layout, heads: &mut [u32], links: &mut Vec<[u32; 2]>) {
    let base = links.len();
    let stride = layout.size.x.div_ceil(SIDE);
    for row in &layout.regions {
        assert_eq!(base + row.base as usize, links.len());
        for y in 0..row.extent.y {
            for x in 0..row.extent.x {
                let slot = ((row.origin.y + y) * stride + row.origin.x + x) as usize;
                links.push([row.actor, heads[slot]]);
                heads[slot] = u32::try_from(links.len()).unwrap();
            }
        }
    }
}

impl Live {
    // F.3 freezes the post-scatter inputs without reading any winners.
    // Both offset conventions use the same original 8 px bin addresses.
    pub(crate) fn replay_inputs(&self) -> [&Buffer; 4] {
        let page = &self.page;
        assert_eq!(page.layout.raster, RasterTiles::Eight);
        assert_eq!(page.layout.regions.len(), 1);
        assert_eq!(page.layout.regions[0].origin, UVec2::ZERO);
        assert_eq!(page.layout.regions[0].extent, UVec2::splat(32));
        [
            &page.headers,
            &page.sums,
            &page.ids,
            &self.filter.as_ref().unwrap().paint,
        ]
    }

    pub(crate) fn relative_bins(&self) -> bool {
        self.page.local_offsets
    }

    pub(crate) fn raw_winners(&self) -> &Buffer {
        &self.page.winners
    }

    pub(crate) fn raster_flags(&self, flags: &str) -> String {
        self.page.layout.raster.flags(flags)
    }

    pub(crate) fn new(
        renderer: &Rasteriser,
        plan: Plan,
        points: &Buffer,
        jobs: &Buffer,
        records: &Buffer,
    ) -> Self {
        Self::allocate(renderer, plan, points, jobs, records, None)
    }

    fn allocate(
        renderer: &Rasteriser,
        plan: Plan,
        points: &Buffer,
        jobs: &Buffer,
        records: &Buffer,
        retained: Option<&Buffer>,
    ) -> Self {
        let gpu = &renderer.gpu;
        let size = plan.layout.size;
        let kernels = Kernels::for_style(gpu, plan.layout.style);
        let pixels = u64::from(size.element_product());
        let allocate = |size| {
            gpu.0.create_buffer(&BufferDescriptor {
                label: None,
                size,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            })
        };
        // The empty opaque view is zero-initialised by wgpu.
        let depth = allocate(pixels * 16);
        let page = Page::prepare(renderer, &kernels, plan.layout, records, &depth).unwrap();
        let filtered = page.layout.style.filtered();
        let resolve = kernel(
            gpu,
            RESOLVE,
            "resolve_screen",
            filtered.then_some("FILTERED"),
        );
        let heads = allocate(u64::from(size.map(|x| x.div_ceil(SIDE)).element_product()) * 4);
        let winners = retained.unwrap_or(&page.winners);
        let links = allocate(winners.size() / TILE_BYTES * 8);
        let output = allocate(pixels * 16);
        let view = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&[size.x, size.y, 0.6f32.to_bits(), 0.8f32.to_bits()]),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });
        let mut inputs = vec![
            (0, &view),
            (3, &heads),
            (4, &links),
            (5, winners),
            (6, &output),
        ];
        let filter = filtered.then(|| {
            assert!(retained.is_some());
            contours::Filter::new(
                gpu,
                &page,
                [&view, jobs, points, &depth, winners],
                std::env::var("RWR_CONTOUR_COMPARE").ok().as_deref(),
            )
        });
        if !filtered {
            inputs.extend([(1, jobs), (2, points)]);
        }
        let group = bind(gpu, &resolve, &inputs);
        Self {
            page,
            filter,
            view,
            kernels,
            resolve,
            group,
            heads,
            opaque_depth: depth,
            links,
            output,
        }
    }

    pub(crate) fn opacity(&self, gpu: &RenderResources, even_odd: [f32; 2]) {
        gpu.1
            .write_buffer(&self.view, 8, bytemuck::bytes_of(&even_odd));
    }

    pub(crate) fn filtered(&self) -> bool {
        self.filter.is_some()
    }

    pub(crate) fn select_traversal(&mut self, traversal: Traversal) {
        self.kernels.traversal = traversal;
    }

    pub(crate) fn update(
        &mut self,
        gpu: &RenderResources,
        plan: Plan,
        before_upload: impl FnOnce(),
    ) {
        let layout = plan.layout;
        assert!(layout.winners <= self.page.winners.size());
        assert_eq!(layout.size, self.page.layout.size);
        assert_eq!(layout.regions.len(), self.page.layout.regions.len());
        assert_eq!(layout.buffers[0], self.page.layout.buffers[0]);
        let mut heads = vec![0u32; usize::try_from(self.heads.size() / 4).unwrap()];
        let mut links = Vec::with_capacity(usize::try_from(layout.winners / TILE_BYTES).unwrap());
        append_links(&layout, &mut heads, &mut links);
        before_upload();
        gpu.1
            .write_buffer(&self.heads, 0, bytemuck::cast_slice(&heads));
        gpu.1
            .write_buffer(&self.links, 0, bytemuck::cast_slice(&links));
        gpu.1.write_buffer(
            &self.page.directory,
            0,
            bytemuck::cast_slice(&layout.regions),
        );
        self.page.layout = layout;
    }

    pub(crate) fn draw(
        &self,
        e: &mut wgpu::CommandEncoder,
        mut stamp: impl FnMut(&mut wgpu::CommandEncoder),
    ) {
        self.page.encode_timed(e, &self.kernels, &mut stamp, |_| {});
        stamp(e);
        self.resolve(e);
        stamp(e);
    }

    fn resolve(&self, e: &mut wgpu::CommandEncoder) {
        dispatch(
            e,
            &self.resolve,
            &self.group,
            self.page.layout.size.map(|n| n.div_ceil(SIDE)).extend(1),
        );
    }

    pub(crate) fn log_status(&self, e: &mut wgpu::CommandEncoder, log: &Buffer, index: u32) {
        e.copy_buffer_to_buffer(&self.page.status, 0, log, u64::from(index) * 4, 4);
    }

    pub(crate) fn validate(&self, gpu: &RenderResources) -> u32 {
        assert_eq!(words(gpu, &self.page.status), [0]);
        let headers = self.page.absolute_headers(gpu);
        let &[start, count] = headers.last_chunk::<2>().unwrap();
        let refs = start + count;
        assert!(refs > 0 && u64::from(refs) * 4 <= self.page.layout.buffers[5]);
        refs
    }
}
