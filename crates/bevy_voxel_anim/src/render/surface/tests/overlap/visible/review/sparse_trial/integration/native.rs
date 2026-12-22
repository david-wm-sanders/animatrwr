//! Single-sample Bevy OIT control. Keep the normal viewer at 4x.
mod broadcast;
use super::*;
use bevy::core_pipeline::oit::{OitBuffers, OrderIndependentTransparencySettings as Oit};

#[test]
#[ignore = "requires a supervised headless GPU"]
fn native_oit() {
    let label = supervised_case();
    assert_eq!(label, "native");
    let mut app = setup(Path::Medium, false);
    let view = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut()
        .entity_mut(view)
        .insert((bevy::camera::Hdr, Msaa::Off, Oit::default()));
    supervision::admit(&mut app, &label).unwrap();

    // The +80 degree red pane is closer on the left. Its mirror is closer
    // on the right. A single object sort cannot satisfy both probes.
    let mesh = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(100., 100.));
    for (angle, rgb) in [(80_f32, Vec3::X), (-80., Vec3::Z)] {
        let material = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::linear_rgba(rgb.x, rgb.y, rgb.z, 0.5),
                unlit: true,
                cull_mode: None,
                alpha_mode: AlphaMode::Blend,
                ..default()
            });
        app.world_mut().spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::from_xyz(0., 1., 0.)
                .with_rotation(Quat::from_rotation_y(angle.to_radians())),
        ));
    }
    let green = Vec3::Y;
    for eye in [12., -12.] {
        *app.world_mut().get_mut::<Transform>(view).unwrap() =
            Transform::from_xyz(0., 1., eye).looking_at(Vec3::Y, Vec3::Y);
        app.update();
        let mut probes = [[0u8; 4]; 2];
        let ready = (0..30).any(|_| {
            let image = screenshot(&mut app, view);
            probes = [SIZE / 2 - 26, SIZE / 2 + 26].map(|x| {
                let start = (4 * (SIZE / 2 * SIZE + x)) as usize;
                image[start..start + 4].try_into().unwrap()
            });
            matches_colour(&probes[0], Vec3::new(0.5, 0.25, 0.25))
                && matches_colour(&probes[1], Vec3::new(0.25, 0.25, 0.5))
        });
        eprintln!("native,eye={eye},probes={probes:?}");
        assert!(ready);
    }
    let size = (SIZE * SIZE) as usize;
    let buffers = app.sub_app(RenderApp).world().resource::<OitBuffers>();
    assert_eq!(buffers.heads.capacity(), size);
    assert_eq!(buffers.nodes.capacity(), 4 * size);

    // Deliberately under-provision the pool. Which fragments survive is
    // scheduling-dependent, but at most one eighth of pixels can receive any.
    app.world_mut()
        .get_mut::<Oit>(view)
        .unwrap()
        .fragments_per_pixel_average = 0.125;
    app.update();
    let image = screenshot(&mut app, view);
    let capacity = app
        .sub_app(RenderApp)
        .world()
        .resource::<OitBuffers>()
        .nodes
        .capacity();
    assert_eq!(capacity, size / 8);
    let changed = image
        .chunks_exact(4)
        .filter(|p| !matches_colour(p, green))
        .count();
    eprintln!("native,capacity={capacity},changed={changed}");
    assert!((1..=capacity).contains(&changed));
    driver::summary(&mut app, &label).unwrap();
}
