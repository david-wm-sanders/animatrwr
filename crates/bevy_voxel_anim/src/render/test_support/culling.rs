//! Independent camera, visibility and reverse-Z references for the Plan 25 trials.
//! Keep the input slots stable even when individual views reject different actors.
pub mod coverage;

use super::raster::Instance;
use crate::bounds::{BoneBounds, padded};
use bevy::{
    camera::{
        CameraProjection,
        primitives::{Aabb, Frustum, Sphere},
    },
    prelude::*,
};

pub const VISIBILITY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/voxel_visibility.wesl"
));
pub const DEPTH: &str = include_str!("culling/depth.wesl");
pub const PAGED: &str = include_str!("culling/paged.wesl");

pub struct Camera {
    pub size: UVec2,
    pub view: Transform,
    pub projection: PerspectiveProjection,
}

pub(in crate::render) fn posed_bounds(draws: &[Instance], bounds: &[BoneBounds]) -> Vec<Character> {
    draws
        .iter()
        .zip(bounds)
        .map(|(d, b)| Character::posed(d, b))
        .collect()
}

impl Camera {
    pub fn new(size: UVec2, target: Vec3, offset: Vec3) -> Self {
        Self {
            size,
            view: Transform::from_translation(target + offset).looking_at(target, Vec3::Y),
            projection: PerspectiveProjection {
                near: 0.1,
                fov: 45f32.to_radians(),
                aspect_ratio: size.as_vec2().x / size.as_vec2().y,
                ..default()
            },
        }
    }
}

pub struct View {
    pub camera: Camera,
    pub frustum: Frustum,
    pub raster_planes: [Vec4; 5],
    pub eligible: Vec<bool>,
}

impl View {
    pub fn new(camera: Camera, eligible: Vec<bool>) -> Self {
        let frustum = camera
            .projection
            .compute_frustum(&GlobalTransform::from(camera.view));
        // Preserve Bevy's planes for the 7A control. Its fifth plane
        // uses w + z. The standalone reverse-Z raster accepts z <= w,
        // so fine tests must keep the w - z plane active at the near edge.
        let clip = camera.projection.get_clip_from_view() * camera.view.to_matrix().inverse();
        let near = clip.row(3) - clip.row(2);
        let mut raster_planes = std::array::from_fn(|i| frustum.half_spaces[i].normal_d());
        raster_planes[4] = near / near.truncate().length();
        Self {
            camera,
            frustum,
            raster_planes,
            eligible,
        }
    }
}

pub struct Character {
    pub world: GlobalTransform,
    pub bounds: Option<Aabb>,
}

impl Character {
    pub fn posed(draw: &Instance, bones: &BoneBounds) -> Self {
        let world = GlobalTransform::from(draw.world);
        let size = crate::SkinnedUniforms::default()
            .dimensions()
            .unwrap()
            .max_width();
        Self {
            world,
            bounds: padded(bones.posed(&draw.pose), &world, size),
        }
    }

    pub fn intersects(&self, frustum: &Frustum) -> bool {
        let Some(bounds) = &self.bounds else {
            return true;
        };
        let affine = self.world.affine();
        let sphere = Sphere {
            center: affine.transform_point3a(bounds.center),
            radius: self.world.radius_vec3a(bounds.half_extents),
        };
        frustum.intersects_sphere(&sphere, false)
            && frustum.intersects_obb(bounds, &affine, true, false)
    }
}

pub struct Masks {
    pub stride: usize,
    pub bits: Vec<u32>,
    // Stage 7A.5 only. One five-bit plane mask per view and original slot.
    pub planes: Vec<u8>,
}

impl Masks {
    pub fn empty(views: usize, slots: usize) -> Self {
        let stride = slots.div_ceil(32);
        Self {
            stride,
            bits: vec![0; (views + 1) * stride],
            planes: Vec::new(),
        }
    }

    pub fn retain(&mut self, view: usize, slot: usize) {
        let bit = 1 << (slot % 32);
        self.bits[slot / 32] |= bit;
        self.bits[(view + 1) * self.stride + slot / 32] |= bit;
    }

    pub fn build(views: &[View], actors: &[Character], test: bool) -> Self {
        let mut masks = Self::empty(views.len(), actors.len());
        for (v, view) in views.iter().enumerate() {
            assert_eq!(view.eligible.len(), actors.len());
            for (slot, actor) in actors.iter().enumerate() {
                if view.eligible[slot] && (!test || actor.intersects(&view.frustum)) {
                    masks.retain(v, slot);
                }
            }
        }
        masks
    }

    pub fn has(&self, row: usize, slot: usize) -> bool {
        self.bits[row * self.stride + slot / 32] & (1 << (slot % 32)) != 0
    }
}

// A zero-area query is the keep sentinel. The padded posed box already
// encloses billboard corners. Classic bias can only move depth farther.
pub fn query(actor: &Character, camera: &Camera) -> [u32; 5] {
    let Some(bounds) = actor.bounds else {
        return [0; 5];
    };
    let clip = camera.projection.get_clip_from_view()
        * camera.view.to_matrix().inverse()
        * actor.world.to_matrix();
    let mut lo = Vec2::ONE;
    let mut hi = Vec2::ZERO;
    let mut nearest = 0.0_f32;
    for i in 0..8 {
        let sign = |bit| if i & bit == 0 { -1. } else { 1. };
        let corner = Vec3::from(bounds.center)
            + Vec3::from(bounds.half_extents) * Vec3::new(sign(1), sign(2), sign(4));
        let p = clip * corner.extend(1.);
        if !p.is_finite() || p.w <= 0. || p.z < 0. || p.z >= p.w {
            return [0; 5];
        }
        let ndc = p.truncate() / p.w;
        if !ndc.is_finite() {
            return [0; 5];
        }
        nearest = nearest.max(ndc.z);
        let xy = ndc.truncate() * Vec2::new(0.5, -0.5) + Vec2::splat(0.5);
        lo = lo.min(xy);
        hi = hi.max(xy);
    }
    // Expand past 1/256 pixel raster rounding and allow numerical slack
    // before strict rejection. Clamping includes incomplete edge tiles.
    let size = camera.size.as_vec2();
    let a = (lo * size - Vec2::ONE)
        .floor()
        .clamp(Vec2::ZERO, size)
        .as_uvec2();
    let b = (hi * size + Vec2::ONE)
        .ceil()
        .clamp(Vec2::ZERO, size)
        .as_uvec2();
    [a.x, a.y, b.x, b.y, nearest.to_bits() + 8]
}

pub type Samples = [u32; 4];

pub fn hidden(test: [u32; 6], size: UVec2, depth: &[Samples], hierarchy: bool) -> bool {
    let [x, y, r, b, nearest, _] = test;
    if r <= x || b <= y {
        return false;
    }
    let edge = if hierarchy && (r - x).max(b - y) > 64 {
        32
    } else {
        8
    };
    // Scan the original samples over the union of all touched cells.
    let right = (r.div_ceil(edge) * edge).min(size.x);
    let bottom = (b.div_ceil(edge) * edge).min(size.y);
    (y / edge * edge..bottom).all(|row| {
        (x / edge * edge..right).all(|col| {
            depth[(row * size.x + col) as usize]
                .iter()
                .all(|&d| nearest < d)
        })
    })
}
