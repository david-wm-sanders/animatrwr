//! Per-view reference fields. Only the appearance row changes between
//! previews, so a photographed pose and a live pose can share geometry.
use super::*;

const WHITE: u32 = 0xff_ff_ff_ff;
pub(super) const RED: u32 = 0xff_04_04_ff;
pub(super) const CYAN: u32 = 0xff_ff_c8_20;
pub(super) const AMBER: u32 = 0xff_03_70_ff;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Accent {
    None,
    Pulse(f32),
    Ring(f32),
    Reveal(f32),
    Impact {
        centre: Vec3,
        radius: f32,
        strength: f32,
    },
    Single,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Appearance {
    pub(super) inner: u32,
    pub(super) outer: u32,
    pub(super) inner_colour: u32,
    pub(super) outer_colour: u32,
    pub(super) glow: f32,
    pub(super) opacity: f32,
    pub(super) accent: Accent,
}

pub(super) const PLAIN: Appearance = Appearance {
    inner: 2,
    outer: 2,
    inner_colour: 0,
    outer_colour: 0,
    glow: 0.,
    opacity: 1.,
    accent: Accent::None,
};

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn tint(source: u32, amount: f32) -> u32 {
    let rgb = source.to_le_bytes().map(f32::from);
    let mix = Vec3::from_array([rgb[0], rgb[1], rgb[2]]).lerp(Vec3::new(255., 4., 4.), amount);
    let bytes = mix.round().as_uvec3();
    bytes.x | bytes.y << 8 | bytes.z << 16 | 0xff00_0000
}

pub(super) struct Field<'a> {
    layer: &'a Layer,
    nearest: Vec<(u32, usize)>,
    quadratic: Vec<f32>,
    size: UVec2,
    near: f32,
    focal: f32,
}

impl<'a> Field<'a> {
    pub(super) fn new(
        layer: &'a Layer,
        size: UVec2,
        near: f32,
        focal: f32,
        quadratic: Vec<f32>,
    ) -> Self {
        // Keep the maximum radius for every preview. For a 1 px square
        // the eligible subset of the 2 px search is exactly d^2 <= 2.
        let nearest = seeds(
            layer,
            size,
            near,
            Style {
                inner: 2,
                outer: 4,
                glow: true,
                opacity: 1.,
                edge: 0,
            },
        );
        Self {
            layer,
            nearest,
            quadratic,
            size,
            near,
            focal,
        }
    }

    // View-space positions are relative to the centre of this fixed crop,
    // with positive Y up. Effects follow the source even on outline samples.
    pub(super) fn position(&self, i: usize) -> Vec3 {
        let pixel = u32::try_from(i / 4).unwrap();
        let p = UVec2::new(pixel % self.size.x, pixel / self.size.x).as_vec2() + Vec2::splat(0.5)
            - 0.5 * self.size.as_vec2();
        let z = self.near / f32::from_bits(self.layer[i][0]);
        (p * Vec2::new(1., -1.) * (z / self.focal)).extend(-z)
    }

    pub(super) fn paint(&self, style: Appearance, quadratic: bool) -> Vec<Hit> {
        assert!(style.inner <= 2 && style.outer <= 16);
        self.nearest
            .iter()
            .enumerate()
            .map(|(i, &(d2, j))| {
                let occupied = self.layer[i][0] != 0;
                let internal = occupied && d2 <= 2 * style.inner * style.inner;
                let source = if occupied && !internal { i } else { j };
                if !occupied && d2 == u32::MAX {
                    return [0; 4];
                }
                let [depth, colour, _] = self.layer[source];
                let mut opacity = style.opacity * fade(self.near / f32::from_bits(depth));
                let (mut rgb, kind) = if internal {
                    (style.inner_colour, INNER)
                } else if occupied {
                    (colour, BODY)
                } else if d2 <= style.outer * style.outer {
                    (style.outer_colour, OUTER)
                } else {
                    // Constant tint commutes with linear filtering. Each owner
                    // blurs its own alpha before colour() premultiplies the tint.
                    let weight = if quadratic {
                        self.quadratic[i]
                    } else {
                        f32::from_bits(self.layer[i][2])
                    };
                    opacity *= style.glow * weight;
                    (style.outer_colour, HALO)
                };
                match style.accent {
                    Accent::Pulse(t) if kind == BODY => rgb = tint(rgb, 0.38 * t),
                    Accent::Impact {
                        centre,
                        radius,
                        strength,
                    } if kind == BODY => {
                        let distance = centre.distance(self.position(source));
                        rgb = tint(rgb, strength * smooth(1. - distance / radius));
                    }
                    Accent::Reveal(t) => {
                        let height = self.position(source).y / 55. + 0.5;
                        opacity *= smooth((4.2 * smooth(t) - 0.1 - height) / 3.);
                    }
                    Accent::Ring(radius) if kind == HALO => {
                        let distance = f32::from(u16::try_from(d2).unwrap()).sqrt();
                        opacity = style.opacity
                            * fade(self.near / f32::from_bits(depth))
                            * (1. - smooth((distance - radius).abs() / 1.5));
                    }
                    // Two-tone rings retain a dark and a light edge on either
                    // background. The pattern identifies the team.
                    Accent::Single | Accent::Double if !occupied => {
                        if d2 > style.outer * style.outer {
                            return [0; 4];
                        }
                        let white = if style.accent == Accent::Single {
                            d2 > 4
                        } else {
                            (2..=9).contains(&d2) || d2 > 25
                        };
                        rgb = if white { WHITE } else { 0 };
                    }
                    _ => {}
                }
                if opacity <= 0. {
                    return [0; 4];
                }
                [depth, rgb, opacity.to_bits(), kind]
            })
            .collect()
    }
}
