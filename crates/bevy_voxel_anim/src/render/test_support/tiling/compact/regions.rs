//! Stage 4D.2. Preserve the flat output lists and add one temporary
//! 64 px region index. A and E run sequentially against the same frame.
use super::*;

pub const SIDE_PX: u32 = 64;
const SLICES: u32 = 64;

pub struct TwoLevel {
    coarse: Compact,
    children: [ComputePipeline; 2],
}

pub struct Regions {
    pub bins: Lists,
    groups: [BindGroup; 2],
    grid: UVec3,
}

impl TwoLevel {
    pub fn new(renderer: &Rasteriser, flat: &Compact) -> Self {
        let compile = |name| kernel(&renderer.gpu, SOURCE, name, None);
        let mut pipelines = flat.0.clone();
        pipelines[COUNT] = compile("count_regions");
        pipelines[SCATTER] = compile("fill_regions");
        Self {
            coarse: Compact(pipelines),
            children: ["count_children", "fill_children"].map(compile),
        }
    }

    pub fn prepare(
        &self,
        renderer: &Rasteriser,
        frame: &Frame,
        fine: &Lists,
        capacity: u32,
    ) -> Regions {
        let bins = self.coarse.prepare_level(
            renderer,
            frame,
            capacity,
            Some(fine),
            PointProjection::Default,
        );
        let grid = tile_grid(frame.size, SIDE_PX).extend(SLICES);
        assert!(grid.max_element() <= renderer.gpu.0.limits().max_compute_workgroups_per_dimension);
        let groups = self.children.each_ref().map(|pipeline| {
            renderer.gpu.0.create_bind_group(
                "Distribute region ranks to fine tiles",
                &BindGroupLayout::from(pipeline.get_bind_group_layout(0)),
                &BindGroupEntries::with_indices((
                    (0, frame.batches[0].params.as_entire_binding()),
                    (3, fine.records.as_entire_binding()),
                    (4, fine.cursors.as_entire_binding()),
                    (5, fine.headers.as_entire_binding()),
                    (8, fine.ids.as_entire_binding()),
                    (11, fine.status.as_entire_binding()),
                    (12, bins.headers.as_entire_binding()),
                    (13, bins.ids.as_entire_binding()),
                )),
            )
        });
        Regions { bins, groups, grid }
    }

    pub fn run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        fine: &Lists,
        regions: &Regions,
        mut mark: impl FnMut(&mut wgpu::CommandEncoder, u32),
    ) {
        let bins = &regions.bins;
        mark(encoder, 0);
        encoder.clear_buffer(&fine.status, 0, None);
        encoder.clear_buffer(&fine.cursors, 0, None);
        encoder.clear_buffer(&bins.cursors, 0, None);
        mark(encoder, 1);
        fine.project(encoder, frame);
        mark(encoder, 2);
        self.coarse.step(encoder, bins, COUNT);
        mark(encoder, 3);
        for i in SCAN..=OFFSETS {
            self.coarse.step(encoder, bins, i);
        }
        mark(encoder, 4);
        self.coarse.step(encoder, bins, SCATTER);
        mark(encoder, 5);
        dispatch(encoder, &self.children[0], &regions.groups[0], regions.grid);
        mark(encoder, 6);
        for i in SCAN..=OFFSETS {
            self.coarse.step(encoder, fine, i);
        }
        mark(encoder, 7);
        dispatch(encoder, &self.children[1], &regions.groups[1], regions.grid);
        mark(encoder, 8);
        self.coarse.step(encoder, fine, SHADE);
        mark(encoder, 9);
    }
}

// Normalise only the readback. The shader must handle any insertion order.
fn membership(gpu: &RenderResources, lists: &Lists) -> (Vec<u32>, Vec<u32>) {
    let headers = words(gpu, &lists.headers);
    let mut ids = words(gpu, &lists.ids);
    let mut end = 0;
    for &[offset, count] in headers.as_chunks::<2>().0 {
        assert_eq!(offset, end);
        end = offset.checked_add(count).unwrap();
        ids[offset as usize..end as usize].sort_unstable();
    }
    ids.truncate(end as usize);
    (headers, ids)
}

impl Regions {
    // Call immediately after the verified flat pass, before either path
    // reuses the destination. Poison both ID lists and both sample buffers.
    pub fn check(
        &self,
        renderer: &Rasteriser,
        kernels: &TwoLevel,
        frame: &Frame,
        fine: &Lists,
        expected: &[Pixel],
        name: &str,
    ) {
        let gpu = &renderer.gpu;
        let reference = membership(gpu, fine);
        assert_eq!(self.execute(gpu, kernels, frame, fine), Ok(()));
        self.bins.audit(gpu, &format!("{name}-coarse"), None);
        fine.audit(gpu, &format!("{name}-fine"), None);
        let actual = membership(gpu, fine);
        assert!(actual.0 == reference.0, "{name}: fine headers differ");
        assert!(actual.1 == reference.1, "{name}: fine membership differs");
        let pixels = frame.read(gpu);
        assert_eq!(pixels.len(), expected.len());
        for (i, (a, b)) in pixels.iter().zip(expected).enumerate() {
            assert_eq!(a, b, "{name}: two-level mismatch at sample {i}");
        }
    }

    pub fn execute(
        &self,
        gpu: &RenderResources,
        kernels: &TwoLevel,
        frame: &Frame,
        fine: &Lists,
    ) -> Result<(), Rejection> {
        for buffer in [&self.bins.ids, &fine.ids, &frame.winners, &frame.colors] {
            gpu.1.write_buffer(
                buffer,
                0,
                &vec![0xcd; usize::try_from(buffer.size()).unwrap()],
            );
        }
        let mut encoder = gpu.0.create_command_encoder(&default());
        kernels.run(&mut encoder, frame, fine, self, |_, _| {});
        gpu.1.submit([encoder.finish()]);
        fine.result(gpu)
    }
}
