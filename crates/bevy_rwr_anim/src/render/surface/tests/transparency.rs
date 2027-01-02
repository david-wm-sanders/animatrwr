//! CPU reference for one reverse-Z sample shared by meshes and voxel clouds.
//! Composite in linear light with premultiplied colours, from far to near.
use super::visibility::coverage::Winner;
use bevy::prelude::*;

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
pub(super) fn cloud_hits(
    regions: &[[u32; 8]],
    winners: &[Winner],
    pixel: UVec2,
    lane: u32,
) -> Vec<Hit> {
    let UVec2 { x, y } = pixel;
    let mut hits = Vec::new();
    for (draw, &[x0, y0, x1, y1, _, _, base, _]) in regions.iter().enumerate() {
        if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
            continue;
        }
        let index = base + 4 * ((y - y0) * (x1 - x0) + x - x0) + lane;
        let [depth, colour, alpha, _] = winners[index as usize];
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

// Nominal 4x MSAA offsets in pixels for the analytical fixtures.
pub(super) const SAMPLES: [Vec2; 4] = [
    Vec2::new(0.375, 0.125),
    Vec2::new(0.875, 0.375),
    Vec2::new(0.125, 0.625),
    Vec2::new(0.625, 0.875),
];

#[test]
fn cloud_hits_preserve_draw_order_and_transparent_winners() {
    // The last lane of pixel (3, 2) is shared by two offset rectangles.
    let regions = [[2, 1, 4, 3, 0, 0, 0, 0], [3, 2, 4, 3, 0, 0, 16, 0]];
    let mut winners = [[(-1_f32).to_bits(), 0, 0, 0]; 20];
    winners[15] = [0.75_f32.to_bits(), 255, 0, 0];
    winners[19] = [0, 255 << 16, 0.5_f32.to_bits(), 0];

    let pixel = UVec2::new(3, 2);
    assert!(cloud_hits(&regions, &winners, pixel, 2).is_empty());
    assert!(cloud_hits(&regions, &winners, pixel + UVec2::X, 3).is_empty());
    let mut hits = cloud_hits(&regions, &winners, pixel, 3);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].source, Source::Cloud(0));
    assert_eq!(hits[0].rgba, Vec4::ZERO);
    assert_eq!(hits[1].source, Source::Cloud(1));
    assert_eq!(hits[1].depth, 0.);
    assert_eq!(
        composite(Vec4::ZERO, 0., &mut hits),
        Vec4::new(0., 0., 0.5, 0.5)
    );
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
