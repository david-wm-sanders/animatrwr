//! DX12 regression control. Check Bevy's floating-point target on both
//! sides of the transparent pass, including pixels crossing depth edges.
use super::super::super::compute::resolved_srgba;
use super::*;
use bevy::{
    core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
    render::{
        renderer::{RenderQueue, ViewQuery},
        view::ViewTarget,
    },
};

const IMAGE_BYTES: u64 = SIZE as u64 * SIZE as u64 * 8;
#[derive(Resource)]
struct Capture(Buffer);

fn copy_image(encoder: &mut CommandEncoder, target: &ViewTarget, buffer: &Buffer, offset: u64) {
    let image = target.main_texture();
    assert_eq!(image.format(), TextureFormat::Rgba16Float);
    encoder.copy_texture_to_buffer(
        image.as_image_copy(),
        TexelCopyBufferInfo {
            buffer,
            layout: TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(SIZE * 8),
                rows_per_image: None,
            },
        },
        image.size(),
    );
}

fn before_transparency(
    view: ViewQuery<&ViewTarget>,
    capture: Res<Capture>,
    mut ctx: RenderContext,
) {
    copy_image(ctx.command_encoder(), view.into_inner(), &capture.0, 0);
}

fn observe(app: &mut App) {
    let render = app.sub_app_mut(RenderApp);
    let staging = render
        .world()
        .resource::<RenderDevice>()
        .create_buffer(&BufferDescriptor {
            label: None,
            size: IMAGE_BYTES * 2,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    render.insert_resource(Capture(staging));
    let copy = before_transparency
        .in_set(Core3dSystems::MainPass)
        .before(main_transparent_pass_3d);
    render.add_systems(Core3d, copy.after(main_opaque_pass_3d));
}

fn inspect(app: &App, camera: Entity) {
    let world = app.sub_app(RenderApp).world();
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    let target = world.get::<ViewTarget>(view).unwrap();
    let depth = world
        .get::<ViewDepthStencilTexture>(view)
        .unwrap()
        .texture()
        .create_view(&default());
    let device = world.resource::<RenderDevice>();
    let staging = &world.resource::<Capture>().0;
    let mut encoder = device.create_command_encoder(&default());
    copy_image(&mut encoder, target, staging, IMAGE_BYTES);
    // Only the depth samples are needed from the ownership helper.
    let atlas = Attachments::new(device, target.main_texture().size());
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let samples = crate::render::surface::tests::readback::with_depth(world, &atlas, &depth);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let data = staging.slice(..).get_mapped_range().unwrap();
    let images = resolved_srgba(&data, target.main_texture_format());
    let mut counts = [0; 3];
    for (i, pixel) in samples.iter().enumerate() {
        let mut rgb = [Vec3::ZERO; 2];
        for sample in pixel {
            let z = sample.depth;
            let (index, wall) = if (z - 0.1 / 17.).abs() < 1e-7 {
                (0, Vec3::Z)
            } else if (z - 0.1 / 12.).abs() < 1e-7 {
                (1, Vec3::Y)
            } else {
                assert!((z - 0.1 / 7.).abs() < 1e-7, "depth {z}");
                (2, Vec3::new(1., 1., 0.))
            };
            counts[index] += 1;
            rgb[0] += wall * 0.25;
            // The yellow wall is in front of the half-transparent red pane.
            let after = if index == 2 {
                wall
            } else {
                Vec3::X.midpoint(wall)
            };
            rgb[1] += after * 0.25;
        }

        for (pass, color) in rgb.into_iter().enumerate() {
            let expected =
                Srgba::from(LinearRgba::new(color.x, color.y, color.z, 1.)).to_u8_array();
            let offset = (pass * samples.len() + i) * 4;
            let got = &images[offset..offset + 4];
            assert!(
                got.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
                "pass {pass} pixel {i}: {got:?} expected {expected:?}"
            );
        }
    }
    assert!(counts.into_iter().all(|n| n > 0));
    drop(images);
    drop(data);
    staging.unmap();
}

#[test]
#[ignore = "requires floating-point 4x MSAA"]
fn float_camera_colour() {
    let mut app = crate::render::surface::tests::headless();
    crate::render::surface::tests::overlap::admit(&mut app);
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    // Full blue backdrop, green behind the glass, yellow in front.
    panel(&mut app, Color::linear_rgb(0., 0., 1.), -5., 0., 60., 0.);
    panel(&mut app, Color::linear_rgb(0., 1., 0.), 0., -1., 2., 0.24);
    panel(&mut app, Color::linear_rgb(1., 1., 0.), 5., 1., 1.4, -0.32);
    observe(&mut app);
    panel(
        &mut app,
        Color::linear_rgba(1., 0., 0., 0.5),
        3.,
        0.,
        60.,
        0.,
    );
    for _ in 0..30 {
        app.update();
    }
    for _ in 0..16 {
        app.update();
        inspect(&app, camera);
    }
}
