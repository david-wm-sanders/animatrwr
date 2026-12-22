//! Linear, reverse-Z reference for the offscreen mesh and cloud trials.
//! Each invocation covers one sample. Mesh fragments arrive individually,
//! while each cloud has already selected its own winning point or outline.
use super::*;

// At equal depth, draw clouds first, then panes. A larger stable draw
// ordinal (then primitive ordinal) composites on top, regardless of arrival.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Cloud(usize),
    Mesh(u32, u32),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Hit {
    pub(super) source: Source,
    pub(super) depth: f32,
    pub(super) rgba: Vec4,
}

impl Hit {
    pub(super) fn new(source: Source, depth: f32, rgb: Vec3, alpha: f32) -> Self {
        assert!((0.0..=1.0).contains(&depth));
        assert!((0.0..=1.0).contains(&alpha) && rgb.is_finite());
        Self {
            source,
            depth,
            rgba: rgb.extend(1.) * alpha,
        }
    }
}

pub(super) fn composite(scene: Vec4, opaque_depth: f32, hits: &mut [Hit]) -> Vec4 {
    hits.sort_by(|a, b| {
        a.depth
            .partial_cmp(&b.depth)
            .unwrap()
            .then(a.source.cmp(&b.source))
    });
    hits.iter()
        .filter(|hit| hit.depth >= opaque_depth)
        .fold(scene, |back, hit| hit.rgba + (1. - hit.rgba.w) * back)
}

// The dense readback is taken before the GPU compositor sorts or blends.
// Keep a zero-alpha winner. There is no second lookup into the same cloud.
pub(super) fn clouds(frame: &Evidence, pixel: UVec2, lane: u32) -> Vec<Hit> {
    let UVec2 { x, y } = pixel;
    let mut hits = Vec::new();
    for (draw, &[x0, y0, x1, y1, _, _, base, _]) in frame.layout.words.iter().enumerate() {
        if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
            continue;
        }
        let index = base + 4 * ((y - y0) * (x1 - x0) + x - x0) + lane;
        let [depth, colour, alpha, _] = frame.winners[index as usize];
        let depth = f32::from_bits(depth);
        if depth < 0. {
            continue;
        }
        let [r, g, b, _] = colour.to_le_bytes().map(f32::from);
        hits.push(Hit::new(
            Source::Cloud(draw),
            depth,
            Vec3::new(r, g, b) / 255.,
            f32::from_bits(alpha),
        ));
    }
    hits
}

// Nominal 4x locations for the analytical fixtures. Stage 2 must verify
// hardware sample locations before comparing individual mesh fragments.
pub(super) const SAMPLES: [Vec2; 4] = [
    Vec2::new(0.375, 0.125),
    Vec2::new(0.875, 0.375),
    Vec2::new(0.125, 0.625),
    Vec2::new(0.625, 0.875),
];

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

#[test]
fn crossing_panes_and_subpixel_edge() {
    let green = Vec3::Y.extend(1.);
    let mut sum = Vec4::ZERO;
    for (lane, offset) in SAMPLES.into_iter().enumerate() {
        // Two planes cross at x=0.5. The blue pane ends at y=0.5.
        let red = Hit::new(Source::Mesh(0, 0), offset.x, Vec3::X, 0.5);
        let blue = Hit::new(Source::Mesh(1, 0), 1. - offset.x, Vec3::Z, 0.5);
        let mut hits = vec![red];
        if offset.y < 0.5 {
            hits.push(blue);
        }
        let colour = composite(green, 0., &mut hits);
        let expected = match lane {
            0 => Vec4::new(0.25, 0.25, 0.5, 1.),
            1 => Vec4::new(0.5, 0.25, 0.25, 1.),
            _ => Vec4::new(0.5, 0.5, 0., 1.),
        };
        assert_eq!(colour, expected);
        sum += colour;
    }
    assert_eq!(sum * 0.25, Vec4::new(0.4375, 0.375, 0.1875, 1.));
}

#[test]
fn ties_use_draw_and_primitive_order_after_opaque_rejection() {
    let cloud = Hit::new(Source::Cloud(0), 0.5, Vec3::X, 0.5);
    let a = Hit::new(Source::Mesh(0, 0), 0.5, Vec3::Y, 0.5);
    let b = Hit::new(Source::Mesh(0, 1), 0.5, Vec3::Z, 0.5);
    let hidden = Hit::new(Source::Mesh(1, 0), 0.4, Vec3::ONE, 1.);
    let clear = Hit::new(Source::Cloud(1), 0.9, Vec3::ONE, 0.);
    let mut hits = [a, hidden, cloud, b, clear];
    let expected = Vec4::new(0.125, 0.25, 0.5, 0.875);
    assert_eq!(composite(Vec4::ZERO, 0.5, &mut hits), expected);
    hits.reverse();
    assert_eq!(composite(Vec4::ZERO, 0.5, &mut hits), expected);
}
