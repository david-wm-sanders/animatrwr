//! Plan 25's dense surface reference. Keep the historical per-hit distance
//! ramp independent of the viewer's whole-character camera fade.
use bevy::prelude::Vec4;

pub(in crate::render) const DECODE: &str = include_str!("surface/slots.wesl");

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(in crate::render) struct Hit {
    pub(in crate::render) depth: f32,
    pub(in crate::render) rgba: u32,
    pub(in crate::render) height: f32,
    pub(in crate::render) distance: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(in crate::render) struct DepthOwner {
    pub(in crate::render) depth: f32,
    pub(in crate::render) owner: u32,
}

impl DepthOwner {
    // Owners interleave main and outline. Candidate records group by layer.
    pub(in crate::render) fn rank(self, count: u32) -> u32 {
        if self.owner == 0 {
            assert_eq!(self.depth, -1.);
            return 0;
        }
        assert!((0.0..=1.0).contains(&self.depth));
        let id = self.owner - 1;
        assert!(id / 2 < count);
        1 + id / 2 + (id & 1) * count
    }
}

pub(in crate::render) fn sweep(t: f32) -> Effect {
    // Five seconds each way, with 250 ms acceleration and braking.
    let ramp = t.min(5. - t);
    let d = if ramp < 0.25 {
        2. * ramp * ramp
    } else {
        ramp - 0.125
    };
    let u = if t <= 2.5 { d / 4.75 } else { 1. - d / 4.75 };
    [1., 232. * u - 6., 165., 0.]
}

// Independent linear-light reference, before conversion to straight sRGB.
pub(in crate::render) type Effect = [f32; 4];
pub(in crate::render) const SOLID: Effect = [1., 0., 0., 0.];
pub(in crate::render) const OFF: Effect = [0.; 4];
pub(in crate::render) const HALF: Effect = [0.5, 0., 0., 0.];
pub(in crate::render) const NEAR: Effect = [1., 0., 0., 1.];

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(in crate::render) fn shade(hit: Hit, [alpha, edge, band, near]: Effect) -> Vec4 {
    let colour = Vec4::from_array(hit.rgba.to_le_bytes().map(f32::from)) / 255.;
    let mut opacity = alpha * colour.w;
    if band > 0. {
        opacity *= smooth((edge - hit.height) / band);
    }
    if near > 0. {
        opacity *= smooth((hit.distance - 2.) / 6.);
    }
    colour.truncate().extend(1.) * opacity
}

pub(in crate::render) fn compose(a: &[Hit], b: &[Hit], fx: [Effect; 2]) -> Vec<Vec4> {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .map(|(left, right)| {
            let mut sum = Vec4::ZERO;
            for (&x, &y) in left.iter().zip(right) {
                let (a, b) = (shade(x, fx[0]), shade(y, fx[1]));
                sum += if x.depth > y.depth {
                    a + b * (1. - a.w)
                } else {
                    b + a * (1. - b.w)
                };
            }
            sum * 0.25
        })
        .collect()
}
