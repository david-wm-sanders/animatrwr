//! Compare isolated winners with the final resolved frame. Keep the
//! analytical three-position checks independent of the GPU pages.
mod bins;
mod lists;
mod panes;
mod stored;
use super::*;
use bevy::prelude::{AlphaMode, Mut};

fn ghosts(app: &App, cam: Entity) -> &Ghosts {
    app.sub_app(RenderApp)
        .world()
        .get::<Ghosts>(render_id(app, cam))
        .unwrap()
}

fn change(app: &mut App, cam: Entity) -> Mut<'_, Ghosts> {
    let id = render_id(app, cam);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .get_mut::<Ghosts>(id)
        .unwrap()
}

fn shot(app: &mut App, cam: Entity, mixed: bool) -> Vec<u8> {
    app.update();
    let image = screenshot(app, cam);
    // Repeat mixed fixtures with D.1 scheduling, outside the timed windows.
    if mixed && ghosts(app, cam).bounded {
        change(app, cam).bounded = false;
        let control = screenshot(app, cam);
        assert!(ghosts(app, cam).mixed.load(Ordering::Relaxed));
        assert!(control == image, "bounded compositor changed a mixed frame");
        change(app, cam).bounded = true;
        app.update();
    }
    stored::demand::compare(app, cam, &image, mixed);
    let pair = ghosts(app, cam);
    assert_eq!(pair.mixed.load(Ordering::Relaxed), mixed);
    assert!(pair.pending.lock().unwrap().is_none());
    if mixed {
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
            Some(Ok(()))
        );
    }
    image
}

fn pane(app: &mut App, at: Transform, mode: AlphaMode) -> Entity {
    let w = app.world_mut();
    let mesh = w
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(100., 100.));
    let material = w
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::linear_rgba(
                0.,
                0.,
                0.,
                if mode == AlphaMode::Blend { 0.5 } else { 1. },
            ),
            alpha_mode: mode,
            unlit: true,
            cull_mode: None,
            ..default()
        });
    let mut entity = w.spawn((Mesh3d(mesh), MeshMaterial3d(material), at));
    if mode == AlphaMode::Blend {
        entity.insert(MsaaOitParticipant);
    }
    entity.id()
}

fn wait_mixed(app: &mut App, cam: Entity) {
    update_until(app, |a| {
        ghosts(a, cam).mixed.load(Ordering::Relaxed)
            && a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
    });
}

fn address(pixel: usize, lane: usize) -> usize {
    let x = pixel % 256;
    let y = pixel / 256;
    ((y / 8 * 32 + x / 8) * 64 + y % 8 * 8 + x % 8) * 4 + lane
}

fn check_pixel(image: &[u8], pixel: usize, expected: Vec3) -> u8 {
    let expected =
        bevy::color::Srgba::from(LinearRgba::new(expected.x, expected.y, expected.z, 1.))
            .to_u8_array();
    let actual = &image[pixel * 4..pixel * 4 + 4];
    let delta = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| a.abs_diff(b))
        .max()
        .unwrap();
    assert!(
        delta <= 2,
        "pixel {pixel} got {actual:?}, expected {expected:?}"
    );
    delta
}

// Uniform green background, with an optional parallel black pane. At each
// sample sort the two private surfaces and the plane analytically. The
// reference reads every saved pixel, including the exterior outline.
fn compare(app: &App, cam: Entity, image: &[u8], plane: Option<f32>) {
    compare_coverage(app, cam, image, plane, false);
}

fn compare_coverage(app: &App, cam: Entity, image: &[u8], plane: Option<f32>, half_pane: bool) {
    let pair = ghosts(app, cam);
    let gpu = &app
        .sub_app(RenderApp)
        .world()
        .resource::<Host>()
        .pipes
        .renderer
        .gpu;
    let pages = pair
        .states
        .each_ref()
        .map(|s| words::<Pair>(gpu, &s.runner.stream.saved));
    let eye = app.world().get::<Transform>(cam).unwrap().translation.z;
    let clip = app.world().get::<BevyCamera>(cam).unwrap().clip_from_view();
    let glass = plane.map(|z| clip.project_point3(Vec3::NEG_Z * (eye - z).abs()).z);
    let mut shared = 0;
    let mut ink = 0;
    let mut ties = 0;
    let mut error = 0;
    // One bit per producer kind in each of Plan 37's 16x16 mesh tiles.
    let mut coverage = [0u8; 256];
    let mut nearer = [0; 2];
    for pixel in 0..image.len() / 4 {
        let mut sum = Vec3::ZERO;
        let occupied = &mut coverage[(pixel / 256 / 16) * 16 + pixel % 256 / 16];
        let mesh_depth = glass.filter(|_| !half_pane || (pixel % 256 < 128) == (eye > 0.));
        if mesh_depth.is_some() {
            *occupied |= 1;
        }
        for lane in 0..4 {
            let slot = address(pixel, lane);
            let mut hits = pages.each_ref().map(|p| p[slot]);
            if hits.iter().all(|h| h[1] != 0) && hits[0][0] != hits[1][0] {
                nearer[usize::from(hits[1][0] > hits[0][0])] += 1;
            }
            // Positive reverse-Z bit patterns have the same unsigned order.
            if hits[0][0] > hits[1][0] {
                hits.swap(0, 1);
            }
            if hits.iter().all(|hit| hit[1] != 0) {
                shared += 1;
                ties += usize::from(hits[0][0] == hits[1][0]);
            }
            let mut rgb = Vec3::Y;
            let mut pending = mesh_depth;
            for [depth, rgba] in hits {
                if rgba == 0 {
                    continue;
                }
                if pending.is_some_and(|z| z < f32::from_bits(depth)) {
                    rgb *= 0.5;
                    pending = None;
                }
                *occupied |= 2;
                let colour = Vec4::from_array(rgba.to_le_bytes().map(f32::from)).truncate() / 255.;
                ink += usize::from(colour == Vec3::ZERO);
                rgb = rgb.midpoint(colour);
            }
            if pending.is_some() {
                rgb *= 0.5;
            }
            sum += rgb;
        }
        error = error.max(check_pixel(image, pixel, sum * 0.25));
    }
    eprintln!("pair,{eye},{plane:?},shared={shared},ties={ties},ink={ink},max={error}");
    assert!(shared > 100 && ink > 100);
    if half_pane {
        let mut histogram = [0; 4];
        for mask in coverage {
            histogram[usize::from(mask)] += 1;
        }
        let counts = &histogram[1..];
        eprintln!("half_pane,mesh_cloud_mixed={counts:?},nearer={nearer:?}");
        assert!(counts.iter().all(|&n| n > 0));
        assert!(
            nearer.into_iter().all(|n| n > 0),
            "expected crossing surfaces"
        );
    }
    if pair.positions[0] == pair.positions[1] {
        assert_eq!(shared, ties);
    }
}

fn controls(app: &mut App, cam: Entity) {
    for z in [12., -12.] {
        app.world_mut().entity_mut(cam).insert(eye(z));
        let image = shot(app, cam, false);
        compare(app, cam, &image, None);
        let expected = if z > 0. {
            Vec3::new(0.5, 0.25, 0.25)
        } else {
            Vec3::new(0.25, 0.25, 0.5)
        };
        check_pixel(&image, 128 * 256 + 128, expected);
    }
    app.world_mut().entity_mut(cam).insert(eye(12.));
    change(app, cam).positions = [Vec3::ZERO; 2];
    let tied = shot(app, cam, false);
    compare(app, cam, &tied, None);
    check_pixel(&tied, 128 * 256 + 128, Vec3::new(0.25, 0.25, 0.5));
    change(app, cam).positions = [Vec3::Z * 2., Vec3::NEG_Z * 2.];
}

fn moving(app: &mut App, cam: Entity) {
    let glass = pane(app, Transform::IDENTITY, AlphaMode::Blend);
    wait_mixed(app, cam);
    change(app, cam).positions = [Vec3::ZERO; 2];
    let tied = shot(app, cam, true);
    compare(app, cam, &tied, Some(0.));
    change(app, cam).positions = [Vec3::Z * 2., Vec3::NEG_Z * 2.];
    for z in [-5., 0., 5., -5.] {
        app.world_mut()
            .entity_mut(glass)
            .insert(Transform::from_xyz(0., 1., z));
        let image = shot(app, cam, true);
        compare(app, cam, &image, Some(z));
    }
    for time in [0.5, 1., 0.] {
        let mut pair = change(app, cam);
        pair.time = time;
        pair.positions[0].x = time;
        let image = shot(app, cam, true);
        compare(app, cam, &image, Some(-5.));
    }
    app.world_mut().despawn(glass);
}

fn slope(app: &mut App, cam: Entity) {
    let tilt =
        Transform::from_xyz(0., 1., 0.).with_rotation(Quat::from_rotation_y(80_f32.to_radians()));
    for blend in [true, false] {
        let glass = pane(
            app,
            tilt,
            if blend {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
        );
        if blend {
            wait_mixed(app, cam);
        } else {
            ready(app, cam, |image| image[1] == 0);
        }
        for z in [12., -12.] {
            app.world_mut().entity_mut(cam).insert(eye(z));
            let image = shot(app, cam, blend);
            let (near, far) = if z > 0. {
                (Vec3::X, Vec3::Z)
            } else {
                (Vec3::Z, Vec3::X)
            };
            // The black pane crosses in front of both arms, between them,
            // then behind both. One object-wide sort cannot represent this.
            let expected = if blend {
                let bg = Vec3::Y * 0.125;
                [
                    near * 0.25 + far * 0.125 + bg,
                    near * 0.5 + far * 0.125 + bg,
                    near * 0.5 + far * 0.25 + bg,
                ]
            } else {
                [Vec3::ZERO, near * 0.5, near * 0.5 + far * 0.25]
            };
            for (x, rgb) in [102, 128, 154].into_iter().zip(expected) {
                let p = 128 * 256 + x;
                check_pixel(&image, p, rgb);
                eprintln!(
                    "intersection,{blend},{z},{x},{:?}",
                    &image[p * 4..p * 4 + 4]
                );
            }
        }
        app.world_mut().despawn(glass);
    }
}

// The pane ends exactly at the middle tile boundary. The left/right
// coverage reverses with the camera, while the two posed models intersect.
fn characters(app: &mut App, cam: Entity) {
    let path = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
        .join("media/packages/vanilla/models/soldier_agent_female.xml");
    let agent =
        bevy_rwr_assets::parse_voxel_model(&std::fs::read_to_string(path).unwrap()).unwrap();
    let id = render_id(app, cam);
    let world = app.sub_app(RenderApp).world();
    let host = world.resource::<Host>();
    let key = ghosts(app, cam).states[0].key;
    let models = [host.model.clone(), agent];
    let origins = models.each_ref().map(|model| -model.rest_pose_center);
    let states = models.map(|model| {
        State::for_model(
            host,
            key,
            review(world.get::<ExtractedView>(id).unwrap()),
            model,
            host.clip.clone(),
        )
    });
    {
        let mut pair = change(app, cam);
        pair.states = states;
        pair.positions = origins;
        pair.positions[0].x -= 2.;
        pair.positions[1].x += 2.;
    }
    let z = 0.37;
    app.world_mut().entity_mut(cam).insert(eye(100.));
    let glass = pane(app, Transform::from_xyz(-50., 1., z), AlphaMode::Blend);
    wait_mixed(app, cam);
    for distance in [100., -100.] {
        app.world_mut().entity_mut(cam).insert(eye(distance));
        for time in [0.1, 0.2] {
            change(app, cam).time = time;
            let image = shot(app, cam, true);
            compare_coverage(app, cam, &image, Some(z), true);
        }
    }
    app.world_mut().despawn(glass);
}

#[test]
#[ignore = "Requires the supervised GPU harness and installed vanilla assets"]
fn verify_bevy_ghosts() {
    configured_case(setup, |app| {
        let cam = camera_pair(app);
        controls(app, cam);
        moving(app, cam);
        slope(app, cam);
        characters(app, cam);
    });
}
