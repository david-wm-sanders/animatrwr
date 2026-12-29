//! Verify the ordered overlay on lane-varying opaque colour and through
//! hardware resolve to a transparent image. Only the candidate is copied
//! after the three draws. The existing checks compare each lane separately.
use super::*;
use crate::render::surface::tests::{oit::export, overlap::compute::resolved_srgba};
use bevy::render::render_resource::Texture;

pub(super) struct Scene {
    pub(super) target: Texture,
    pub(super) view: TextureView,
    pub(super) pattern: Option<RenderPipeline>,
}

impl Scene {
    pub(super) fn camera(view: &bevy::render::view::ViewTarget) -> Self {
        let target = view.main_texture().clone();
        assert_eq!(target.format(), TextureFormat::Rgba16Float);
        Self {
            view: target.create_view(&default()),
            target,
            pattern: None,
        }
    }

    pub(super) fn new(device: &RenderDevice, opaque: bool) -> Self {
        let target = device.create_texture(&TextureDescriptor {
            label: Some("resolved mixed transparency"),
            size: Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            view: target.create_view(&default()),
            target,
            pattern: opaque.then(|| blend::Blend::render(device, "scene_pattern")),
        }
    }

    pub(super) fn background(&self, pixel: UVec2, lane: u32) -> Vec4 {
        if self.pattern.is_none() {
            return Vec4::ZERO;
        }
        let rgb = UVec3::new(pixel.x & 7, pixel.y & 7, lane * 2);
        (rgb.as_vec3() * 0.125).extend(1.)
    }

    pub(super) fn read_pixels(&self, view: &Resolve) -> Vec<[u16; 4]> {
        let world = view.world;
        let bytes = u64::from(SIZE).pow(2) * 8;
        let buffer = view.mesh.storage(bytes);
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE * 8),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        read(world, &buffer, bytes)
    }

    pub(super) fn check(&self, view: &Resolve, lanes: &[[u16; 4]], name: &str) {
        let pixels = self.read_pixels(view);
        export::check_resolve(&pixels, lanes, name);
        let raw = bytemuck::cast_slice(&pixels);
        let rgba = resolved_srgba(raw, self.target.format());
        export::check_export(raw, &rgba, name, self.pattern.is_some());
    }
}

#[test]
#[ignore = "requires supervised 4x HDR GPU trial"]
fn scene_and_export() {
    let label = supervised_case();
    let (candidate, case) = Dispatch::comparison(&label);
    let grid = Grid::parse(case, "scene").unwrap();
    assert_eq!(grid.width, SIZE);
    let (mut app, camera) = fixture_app(&label, grid);
    let control = correctness::compare_half_opacity(&mut app, camera);
    let mut trial = Tiled::new(&app, grid, candidate);
    let device = trial.view.world.resource::<RenderDevice>();
    trial.direct = sort_pipeline(device, "resolve_direct", SampleSort::NetworkEight);
    let [corner, band, _] = panes();
    let patch = export::opaque_patch();
    let mut test = Case {
        name: "pattern",
        panes: &[corner, band, patch],
        background: Vec4::W,
        opaque: 0.,
    };
    trial.blend.scene = Some(Scene::new(device, true));
    assert!(trial.verify(Some(&control), &test).iter().all(|&n| n > 0));
    test.name = "pattern-blocked";
    test.opaque = 0.016;
    trial.verify(Some(&control), &test);
    test.name = "transparent";
    test.opaque = 0.;
    test.background = Vec4::ZERO;
    trial.blend.scene = Some(Scene::new(device, false));
    trial.verify(Some(&control), &test);
    driver::summary(&mut app, &label).unwrap();
}
