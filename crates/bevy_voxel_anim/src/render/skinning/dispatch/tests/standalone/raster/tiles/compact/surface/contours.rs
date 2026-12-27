//! Keep the accepted outline kernel common to both producers.
use super::*;

fn shader() -> String {
    let body = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/decision/lines.wgsl"
    ));
    let header = include_str!("adapter.wgsl");
    format!(
        "{header}\n{}",
        body.replace("textureDimensions(scene)", "extent")
    )
}

#[test]
fn contour_interface_parses() {
    naga::front::wgsl::parse_str(&shader()).unwrap();
}

pub(super) struct Contours(ComputePipeline);

impl Contours {
    pub(super) fn new(gpu: &RenderResources) -> Self {
        let module = gpu
            .0
            .create_and_validate_shader_module(ShaderModuleDescriptor {
                label: None,
                source: ShaderSource::Wgsl(shader().into()),
            });
        Self(
            gpu.0
                .create_compute_pipeline(&RawComputePipelineDescriptor {
                    label: None,
                    layout: None,
                    module: &module,
                    entry_point: Some("contour_view"),
                    compilation_options: default(),
                    cache: None,
                }),
        )
    }

    pub(super) fn render(
        &self,
        renderer: &Rasteriser,
        cam: &Camera,
        inputs: &[&[Hit]],
        widths: &[f32],
    ) -> Vec<Vec4> {
        let gpu = &renderer.gpu;
        let size = cam.size;
        let grid = size.map(|s| s.div_ceil(16));
        let count = u32::try_from(inputs.len()).unwrap();
        assert_eq!(inputs.len(), widths.len());
        let tiles = grid.element_product();
        let mut dir: Vec<u32> = (0..=tiles).map(|i| tiles + 1 + i * count).collect();
        for _ in 0..tiles {
            dir.extend(0..count);
        }
        dir.push(cam.projection.near.to_bits());
        dir.extend(widths.iter().map(|w| w.to_bits()));
        let layers: Vec<_> = inputs
            .iter()
            .flat_map(|hits| hits.iter().map(|h| [h.depth.to_bits(), h.rgba]))
            .collect();
        let info = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::bytes_of(&size),
        });
        let directory = renderer.storage(bytemuck::cast_slice(&dir));
        let data = renderer.storage(bytemuck::cast_slice(&layers));
        let out = storage(gpu, u64::from(size.element_product()) * 32);
        let group = bind(
            gpu,
            &self.0,
            &[(0, &directory), (1, &data), (2, &out), (3, &info)],
        );
        let mut encoder = gpu.0.create_command_encoder(&default());
        dispatch(&mut encoder, &self.0, &group, grid.extend(SAMPLES));
        gpu.1.submit([encoder.finish()]);
        let samples = read::<[u16; 4]>(gpu, &out);
        samples
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| {
                pixel
                    .iter()
                    .map(|s| Vec4::from_array(s.map(|v| half::f16::from_bits(v).to_f32())))
                    .sum::<Vec4>()
                    * 0.25
            })
            .collect()
    }
}
