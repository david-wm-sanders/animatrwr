//! Stage 5C. Intersect two half-transparent arms with one ordinary Bevy mesh.
mod capture;
mod native;
mod oit;
mod reference;
use super::*;

fn wall_transform() -> Transform {
    Transform::from_xyz(0., 1., 0.).with_rotation(Quat::from_rotation_y(80_f32.to_radians()))
}

fn sloping_wall(app: &mut App, mode: AlphaMode) -> Entity {
    let world = app.world_mut();
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(100., 100.));
    let alpha = if mode == AlphaMode::Blend { 0.5 } else { 1. };
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::linear_rgba(0., 0., 0., alpha),
            alpha_mode: mode,
            unlit: true,
            cull_mode: None,
            ..default()
        });
    world
        .spawn((Mesh3d(mesh), MeshMaterial3d(material), wall_transform()))
        .id()
}

fn matches_colour(actual: &[u8], rgb: Vec3) -> bool {
    let expected = Srgba::from(LinearRgba::new(rgb.x, rgb.y, rgb.z, 1.)).to_u8_array();
    actual
        .iter()
        .zip(expected)
        .all(|(&a, b)| a.abs_diff(b) <= 2)
}

fn check_wall(app: &mut App, camera: Entity, eye: f32, blend: bool) {
    *app.world_mut().get_mut::<Transform>(camera).unwrap() =
        Transform::from_xyz(0., 1., eye).looking_at(Vec3::Y, Vec3::Y);
    app.update();
    // Wait for the relevant StandardMaterial pipeline. The top of the image
    // contains only the black mesh and the green camera background.
    let background = if blend { Vec3::Y * 0.5 } else { Vec3::ZERO };
    assert!((0..30).any(|_| matches_colour(&screenshot(app, camera)[..4], background)));
    let frame = correctness::compare_half_opacity(app, camera);
    let (near, far) = if eye > 0. {
        (Vec3::X, Vec3::Z)
    } else {
        (Vec3::Z, Vec3::X)
    };
    // The plane crosses from in front of both arms to behind both. Turning
    // around swaps red and blue and also reverses the screen's horizontal axis.
    let arms = near * 0.5 + far * 0.25;
    let behind = arms + background * 0.25;
    let expected = if blend {
        [
            arms * 0.5 + background * 0.25,
            near * 0.5 + far * 0.125 + background * 0.25,
            behind,
        ]
    } else {
        [background, near * 0.5, behind]
    };
    let mut ordered = [false; 3];
    for (i, x) in [SIZE / 2 - 26, SIZE / 2, SIZE / 2 + 26]
        .into_iter()
        .enumerate()
    {
        let start = (4 * (SIZE / 2 * SIZE + x)) as usize;
        let pixel = &frame.image[start..start + 4];
        let reference = reference::wall(app, camera, &frame, x, blend);
        assert!(
            reference.abs_diff_eq(expected[i], 1e-6),
            "{reference:?} vs {:?}",
            expected[i]
        );
        ordered[i] = matches_colour(pixel, reference);
        eprintln!(
            "wall,eye={eye},x={x},pixel={pixel:?},ordered={}",
            ordered[i]
        );
        // Characterise the known limitation separately from unexpected errors.
        assert!(ordered[i] || (blend && matches_colour(pixel, behind)));
    }
    assert_eq!(ordered, [!blend, !blend, true]);
}

#[test]
#[ignore = "requires supervision, High and a linear 4x MSAA camera"]
fn intersecting_mesh() {
    let label = supervised_case();
    let mode = match label.as_str() {
        "wall-opaque" => AlphaMode::Opaque,
        "wall-blend" => AlphaMode::Blend,
        _ => panic!("expected wall-opaque or wall-blend"),
    };
    let (mut app, camera, actors) = correctness::coloured_arms();
    for (actor, z) in actors.into_iter().zip([2., -2.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .z = z;
    }
    supervision::admit(&mut app, &label).unwrap();
    sloping_wall(&mut app, mode);
    for eye in [12., -12.] {
        check_wall(&mut app, camera, eye, mode == AlphaMode::Blend);
    }
    driver::summary(&mut app, &label).unwrap();
}

#[test]
#[ignore = "requires supervision, vanilla models and a linear 4x MSAA camera"]
fn character_pair() {
    let label = supervised_case();
    assert_eq!(label, "character-pair");
    let mut app = setup(Path::Trial, false);
    let view = Transform::from_xyz(0., 28., 120.);
    let camera = camera(&mut app, view);
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    let actors = [single(&mut app), single(&mut app)];
    for (actor, z) in actors.into_iter().zip([24., -24.]) {
        app.world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(actor)
            .unwrap()
            .transform
            .translation
            .z = z;
    }
    ready(&mut app, Path::Trial, camera, 2);
    supervision::admit(&mut app, &label).unwrap();
    let frame = correctness::compare_half_opacity(&mut app, camera);
    let clip = app.world().get::<Camera>(camera).unwrap().clip_from_view();
    reference::pair(
        &frame,
        clip.project_point3(Vec3::NEG_Z * view.translation.z).z,
    );
    driver::summary(&mut app, &label).unwrap();
}
