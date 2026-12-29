//! Compare two camera-relative widths on identical frozen opaque surfaces.
//! Only the black masks vary. Store their sparse support for offline sliders.
use super::*;
use crate::{SkinnedUniforms, components::VoxelModelRef};

pub(in super::super::super::super) use crate::render::surface::tests::outlines::coverage;
use crate::render::surface::tests::outlines::{Projection, Rule, shell};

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
