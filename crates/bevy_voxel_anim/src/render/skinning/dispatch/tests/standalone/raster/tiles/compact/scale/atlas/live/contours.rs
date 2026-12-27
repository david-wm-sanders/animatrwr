//! Save the filtered actor instead of copying its main-only winners.
//! Neither the Classic nor the unfiltered trial allocates this pipeline.
mod active;
use super::*;

// One 8-byte entry per tile is an upper bound for every layout using
// this page, even when many actors have an odd extent or just one tile.
pub(super) fn scratch(layout: &Layout) -> u64 {
    if layout.style.compact() {
        layout.winners / TILE_BYTES * 8 + 12
    } else {
        0
    }
}

pub(in super::super) const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/shaders/raster/contours.wesl"
));

pub(super) struct Filter {
    pub(super) paint: Buffer,
    pipeline: ComputePipeline,
    group: BindGroup,
    pub(super) active: Option<active::List>,
    comparison: Option<Comparison>,
}

struct Comparison {
    pipeline: ComputePipeline,
    group: BindGroup,
    direct: bool,
    selected: bool,
}

impl super::Live {
    pub(crate) fn select_contour(&mut self, alternate: bool) {
        self.filter
            .as_mut()
            .unwrap()
            .comparison
            .as_mut()
            .unwrap()
            .selected = alternate;
    }
}

impl Filter {
    pub(super) fn new(
        gpu: &RenderResources,
        page: &Page,
        [view, jobs, points, opaque, saved]: [&Buffer; 5],
        compare: Option<&str>,
    ) -> Self {
        let style = page.layout.style;
        let feature = match style {
            Style::Standard => None,
            Style::Enhanced => Some("GLOW"),
            Style::StandardReject => Some("REJECT_EMPTY"),
            Style::EnhancedReject => Some("GLOW,REJECT_EMPTY"),
            Style::StandardCompact => Some("COMPACT"),
            Style::EnhancedCompact => Some("GLOW,COMPACT"),
            _ => unreachable!(),
        };
        // Cross-check dispatch with the same search on both sides.
        let feature = if compare == Some("ring-queue") {
            assert_eq!(style, Style::StandardCompact);
            Some("COMPACT,RINGS")
        } else {
            feature
        };
        let pipeline = kernel(gpu, SOURCE, "contours", feature);
        let paint = gpu.0.create_buffer(&BufferDescriptor {
            label: Some("Actor contour parameters"),
            size: jobs.size() / 16 * 20,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut inputs = vec![
            (0, view),
            (1, jobs),
            (2, points),
            (3, &paint),
            (4, &page.winners),
            (5, saved),
            (16, &page.directory),
            (17, opaque),
        ];
        if style.reject_empty() {
            inputs.push((6, &page.headers));
        }
        let active = style.compact().then(|| active::List::new(gpu, page));
        if let Some(list) = &active {
            inputs.push((7, &list.blocks));
        }
        let group = bind(gpu, &pipeline, &inputs);
        // Prebuild bindings on the same allocation, outside all clocks.
        let comparison = compare.map(|mode| {
            let direct = matches!(mode, "queue" | "ring-queue");
            let flags = if direct {
                assert_eq!(style, Style::StandardCompact);
                inputs.retain(|(slot, _)| *slot != 7);
                inputs.push((6, &page.headers));
                if mode == "ring-queue" {
                    "REJECT_EMPTY,RINGS"
                } else {
                    "REJECT_EMPTY"
                }
            } else {
                match style {
                    Style::Standard => "RINGS",
                    Style::StandardReject => "REJECT_EMPTY,RINGS",
                    Style::StandardCompact => "COMPACT,RINGS",
                    _ => unreachable!(),
                }
            };
            let pipeline = kernel(
                gpu,
                SOURCE,
                "contours",
                Some(&page.layout.raster.flags(flags)),
            );
            let group = bind(gpu, &pipeline, &inputs);
            Comparison {
                pipeline,
                group,
                direct,
                selected: false,
            }
        });
        Self {
            paint,
            pipeline,
            group,
            active,
            comparison,
        }
    }

    pub(super) fn queue(&self) -> Option<&active::List> {
        if self
            .comparison
            .as_ref()
            .is_some_and(|v| v.selected && v.direct)
        {
            return None;
        }
        self.active.as_ref()
    }

    pub(super) fn draw(
        &self,
        e: &mut wgpu::CommandEncoder,
        layout: &Layout,
        saved: &Buffer,
        offset: u64,
    ) {
        let (pipeline, group) = self
            .comparison
            .as_ref()
            .filter(|v| v.selected)
            .map_or((&self.pipeline, &self.group), |v| (&v.pipeline, &v.group));
        if let Some(list) = self.queue() {
            // Clear just this page. Earlier pages still feed the final resolve.
            e.clear_buffer(saved, offset, Some(layout.winners));
            list.build(e, layout.shade);
            let mut pass = e.begin_compute_pass(&default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups_indirect(&list.args, 0);
            return;
        }
        let dims = layout.shade;
        dispatch(
            e,
            pipeline,
            group,
            UVec3::new(dims.x.div_ceil(2), dims.y.div_ceil(2), dims.z),
        );
    }
}

// A single blue line crosses two 8 px tiles and a 16 px workgroup
// boundary. At its exterior edge one lane is blocked by scene depth.
pub(in super::super) fn check_depth(renderer: &Rasteriser, style: Style) {
    let gpu = &renderer.gpu;
    let size = UVec2::splat(32);
    let request = Request {
        actor: 0,
        points: 2,
        pixels: bevy::math::URect::new(0, 0, 32, 32),
    };
    let Plan { layout, .. } = Plan::for_style(size, &[request], &gpu.0.limits(), style);
    let storage = |bytes: &[u8]| renderer.storage(bytes);
    let mut walls = [[0u32; 4]; 1024];
    walls[16 * 32 + 16][1] = 0.9f32.to_bits();
    let depth = storage(bytemuck::cast_slice(&walls));
    let jobs = storage(bytemuck::bytes_of(&[0u32, 0, 2, 0]));
    let points = storage(bytemuck::cast_slice(&[[0u32, 0xffff_ffff]; 2]));
    let records = storage(bytemuck::cast_slice(&[[0u32; 6]; 2]));
    let kernels = Kernels::for_style(gpu, style);
    let page = Page::prepare(renderer, &kernels, layout, &records, &depth).unwrap();
    let saved = gpu.0.create_buffer(&BufferDescriptor {
        label: None,
        size: page.layout.winners,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let view = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: None,
        contents: bytemuck::bytes_of(&size),
        usage: BufferUsages::UNIFORM,
    });
    let mut filter = Filter::new(
        gpu,
        &page,
        [&view, &jobs, &points, &depth, &saved],
        (!style.glow()).then_some("search"),
    );
    let key = |x: usize, y: usize| ((y / 8 * 4 + x / 8) * 64 + y % 8 * 8 + x % 8) * 4;
    let mut hits = vec![[(-1f32).to_bits(), 0]; 4096];
    let front = 0.6f32.to_bits();
    let back = 0.01f32.to_bits();
    hits[key(15, 16)..key(15, 16) + 4].fill([front, 1]);
    hits[key(16, 15)..key(16, 15) + 4].fill([back, 3]);
    gpu.1
        .write_buffer(&page.winners, 0, bytemuck::cast_slice(&hits));
    let blue = 0xffff_0000;
    let row = [2f32.to_bits(), 0.1f32.to_bits(), blue, 0xff00_ff00, 0];
    gpu.1
        .write_buffer(&filter.paint, 0, bytemuck::bytes_of(&row));
    let draw = |filter: &Filter| {
        let mut encoder = gpu.0.create_command_encoder(&default());
        filter.draw(&mut encoder, &page.layout, &saved, 0);
        gpu.1.submit([encoder.finish()]);
        words(gpu, &saved)
    };
    // The front and back tiles lie diagonally across a block boundary.
    // All other tiles are empty, including the exterior destination.
    for tile in [9, 6] {
        gpu.1
            .write_buffer(&page.headers, tile * 8, bytemuck::bytes_of(&[0u32, 1]));
    }
    let values = draw(&filter);
    let output = values.as_chunks::<2>().0;
    assert_eq!(output[key(16, 16)], [front, blue]);
    assert_eq!(output[key(16, 16) + 1], [0, 0]);
    assert_eq!(output[key(16, 15)], [back, blue]);
    assert_eq!(output[key(15, 18)], [front, blue]);
    assert_eq!(output[key(0, 0)], [0, 0]);
    assert_eq!(output[key(12, 16)][1] != 0, style.glow());
    if !style.glow() {
        filter.comparison.as_mut().unwrap().selected = true;
        assert_eq!(draw(&filter), values);

        // Reverse the stronger neighbour on alternating sample lanes.
        // One equal-depth pair exercises a tie between different owners.
        for lane in [0, 2] {
            hits[key(16, 15) + lane] = [front, 3];
        }
        hits[key(15, 16)] = [back, 1];
        gpu.1
            .write_buffer(&page.winners, 0, bytemuck::cast_slice(&hits));
        for width in [1.25f32, 2., 4.] {
            gpu.1
                .write_buffer(&filter.paint, 0, bytemuck::bytes_of(&width));
            filter.comparison.as_mut().unwrap().selected = false;
            let reference = draw(&filter);
            filter.comparison.as_mut().unwrap().selected = true;
            let ordered = draw(&filter);
            assert_eq!(ordered, reference);
            let samples = ordered.as_chunks::<2>().0;
            for lane in [0, 2, 3] {
                assert_eq!(samples[key(16, 16) + lane][0], front);
            }
            assert_eq!(samples[key(16, 16) + 1], [0, 0]);
            assert_eq!(samples[key(11, 16) + 3][1] != 0, width > 3.);
            assert_eq!(samples[key(10, 16) + 3], [0, 0]);
        }
    }
    if style.reject_empty() || style.compact() {
        // Stale winners are deliberately left live. Empty headers alone
        // must suppress every old body, line and halo in the reused output.
        gpu.1
            .write_buffer(&page.headers, 0, bytemuck::cast_slice(&[[0u32; 2]; 16]));
        assert!(draw(&filter).iter().all(|&word| word == 0));
        if let Some(list) = &filter.active {
            assert_eq!(words(gpu, &list.args), [0, 4, 1]);
        }
    }
}

#[test]
fn contour_bindings() {
    for feature in [None, Some("GLOW"), Some("RINGS")] {
        let module = validate(SOURCE, feature).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 16, 17]
        );
    }
    for feature in ["REJECT_EMPTY", "GLOW,REJECT_EMPTY", "REJECT_EMPTY,RINGS"] {
        let module = validate(SOURCE, Some(feature)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 6, 16, 17]
        );
    }
    for flags in ["BUILD_LIST", "BUILD_LIST,WAVE_LIST"] {
        let module = validate(SOURCE, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&module, "list_blocks"), [6, 7, 8, 16]);
    }
    for feature in ["COMPACT", "GLOW,COMPACT", "COMPACT,RINGS"] {
        let module = validate(SOURCE, Some(feature)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 7, 16, 17]
        );
    }
    let module = validate(RESOLVE, Some("FILTERED")).unwrap();
    assert_eq!(kernel_bindings(&module, "resolve_screen"), [0, 3, 4, 5, 6]);
}
