//! Stage 4D.2. Preserve the flat output lists and add one temporary
//! 64 px region index. A and E run sequentially against the same frame.
use super::*;

pub(super) const SIDE_PX: u32 = 64;
const SLICES: u32 = 64;

pub(super) struct TwoLevel {
    coarse: Compact,
    children: [ComputePipeline; 2],
}

pub(super) struct Regions {
    pub(super) bins: Lists,
    groups: [BindGroup; 2],
    grid: UVec3,
}

impl TwoLevel {
    pub(super) fn new(renderer: &Rasteriser, flat: &Compact) -> Self {
        let compile = |name| kernel(&renderer.gpu, SOURCE, name, None);
        let mut pipelines = flat.0.clone();
        pipelines[COUNT] = compile("count_regions");
        pipelines[SCATTER] = compile("fill_regions");
        Self {
            coarse: Compact(pipelines),
            children: ["count_children", "fill_children"].map(compile),
        }
    }

    pub(super) fn prepare(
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
        let grid = frame.size.map(|v| v.div_ceil(SIDE_PX)).extend(SLICES);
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

    pub(super) fn run(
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
    pub(super) fn check(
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

    fn execute(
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

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn region_corners_stacks_and_capacity() {
    // A stack at (64,64) crosses four regions. One more square covers the
    // entire image, including the partial right and bottom regions.
    let mut points = vec![point(0); 258];
    points[256].color = LinearRgba::BLACK;
    let size = UVec2::new(139, 131);
    let mut stack = Instance::new(0..257);
    stack.world.w_axis = Vec4::new(-5.5, 1.5, 0.6, 1.);
    stack.outline = Some((-Vec3::Z * 0.1, 0xff00_00ff));
    let mut cover = Instance::new(257..258);
    cover.world.w_axis.z = 0.25;
    cover.widths = crate::SkinnedUniforms {
        point_size: 160.,
        ..default()
    }
    .dimensions()
    .unwrap()
    .packed_widths();
    let view = Mat4::from_scale(Vec3::new(2. / 139., 2. / 131., 1.));
    for samples in [1, 4] {
        let renderer = Rasteriser::with_coverage(Coverage::Billboards {
            samples,
            right: Vec3::X,
            up: Vec3::Y,
        });
        let flat = Compact::new(&renderer);
        let kernels = TwoLevel::new(&renderer, &flat);
        let frame = renderer.prepare(size, view, &[&points], &[stack.clone(), cover.clone()]);
        let expected = renderer.verified(&frame);
        assert!(expected.iter().all(|p| p.owner != 0));
        assert!(expected.iter().any(|p| p.owner == 257));
        let coarse_capacity = 514 * 4 + 9;
        let fine_capacity = 514 * 4 + 18 * 17;
        let lists = flat.prepare(&renderer, &frame, fine_capacity);
        let regions = kernels.prepare(&renderer, &frame, &lists, coarse_capacity);
        for _ in 0..3 {
            compare(&renderer, &flat, &frame, &lists, &expected);
            regions.check(&renderer, &kernels, &frame, &lists, &expected, "corner");
            assert_eq!(
                words(&renderer.gpu, &regions.bins.cursors)
                    .iter()
                    .sum::<u32>(),
                coarse_capacity
            );
            assert_eq!(
                words(&renderer.gpu, &lists.cursors).iter().sum::<u32>(),
                fine_capacity
            );
        }
        for (n, m) in [
            (coarse_capacity - 1, fine_capacity),
            (coarse_capacity, fine_capacity - 1),
        ] {
            let fine = flat.prepare(&renderer, &frame, m);
            let limited = kernels.prepare(&renderer, &frame, &fine, n);
            assert_eq!(
                limited.execute(&renderer.gpu, &kernels, &frame, &fine),
                Err(Rejection::Capacity)
            );
            for buffer in [&fine.ids, &frame.winners, &frame.colors] {
                assert!(
                    read_buffer(&renderer.gpu, buffer)
                        .iter()
                        .all(|v| *v == 0xcd)
                );
            }
            if n < coarse_capacity {
                assert!(
                    read_buffer(&renderer.gpu, &limited.bins.ids)
                        .iter()
                        .all(|v| *v == 0xcd)
                );
            }
        }
    }
}
