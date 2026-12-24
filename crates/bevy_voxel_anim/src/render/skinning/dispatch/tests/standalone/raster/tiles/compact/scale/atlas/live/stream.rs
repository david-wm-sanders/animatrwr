//! 8C. Keep the tile winners for the whole view, but recycle one page
//! of centres, projected ranks, tile bins and scan workspace in order.
use super::*;

pub(crate) struct Capacity {
    largest: Plan,
    retained: u64,
    pages: u64,
}

impl Capacity {
    pub(crate) fn new(frames: Vec<Vec<Plan>>) -> Self {
        let pages = frames[0].len() as u64;
        let retained = frames
            .iter()
            .map(|frame| {
                assert_eq!(frame.len() as u64, pages);
                frame.iter().map(Plan::bytes).sum()
            })
            .max()
            .unwrap();
        let largest = frames
            .into_iter()
            .flatten()
            .max_by_key(Plan::bytes)
            .unwrap();
        Self {
            largest,
            retained,
            pages,
        }
    }

    pub(crate) fn validate(
        &self,
        limits: &wgpu::Limits,
        source: u64,
        poses: u64,
        job_page: u64,
        ceiling: u64,
    ) {
        let layout = &self.largest.0;
        let view = u64::from(layout.size.element_product()) * 16;
        let actors = layout.regions.len() as u64 * self.pages;
        let directory = actors * size_of::<Region>() as u64;
        let lists = self.retained / TILE_BYTES * 8
            + u64::from(layout.size.map(|x| x.div_ceil(SIDE)).element_product()) * 4;
        let jobs = job_page * self.pages;
        let uploads = source + poses + jobs + actors * size_of::<Draw>() as u64 + directory + lists;
        let binding = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        // Charge both the current page and all saved winners, double-buffered
        // directories/jobs, 32 MiB each for transfers and validation, plus
        // 1 MiB per page for padded uniforms, queries, logs and mask bits.
        // Peak reusable bin workspace excludes the projected records,
        // centres and winners. Shorter pages still scan this capacity.
        let [records, cursors, headers, sums, status, ids] = layout.buffers;
        eprintln!("scratch,{records},{cursors},{headers},{sums},{status},{ids}");
        let total = layout.buffers.iter().sum::<u64>()
            + u64::from(PAGE_POINTS) * 16
            + layout.winners
            + self.retained
            + view * 2
            + uploads
            + directory
            + jobs
            + (64 + self.pages) * MIB;
        eprintln!(
            "budget,{actors},{total},{},{},{view},{uploads},{binding}",
            layout.winners, self.retained
        );
        assert!(view.max(self.retained) <= binding && uploads <= 32 * MIB && total <= ceiling);
    }
}

pub(crate) struct Stream {
    pub(crate) live: Live,
    saved: Buffer,
    directories: Buffer,
    pages: usize,
}

impl Stream {
    pub(crate) fn new(
        renderer: &Rasteriser,
        cap: Capacity,
        points: &Buffer,
        jobs: &Buffer,
        records: &Buffer,
    ) -> Self {
        let buffer = |size| {
            renderer.gpu.0.create_buffer(&BufferDescriptor {
                label: None,
                size,
                mapped_at_creation: false,
                usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST | BufferUsages::STORAGE,
            })
        };
        let saved = buffer(cap.retained);
        let live = Live::allocate(renderer, cap.largest, points, jobs, records, Some(&saved));
        let directories = buffer(live.page.directory.size() * cap.pages);
        Self {
            live,
            saved,
            directories,
            pages: usize::try_from(cap.pages).unwrap(),
        }
    }

    pub(crate) fn update(&self, gpu: &RenderResources, plans: &[Plan], prepared: impl FnOnce()) {
        assert_eq!(plans.len(), self.pages);
        let mut heads = vec![0u32; usize::try_from(self.live.heads.size() / 4).unwrap()];
        let mut links = Vec::new();
        let mut rows = Vec::new();
        for Plan(layout) in plans {
            assert!(layout.winners <= self.live.page.winners.size());
            assert_eq!(layout.size, self.live.page.layout.size);
            assert_eq!(layout.regions.len(), self.live.page.layout.regions.len());
            assert_eq!(layout.buffers[0], self.live.page.layout.buffers[0]);
            append_links(layout, &mut heads, &mut links);
            rows.extend_from_slice(&layout.regions);
        }
        assert!(links.len() as u64 * TILE_BYTES <= self.saved.size());
        prepared();
        gpu.1
            .write_buffer(&self.directories, 0, bytemuck::cast_slice(&rows));
        gpu.1
            .write_buffer(&self.live.heads, 0, bytemuck::cast_slice(&heads));
        gpu.1
            .write_buffer(&self.live.links, 0, bytemuck::cast_slice(&links));
    }

    // Directory bases and ranks are page-local. The same prefix order
    // in append_links and saved makes the link indices view-global.
    pub(crate) fn draw(
        &mut self,
        e: &mut wgpu::CommandEncoder,
        index: usize,
        plan: Plan,
        offset: &mut u64,
        mut stamp: impl FnMut(&mut wgpu::CommandEncoder),
        mut bin: impl FnMut(&mut wgpu::CommandEncoder),
    ) {
        let page = &mut self.live.page;
        bin(e);
        let bytes = page.directory.size();
        e.copy_buffer_to_buffer(
            &self.directories,
            index as u64 * bytes,
            &page.directory,
            0,
            bytes,
        );
        page.layout = plan.0;
        bin(e);
        page.encode_timed(e, &self.live.kernels, &mut stamp, bin);
        stamp(e);
        e.copy_buffer_to_buffer(&page.winners, 0, &self.saved, *offset, page.layout.winners);
        *offset += page.layout.winners;
        stamp(e);
    }

    pub(crate) fn resolve(&self, e: &mut wgpu::CommandEncoder) {
        self.live.resolve(e);
    }
}
