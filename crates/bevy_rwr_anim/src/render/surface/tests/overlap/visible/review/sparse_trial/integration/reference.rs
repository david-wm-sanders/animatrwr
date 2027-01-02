//! Adapt supervised readbacks to the CPU reference for the wall and character pair.
use super::*;
use crate::render::surface::tests::transparency::{Hit, SAMPLES, Source, cloud_hits, composite};

pub(super) fn clouds(frame: &Evidence, pixel: UVec2, lane: u32) -> Vec<Hit> {
    cloud_hits(&frame.layout.words, &frame.winners, pixel, lane)
}

pub(super) fn wall_depth(clip: Mat4, eye: Transform, xy: Vec2) -> f32 {
    let ndc = (xy / UVec2::splat(SIZE).as_vec2() * 2. - Vec2::ONE) * Vec2::new(1., -1.);
    let ray = clip.inverse().project_point3(ndc.extend(1.));
    let wall = wall_transform();
    let normal = wall.rotation * Vec3::Z;
    let t = normal.dot(wall.translation - eye.translation) / normal.dot(eye.rotation * ray);
    assert!(t > 0.);
    let local =
        wall.rotation.inverse() * (eye.translation + eye.rotation * ray * t - wall.translation);
    assert!(local.truncate().abs().max_element() < 50.);
    clip.project_point3(ray * t).z
}

pub(super) fn wall(app: &App, camera: Entity, frame: &Evidence, x: u32, blend: bool) -> Vec3 {
    let clip = app.world().get::<Camera>(camera).unwrap().clip_from_view();
    let eye = *app.world().get::<Transform>(camera).unwrap();
    let pixel = UVec2::new(x, SIZE / 2);
    let mut sum = Vec4::ZERO;
    for (lane, offset) in SAMPLES.into_iter().enumerate() {
        let depth = wall_depth(clip, eye, pixel.as_vec2() + offset);
        let mut hits = clouds(frame, pixel, u32::try_from(lane).unwrap());
        let (scene, opaque) = if blend {
            hits.push(Hit::new(Source::Mesh(0, 0), depth, Vec3::ZERO, 0.5));
            (Vec3::Y.extend(1.), 0.)
        } else {
            (Vec3::ZERO.extend(1.), depth)
        };
        let colour = composite(scene, opaque, &mut hits);
        eprintln!(
            "reference,eye={},pixel={pixel:?},lane={lane},opaque={opaque},covered={hits:?},rgba={colour:?}",
            eye.translation.z
        );
        sum += colour;
    }
    (sum * 0.25).truncate()
}

pub(super) fn pair(frame: &Evidence, depth: f32) {
    // Put a virtual black pane at world z=0 between the two characters.
    // Check every fully shared pixel and log the closest one to the centre.
    let centre = UVec2::splat(SIZE / 2);
    let mut shared = 0;
    let mut positions = [0_usize; 3];
    let mut probe = None;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let pixel = UVec2::new(x, y);
            let mut samples = [0, 1, 2, 3].map(|lane| clouds(frame, pixel, lane));
            if !samples.iter().all(|hits| hits.len() == 2) {
                continue;
            }
            shared += 1;
            let mut colours = [Vec4::ZERO; 4];
            for (hits, colour) in samples.iter_mut().zip(&mut colours) {
                // Weight the two cloud colours independently. The black pane
                // halves each contribution behind it, including a depth tie.
                let [a, b] = hits[..] else { unreachable!() };
                let (near, far) = if a.depth > b.depth { (a, b) } else { (b, a) };
                let through = |hit: Hit| if hit.depth <= depth { 0.5 } else { 1. };
                let behind = through(far) * far.rgba.truncate() + 0.5 * (1. - far.rgba.w) * Vec3::Y;
                let expected = through(near) * near.rgba.truncate() + (1. - near.rgba.w) * behind;
                let ahead = usize::from(near.depth > depth) + usize::from(far.depth > depth);
                positions[ahead] += 1;
                hits.push(Hit::new(Source::Mesh(0, 0), depth, Vec3::ZERO, 0.5));
                *colour = composite(Vec3::Y.extend(1.), 0., hits);
                assert_eq!(hits[2 - ahead].source, Source::Mesh(0, 0));
                assert!(
                    colour.abs_diff_eq(expected.extend(1.), 1e-6),
                    "{pixel:?} {hits:?} {colour:?}"
                );
            }
            let distance = (pixel.as_ivec2() - centre.as_ivec2()).length_squared();
            if probe
                .as_ref()
                .is_none_or(|(best, _, _, _)| distance < *best)
            {
                probe = Some((distance, pixel, samples, colours));
            }
        }
    }
    eprintln!("pane,front_middle_rear={positions:?}");
    assert!(positions[1] > 0, "pane must pass between the characters");
    let (_, pixel, samples, colours) = probe.expect("full characters must overlap");
    for (lane, (hits, colour)) in samples.into_iter().zip(colours).enumerate() {
        eprintln!(
            "pair,eye=120,shared={shared},pixel={pixel:?},lane={lane},covered={hits:?},rgba={colour:?}"
        );
    }
}
