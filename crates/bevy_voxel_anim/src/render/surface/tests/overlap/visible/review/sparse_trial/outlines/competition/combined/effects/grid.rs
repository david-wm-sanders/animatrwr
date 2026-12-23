//! The grid is opaque. Reduce independently expanded owners by depth
//! before upload instead of allocating a full screen for every character.
use super::*;

pub(super) fn review(world: &World, surface: &Surface, reference: &Reference, near: f32) {
    let size = surface.layout.size;
    let main = audit::Snapshot::new(world, surface);
    let native = reference.samples(world, size, None);
    let mut walls = Vec::with_capacity(native.len());
    let mut body = Vec::with_capacity(native.len());
    for &[rgb, z, wall, _] in &native {
        walls.push(wall);
        body.push(if z == 0 {
            [0; 4]
        } else {
            [z, rgb, 1f32.to_bits(), BODY]
        });
    }
    let mut variants = [body.clone(), body.clone(), body];
    let mut marked = 0;
    for (owner, &rect) in surface.layout.words.iter().enumerate() {
        let (extent, layer, index) = crop(&main, size, rect, 7);
        let slim = Appearance {
            inner: 1,
            outer: 2,
            ..PLAIN
        };
        let wide = Appearance { outer: 4, ..slim };
        let selected = match owner % 31 {
            0 => Appearance {
                outer: 4,
                accent: Accent::Single,
                ..slim
            },
            8 => Appearance {
                outer: 7,
                accent: Accent::Double,
                ..slim
            },
            _ => slim,
        };
        marked += usize::from(selected != slim);
        let field = Field::new(&layer, extent, near, 1., Vec::new());
        for (frame, style) in variants.iter_mut().zip([slim, wide, selected]) {
            for (i, hit) in field.paint(style, false).into_iter().enumerate() {
                if matches!(hit[3], INNER | OUTER) {
                    let dst = &mut frame[index(i).2];
                    if hit[0] > dst[0] {
                        *dst = hit;
                    }
                }
            }
        }
    }
    eprintln!(
        "effects,{},{},{},{}",
        size.x,
        size.y,
        surface.layout.words.len(),
        marked
    );
    for (name, frame) in ["thin", "wide", "marked"].into_iter().zip(variants) {
        let mut rows = header(size, 1, &walls);
        rows.extend(frame);
        gpu::check(world, size, name, &rows, None);
    }
}

pub(super) fn crop(
    main: &audit::Snapshot,
    size: UVec2,
    rect: [u32; 8],
    pad: u32,
) -> (UVec2, Layer, impl Fn(usize) -> (u32, u32, usize)) {
    let [x, y, right, bottom, ..] = rect;
    let start = UVec2::new(x, y).saturating_sub(UVec2::splat(pad));
    let end = (UVec2::new(right, bottom) + UVec2::splat(pad)).min(size);
    let extent = end - start;
    let len = (extent.x * extent.y * 4) as usize;
    let index = move |i: usize| {
        let p = u32::try_from(i / 4).unwrap();
        let col = start.x + p % extent.x;
        let row = start.y + p / extent.x;
        (col, row, ((row * size.x + col) * 4) as usize + i % 4)
    };
    let mut layer = vec![[0; 3]; len];
    for (i, hit) in layer.iter_mut().enumerate() {
        let (col, row, _) = index(i);
        if (x..right).contains(&col)
            && (y..bottom).contains(&row)
            && let Some(sample) = main.at(rect, col, row, u32::try_from(i % 4).unwrap())
        {
            hit[0] = sample.depth.to_bits();
        }
    }
    (extent, layer, index)
}
