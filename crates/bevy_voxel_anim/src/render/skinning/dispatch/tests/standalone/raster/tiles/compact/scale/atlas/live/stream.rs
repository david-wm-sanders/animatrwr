//! 8C. Keep the tile winners for the whole view, but recycle one page
//! of centres, projected ranks, tile bins and scan workspace in order.
mod delivery;
pub(crate) mod offsets;
use super::*;
pub(crate) use delivery::Pass;

// One Standard view, excluding shared input pages and the validation reserve.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewBytes {
    pub(crate) private: u64,
    pub(crate) winners: u64,
    pub(crate) bins: u64,
    pub(crate) plane: u64,
    pub(crate) contour: u64,
    uploads: u64,
}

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

    // Transfer staging and validation are serial across the supervised device.
    pub(crate) const SHARED_BYTES: u64 =
        crate::render::test_support::admission::SHARED_TRANSFER_BYTES;

    pub(crate) fn validate(
        &self,
        limits: &wgpu::Limits,
        source: u64,
        poses: u64,
        job_page: u64,
        ceiling: u64,
    ) -> (u64, u64) {
        let cost = self
            .checked_bytes(limits, source, poses, job_page, ceiling)
            .unwrap();
        let layout = &self.largest.layout;
        let [records, cursors, headers, sums, status, ids] = layout.buffers;
        eprintln!("scratch,{records},{cursors},{headers},{sums},{status},{ids}");
        let actors = layout.regions.len() as u64 * self.pages;
        let binding = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        let total = cost.private + source + poses + Self::SHARED_BYTES;
        eprintln!(
            "budget,{actors},{total},{},{},{},{},{binding}",
            layout.winners, self.retained, cost.plane, cost.uploads
        );
        (cost.winners, total - Self::SHARED_BYTES)
    }

    // Use the same padded layout and close-up reference reservation as the
    // offscreen runner, without building a fixture or touching the device.
    pub(crate) fn single_view(
        size: UVec2,
        points: u32,
        chunk: u32,
        limits: &wgpu::Limits,
        ceiling: u64,
    ) -> Result<ViewBytes, &'static str> {
        if points == 0 || points > PAGE_POINTS {
            return Err("point page capacity");
        }
        let hw = Limits {
            binding: limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size),
            dimension: limits.max_texture_dimension_2d,
            groups: limits.max_compute_workgroups_per_dimension,
        };
        let request = Request {
            actor: 0,
            points,
            pixels: URect::from_corners(UVec2::ZERO, size),
        };
        let layout = Layout::for_style(size, &[request], points * 64, &hw, Style::StandardReject)
            .map_err(|reason| match reason {
            Stop::View => "invalid viewport",
            Stop::Overflow => "layout overflow",
            Stop::Dispatch => "dispatch limit",
            Stop::Binding => "buffer or binding limit",
            Stop::Budget => "point page capacity",
        })?;
        let jobs = u64::from(points.div_ceil(chunk)) * 16;
        let poses = size_of::<[Mat4; MAX_BONES]>() as u64;
        if jobs.max(poses) > hw.binding {
            return Err("buffer or binding limit");
        }
        let retained = layout.winners;
        let cap = Self {
            largest: Plan {
                layout,
                visible: None,
            },
            retained,
            pages: 1,
        };
        cap.checked_bytes(limits, u64::from(points) * 8, poses, jobs, ceiling)
    }

    fn checked_bytes(
        &self,
        limits: &wgpu::Limits,
        source: u64,
        poses: u64,
        job_page: u64,
        ceiling: u64,
    ) -> Result<ViewBytes, &'static str> {
        let layout = &self.largest.layout;
        let view = u64::from(layout.size.element_product()) * 16;
        let actors = layout.regions.len() as u64 * self.pages;
        let directory = actors * size_of::<Region>() as u64;
        let lists = self.retained / TILE_BYTES * 8
            + u64::from(layout.size.map(|x| x.div_ceil(SIDE)).element_product()) * 4;
        let jobs = job_page * self.pages;
        let paint = if layout.style.filtered() {
            actors * 20
        } else {
            0
        };
        let uploads =
            paint + source + poses + jobs + actors * size_of::<Draw>() as u64 + directory + lists;
        let binding = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        // Charge both the current page and all saved winners, double-buffered
        // directories/jobs, 32 MiB each for transfers and validation, plus
        // 1 MiB per page for padded uniforms, queries, logs and mask bits.
        // Peak reusable bin workspace excludes the projected records,
        // centres and winners. Shorter pages still scan this capacity.
        let records = layout.buffers[0];
        let bins = layout.buffers[1..].iter().sum::<u64>();
        let winners = layout.winners + self.retained;
        let contour = contours::scratch(layout) + paint;
        let total = [
            records,
            bins,
            if wave_audit() { wave_bytes(records) } else { 0 },
            records / RECORD / u64::from(layout.style.layers()) * 16,
            winners,
            contours::scratch(layout),
            view * 2,
            uploads,
            directory,
            jobs,
            Self::SHARED_BYTES,
            self.pages * MIB,
        ]
        .into_iter()
        .try_fold(0_u64, u64::checked_add)
        .ok_or("layout overflow")?;
        if view.max(self.retained) > binding {
            return Err("buffer or binding limit");
        }
        if uploads > 32 * MIB {
            return Err("fixture upload budget");
        }
        if total > ceiling {
            return Err("fixture memory budget");
        }
        Ok(ViewBytes {
            private: total - Self::SHARED_BYTES - source - poses,
            winners,
            bins,
            plane: view,
            contour,
            uploads,
        })
    }
}

const PROJECT_COUNT: &str = include_str!("../project_count.wesl");

/// The same page buffers serve both persistent uniforms and the draw table.
/// The fused pipeline never binds the post-scan headers or the scatter list.
pub(crate) struct ProjectCount<'a> {
    pub(crate) pipeline: ComputePipeline,
    pub(crate) inputs: [(u32, &'a Buffer); 3],
}

fn count_features(batched: bool) -> &'static str {
    if batched {
        "COUNT_ONLY,DRAW_TABLE"
    } else {
        "COUNT_ONLY"
    }
}

#[test]
fn projection_counts_without_scatter_bindings() {
    for batched in [false, true] {
        let module = validate(PROJECT_COUNT, Some(count_features(batched))).unwrap();
        assert_eq!(
            kernel_bindings(&module, "project_count"),
            [0, 1, 2, 3, 4, 7, 16]
        );
    }
}

// Plan 38. Hold projection, scan, scatter and page allocations fixed.
// Compile and bind all caps before warm-up, including the direct control.
pub(crate) struct CountVariants([(ComputePipeline, BindGroup); 5]);

impl CountVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        assert!(gpu.0.features().contains(wgpu::Features::SUBGROUP));
        assert_eq!(live.kernels.count_rounds, 0);
        assert!(!live.kernels.trace_waves);
        let page = &live.page;
        let inputs = counter_inputs(records, &page.cursors, &page.status, &page.directory);
        Self(std::array::from_fn(|cap| {
            if cap == 0 {
                return (live.kernels.count.clone(), page.groups[0].clone());
            }
            let pipeline = grouped_counter(gpu, page.layout.style, u32::try_from(cap).unwrap());
            let group = bind(gpu, &pipeline, &inputs);
            (pipeline, group)
        }))
    }

    pub(crate) fn select(&self, live: &mut Live, cap: usize) {
        let (pipeline, group) = &self.0[cap];
        live.kernels.count = pipeline.clone();
        live.kernels.count_rounds = u32::try_from(cap).unwrap();
        live.page.groups[0] = group.clone();
    }
}

// Both scatter pipelines consume the same six buffers, but automatic
// layouts require separate bind groups. Counting may be split or fused.
#[derive(Clone)]
pub(crate) struct ScatterVariants([(ComputePipeline, BindGroup); 2]);

impl ScatterVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        assert_eq!(live.kernels.count_rounds, 2);
        Self::from_direct(gpu, live, records)
    }

    pub(crate) fn for_fusion(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        // The fused projector owns the counter. The split kernel stays idle.
        assert_eq!(live.kernels.count_rounds, 0);
        Self::from_direct(gpu, live, records)
    }

    fn from_direct(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        let page = &live.page;
        let grouped = grouped_scatter(gpu, page.layout.style);
        let mut inputs =
            counter_inputs(records, &page.cursors, &page.status, &page.directory).to_vec();
        inputs.extend([(5, &page.headers), (8, &page.ids)]);
        let group = bind(gpu, &grouped, &inputs);
        Self([
            (live.kernels.scatter.clone(), page.groups[4].clone()),
            (grouped, group),
        ])
    }

    pub(crate) fn select(&self, live: &mut Live, grouped: bool) {
        let (pipeline, group) = &self.0[usize::from(grouped)];
        if live.kernels.scatter.id() != pipeline.id() {
            live.kernels.scatter = pipeline.clone();
            live.page.groups[4] = group.clone();
        }
    }

    pub(crate) fn selected(&self, live: &Live) -> bool {
        let index = self
            .0
            .iter()
            .position(|(pipeline, group)| {
                live.kernels.scatter.id() == pipeline.id() && live.page.groups[4].id() == group.id()
            })
            .expect("expected matching scatter pipeline and page binding");
        index == 1
    }
}

pub(crate) struct Stream {
    pub(crate) live: Live,
    pub(crate) saved: Buffer,
    controls: Option<delivery::Controls>,
    pub(crate) delivery: Pass,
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
        let controls = std::env::var_os("RWR_CONTOUR_COST")
            .map(|_| delivery::Controls::new(&renderer.gpu, &live, &saved, points, jobs));
        Self {
            controls,
            delivery: Pass::Standard,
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
        for Plan { layout, .. } in plans {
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

    pub(crate) fn count_inputs(&self) -> [(u32, &Buffer); 3] {
        let page = &self.live.page;
        [(4, &page.cursors), (7, &page.status), (16, &page.directory)]
    }

    pub(crate) fn project_count(&self, gpu: &RenderResources, batched: bool) -> ProjectCount<'_> {
        ProjectCount {
            pipeline: kernel(
                gpu,
                PROJECT_COUNT,
                "project_count",
                Some(count_features(batched)),
            ),
            inputs: self.count_inputs(),
        }
    }

    // Copy the current directory and clear the entire padded capacity
    // before whichever pass counts this page. Never clear again before scan.
    pub(crate) fn prepare_bins(
        &mut self,
        e: &mut wgpu::CommandEncoder,
        index: usize,
        plan: Plan,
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
        page.layout = plan.layout;
        bin(e);
        page.reset_bins(e);
        bin(e);
    }

    pub(crate) fn count(&self, e: &mut wgpu::CommandEncoder) {
        self.live.page.count(e, &self.live.kernels);
    }

    // Directory bases and ranks are page-local. The same prefix order
    // in append_links and saved makes the link indices view-global.
    pub(crate) fn draw(
        &self,
        e: &mut wgpu::CommandEncoder,
        offset: &mut u64,
        mut stamp: impl FnMut(&mut wgpu::CommandEncoder),
        bin: impl FnMut(&mut wgpu::CommandEncoder),
    ) {
        let page = &self.live.page;
        page.scan_and_shade(e, &self.live.kernels, &mut stamp, bin);
        stamp(e);
        if self.delivery != Pass::Standard {
            self.controls.as_ref().unwrap().draw(e, self, *offset);
        } else if let Some(filter) = &self.live.filter {
            filter.draw(e, &page.layout, &self.saved, *offset);
        } else {
            e.copy_buffer_to_buffer(&page.winners, 0, &self.saved, *offset, page.layout.winners);
        }
        *offset += page.layout.winners;
        stamp(e);
    }

    // The staging table uses global actor slots, even across page boundaries.
    pub(crate) fn paint(
        &self,
        gpu: &RenderResources,
        plans: &[Plan],
        mut style: impl FnMut(usize) -> ([u32; 4], bool),
    ) {
        let Some(filter) = &self.live.filter else {
            return;
        };
        let mut rows = Vec::new();
        let mut saved = 0;
        for Plan { layout, .. } in plans {
            for region in &layout.regions {
                assert_eq!(region.actor as usize, rows.len());
                let ([width, near, ink, glow], palette) = style(rows.len());
                // A tile starts at saved * 256 samples. Its offset uses at
                // most 24 bits, so the palette flag fits in the same word.
                assert!(saved < 1 << 24);
                rows.push([width, near, ink, glow, saved | (u32::from(palette) << 31)]);
            }
            saved += u32::try_from(layout.winners / TILE_BYTES).unwrap();
        }
        gpu.1
            .write_buffer(&filter.paint, 0, bytemuck::cast_slice(&rows));
    }

    // Validation only. Copy the centre sample lanes of each actor tile into
    // the independent CPU compositor, including ink outside the main footprint.
    pub(crate) fn filtered_samples(
        &self,
        gpu: &RenderResources,
        end: u64,
        work: Option<&mut work::Work>,
        mut visit: impl FnMut(usize, u32, [u32; 2]),
    ) {
        use crate::point_pool::tests::read_range;
        let layout = &self.live.page.layout;
        const {
            assert!(TILE_BYTES == 2048);
        }
        let mut probe = work.map(|w| &mut w.blocks);
        let mut offset = end - layout.winners;
        let mut row = 0;
        let mut start = 0;
        while offset < end {
            let n = (end - offset).min(24 * MIB);
            let bytes = read_range(gpu, &self.saved, offset, n);
            for tile in bytes.as_chunks::<2048>().0 {
                if let Some(stats) = probe.as_deref_mut() {
                    stats.paint(start, tile);
                }
                if row + 1 < layout.regions.len() && layout.regions[row + 1].base == start {
                    row += 1;
                }
                let r = &layout.regions[row];
                let i = start - r.base;
                let cell = r.origin + UVec2::new(i % r.extent.x, i / r.extent.x);
                let dst = ((cell.y * (layout.size.x / SIDE) + cell.x) * 4) as usize;
                for lane in 0..4 {
                    let k = (36 * 4 + lane) * 8;
                    visit(
                        dst + lane,
                        r.actor,
                        bytemuck::pod_read_unaligned(&tile[k..k + 8]),
                    );
                }
                start += 1;
            }
            offset += n;
        }
        if let Some(stats) = probe {
            stats.report(layout, gpu, self.live.filter.as_ref().unwrap());
        }
    }

    pub(crate) fn resolve(&self, e: &mut wgpu::CommandEncoder) {
        self.live.resolve(e);
    }
}
