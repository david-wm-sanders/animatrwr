//! Save the filtered actor instead of copying its main-only winners.
//! Neither the Classic nor the unfiltered trial allocates this pipeline.
use super::*;

const SOURCE: &str = include_str!("contours.wesl");

pub(super) struct Filter {
    pub(super) paint: Buffer,
    pipeline: ComputePipeline,
    group: BindGroup,
}

impl Filter {
    pub(super) fn new(
        gpu: &RenderResources,
        page: &Page,
        [view, jobs, points, opaque, saved]: [&Buffer; 5],
    ) -> Self {
        let style = page.layout.style;
        let feature = match (style.glow(), style.reject_empty()) {
            (false, false) => None,
            (true, false) => Some("GLOW"),
            (false, true) => Some("REJECT_EMPTY"),
            (true, true) => Some("GLOW,REJECT_EMPTY"),
        };
        let pipeline = kernel(gpu, SOURCE, "contours", feature);
        let paint = gpu.0.create_buffer(&BufferDescriptor {
            label: Some("Actor contour parameters"),
            size: jobs.size() / 16 * 20,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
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
        let group = bind(gpu, &pipeline, &inputs);
        Self {
            paint,
            pipeline,
            group,
        }
    }
    pub(super) fn draw(&self, e: &mut wgpu::CommandEncoder, layout: &Layout) {
        let dims = layout.shade;
        dispatch(
            e,
            &self.pipeline,
            &self.group,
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
    let Plan(layout) = Plan::for_style(size, &[request], &gpu.0.limits(), style);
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
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let view = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: None,
        contents: bytemuck::bytes_of(&size),
        usage: BufferUsages::UNIFORM,
    });
    let filter = Filter::new(gpu, &page, [&view, &jobs, &points, &depth, &saved]);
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
    let draw = || {
        let mut encoder = gpu.0.create_command_encoder(&default());
        filter.draw(&mut encoder, &page.layout);
        gpu.1.submit([encoder.finish()]);
        words(gpu, &saved)
    };
    // The front and back tiles lie diagonally across a block boundary.
    // All other tiles are empty, including the exterior destination.
    for tile in [9, 6] {
        gpu.1
            .write_buffer(&page.headers, tile * 8, bytemuck::bytes_of(&[0u32, 1]));
    }
    let values = draw();
    let output = values.as_chunks::<2>().0;
    assert_eq!(output[key(16, 16)], [front, blue]);
    assert_eq!(output[key(16, 16) + 1], [0, 0]);
    assert_eq!(output[key(16, 15)], [back, blue]);
    assert_eq!(output[key(15, 18)], [front, blue]);
    assert_eq!(output[key(0, 0)], [0, 0]);
    assert_eq!(output[key(12, 16)][1] != 0, style.glow());
    if style.reject_empty() {
        // Stale winners are deliberately left live. Empty headers alone
        // must suppress every old body, line and halo in the reused output.
        gpu.1
            .write_buffer(&page.headers, 0, bytemuck::cast_slice(&[[0u32; 2]; 16]));
        assert!(draw().iter().all(|&word| word == 0));
    }
}

#[test]
fn contour_bindings() {
    for feature in [None, Some("GLOW")] {
        let module = validate(SOURCE, feature).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 16, 17]
        );
    }
    for feature in ["REJECT_EMPTY", "GLOW,REJECT_EMPTY"] {
        let module = validate(SOURCE, Some(feature)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 6, 16, 17]
        );
    }
    let module = validate(RESOLVE, Some("FILTERED")).unwrap();
    assert_eq!(kernel_bindings(&module, "resolve_screen"), [0, 3, 4, 5, 6]);
}
