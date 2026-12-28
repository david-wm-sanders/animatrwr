//! Compare two camera-relative widths on identical frozen opaque surfaces.
//! Only the black masks vary. Store their sparse support for offline sliders.
use super::*;
use crate::{SkinnedUniforms, components::VoxelModelRef};

#[derive(Clone, Copy)]
struct Projection {
    height: f32,
    point: f32,
    depth: f32,
}

impl Projection {
    fn measure(app: &App, view: &ExtractedView, draw: Entity) -> Self {
        let world = app.world();
        let render = app.sub_app(RenderApp).world();
        let child = render.get::<MainEntity>(draw).unwrap().id();
        let entity = root(world, render, draw);
        let transform = world.get::<GlobalTransform>(child).unwrap();
        let id = &world.get::<VoxelModelRef>(entity).unwrap().0;
        let model = world.resource::<Assets<VoxelModelAsset>>().get(id).unwrap();
        let (lo, hi) = model
            .points
            .iter()
            .map(|p| p.position.as_vec3().y)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), y| {
                (lo.min(y), hi.max(y))
            });
        // Include a full voxel cell. Use object scale for the model only.
        // The shader adds its quad in world space after the object transform.
        let height = (hi - lo + 1.) * transform.affine().matrix3.y_axis.length();
        let packed = world
            .get::<SkinnedUniforms>(child)
            .unwrap()
            .dimensions()
            .unwrap()
            .packed_widths();
        let point = half::f16::from_bits(u16::try_from(packed & 0xffff).unwrap()).to_f32() * 0.1;
        let centre = transform.transform_point(model.rest_pose_center);
        let depth = -view
            .world_from_view
            .to_matrix()
            .inverse()
            .transform_point3(centre)
            .z;
        assert!(depth > 0. && height > 0. && point > 0.);
        let focal =
            view.clip_from_view.y_axis.y * f32::from(u16::try_from(view.viewport.w).unwrap()) * 0.5;
        let scale = focal / depth;
        Self {
            height: height * scale,
            point: point * scale,
            depth,
        }
    }
}

#[derive(Clone, Copy)]
enum Rule {
    Height,
    Point,
}

impl Rule {
    fn widths(self, p: Projection) -> [f32; 2] {
        let outer = match self {
            Self::Height => (0.006 * p.height).clamp(1., 4.),
            Self::Point => crate::render::standard::outline_width(p.point),
        };
        [outer * 0.5, outer]
    }
}

// Interpolate the two complete masks bracketing the requested radius.
// The first shell of the interior is a 3x3 square (including diagonals).
fn shell(inside: bool, d2: u32) -> Option<u32> {
    match (inside, d2) {
        (true, 1..=2) | (false, 1) => Some(1),
        (true, 3..=8) | (false, 2..=4) => Some(2),
        (false, 5..=9) => Some(3),
        (false, 10..=16) => Some(4),
        _ => None,
    }
}

pub(in super::super::super::super) fn coverage(width: f32, radius: u32) -> f32 {
    (width + 1. - f32::from(u8::try_from(radius).unwrap())).clamp(0., 1.)
}

type Tap = [u32; 4]; // screen sample, draw, internal/external, shell

pub(in super::super::super::super) fn widths(app: &App) -> Vec<f32> {
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let view = world.get::<ExtractedView>(route.view).unwrap();
    route
        .draws
        .iter()
        .map(|&(draw, _)| Rule::Point.widths(Projection::measure(app, view, draw))[1])
        .collect()
}

pub(in super::super::super::super) fn contours(
    surface: &Surface,
    main: &audit::Snapshot,
    near: f32,
    native: &[[u32; 4]],
    precise: bool,
) -> Vec<Tap> {
    let size = surface.layout.size;
    let mut taps = Vec::new();
    for (draw, &rect) in surface.layout.words.iter().enumerate() {
        let (extent, layer, index) = grid::crop(main, size, rect, 4);
        let search = Style {
            inner: 2,
            outer: 4,
            glow: false,
            opacity: 1.,
            edge: 0,
        };
        for (i, (d2, src)) in seed_search(&layer, extent, near, search, precise)
            .into_iter()
            .enumerate()
        {
            let inside = layer[i][0] != 0;
            let Some(radius) = shell(inside, d2) else {
                continue;
            };
            let (_, _, lane) = index(i);
            // Keep each eligible owner so changing the width in the review
            // cannot erase a narrower, deeper edge by accident.
            if layer[src][0] > native[lane][1] {
                taps.push([
                    u32::try_from(lane).unwrap(),
                    u32::try_from(draw).unwrap(),
                    u32::from(!inside),
                    radius,
                ]);
            }
        }
    }
    taps
}

fn compare(
    world: &World,
    size: UVec2,
    native: &[[u32; 4]],
    taps: &[Tap],
    name: &str,
    widths: &[[f32; 2]],
) {
    let count = native.len();
    let mut rows = header(size, 2, &vec![0; count]);
    for &[rgb, z, wall, _] in native {
        assert_eq!(wall, 0, "distance fixtures have no opaque occluders");
        rows.push(if z == 0 {
            [0; 4]
        } else {
            [z, rgb, 1f32.to_bits(), BODY]
        });
    }
    rows.resize(1 + 3 * count, [0; 4]);
    // All eligible lines are black and in front of the winning body.
    // Their transmittances multiply, so the combined mask needs one slot.
    for &[i, owner, channel, radius] in taps {
        let alpha = coverage(widths[owner as usize][channel as usize], radius);
        if alpha > 0. {
            let dst = &mut rows[1 + 2 * count + i as usize];
            let prior = f32::from_bits(dst[2]);
            *dst = [
                1f32.to_bits(),
                0,
                (prior + (1. - prior) * alpha).to_bits(),
                OUTER,
            ];
        }
    }
    let visible = rows[1 + 2 * count..]
        .iter()
        .filter(|hit| hit[0] != 0)
        .count();
    let lo = widths.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
    let hi = widths.iter().map(|v| v[1]).fold(0., f32::max);
    eprintln!("scaling,{name},{lo},{hi},{visible}");
    gpu::check(world, size, name, &rows, None);
}

pub(super) fn review(app: &App, surface: &Surface, reference: &Reference) {
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let view = world.get::<ExtractedView>(route.view).unwrap();
    let size = surface.layout.size;
    let main = audit::Snapshot::new(world, surface);
    let native = reference.samples(world, size, None);
    let projections: Vec<_> = route
        .draws
        .iter()
        .map(|&(draw, _)| Projection::measure(app, view, draw))
        .collect();
    let taps = contours(surface, &main, view.clip_from_view.w_axis.z, &native, false);
    let body: Vec<_> = native
        .iter()
        .enumerate()
        .filter(|(_, p)| p[1] != 0)
        .map(|(i, p)| [u32::try_from(i).unwrap(), p[0]])
        .collect();
    let params: Vec<_> = projections
        .iter()
        .map(|p| [p.height, p.point, p.depth])
        .collect();
    assert!(!taps.is_empty() && !body.is_empty());
    eprintln!(
        "distance,{},{},{},{},{}",
        size.x,
        size.y,
        params.len(),
        body.len(),
        taps.len()
    );
    save("projection", bytemuck::cast_slice(&params));
    save("body", bytemuck::cast_slice(&body));
    save("taps", bytemuck::cast_slice(&taps));
    for (name, rule) in [("height", Rule::Height), ("point", Rule::Point)] {
        let widths: Vec<_> = projections.iter().map(|&p| rule.widths(p)).collect();
        compare(world, size, &native, &taps, name, &widths);
    }
}

#[test]
fn fractional_lines_preserve_integer_masks_and_the_far_floor() {
    assert_eq!(shell(true, 2), Some(1));
    assert_eq!(shell(false, 2), Some(2));
    assert_eq!(shell(false, 16), Some(4));
    assert_eq!(shell(false, 17), None);
    assert_eq!(coverage(1., 2), 0.);
    assert_eq!(coverage(2., 2), 1.);
    let mut pose = Projection {
        height: 10.,
        point: 0.3,
        depth: 1000.,
    };
    for rule in [Rule::Height, Rule::Point] {
        let [inner, outer] = rule.widths(pose);
        assert_eq!([inner, outer], [0.5, 1.]);
        assert_eq!(coverage(inner, 1), 0.5);
        assert_eq!(coverage(outer, 1), 1.);
        assert_eq!(coverage(outer, 2), 0.);
    }
    pose.point = 5.;
    assert_eq!(coverage(Rule::Point.widths(pose)[1], 2), 0.25);
    pose.height = 750.;
    pose.point = 12.;
    assert_eq!(Rule::Height.widths(pose), [2., 4.]);
    assert_eq!(Rule::Point.widths(pose), [1.5, 3.]);
}
