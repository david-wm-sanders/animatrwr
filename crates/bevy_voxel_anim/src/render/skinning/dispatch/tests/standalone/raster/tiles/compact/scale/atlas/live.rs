//! 8B.4. One resident actor page. Reserve the largest verified layout
//! once and clear the entire cursor capacity before each padded scan.
pub(crate) mod stream;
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

pub(crate) struct Plan(Layout);

impl Plan {
    pub(crate) fn new(size: UVec2, requests: &[Request], limits: &wgpu::Limits) -> Self {
        let points: u32 = requests.iter().map(|r| r.points).sum();
        assert!(points <= PAGE_POINTS);
        let limits = Limits {
            binding: limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
            groups: limits.max_compute_workgroups_per_dimension,
            dimension: limits.max_texture_dimension_2d,
        };
        Self(Layout::new(size, requests, points * 8, &limits).unwrap())
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.0.winners
    }
}

pub(crate) struct Live {
    page: Page,
    kernels: Kernels,
    resolve: ComputePipeline,
    group: BindGroup,
    heads: Buffer,
    links: Buffer,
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
        let size = plan.0.size;
        let kernels = Kernels::new(gpu);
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
        let page = Page::prepare(renderer, &kernels, plan.0, records, &depth).unwrap();
        let resolve = kernel(gpu, RESOLVE, "resolve_screen", None);
        let heads = allocate(u64::from(size.map(|x| x.div_ceil(SIDE)).element_product()) * 4);
        let winners = retained.unwrap_or(&page.winners);
        let links = allocate(winners.size() / TILE_BYTES * 8);
        let output = allocate(pixels * 16);
        let view = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&size),
            usage: BufferUsages::UNIFORM,
        });
        let group = bind(
            gpu,
            &resolve,
            &[
                (0, &view),
                (1, jobs),
                (2, points),
                (3, &heads),
                (4, &links),
                (5, winners),
                (6, &output),
            ],
        );
        Self {
            page,
            kernels,
            resolve,
            group,
            heads,
            links,
            output,
        }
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
        let layout = plan.0;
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
        let headers = words(gpu, &self.page.headers);
        let &[start, count] = headers.last_chunk::<2>().unwrap();
        let refs = start + count;
        assert!(refs > 0 && u64::from(refs) * 4 <= self.page.layout.buffers[5]);
        refs
    }
}
