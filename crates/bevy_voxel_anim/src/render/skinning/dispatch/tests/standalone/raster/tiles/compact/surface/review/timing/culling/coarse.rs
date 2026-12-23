//! Stage 7A.5. Clip-scoped bounds for the fixed, immutable replay.
//! Only the loader and fixtures that own the model and sampled clips can
//! supply a sphere. Unknown poses, changed assets and custom matrices use
//! the current posed boxes. Never reuse a sphere by draw slot alone.
use super::*;
use bevy_rwr_assets::{AnimationClip, VoxelModelAsset};

pub(super) const ALL: u8 = 0b1_1111;
const EPS: f32 = 0.001;

#[derive(Clone, Copy)]
pub(super) struct Motion {
    centre: Vec3,
    radius: f32,
}

impl Motion {
    // A skinned point is pivot(t) + rotation(t) * bind_offset. Lerp,
    // including the loop seam and cross-fades, keeps the pivot inside
    // the convex hull of the covered keys. Rotation preserves reach.
    pub(super) fn new(model: &VoxelModelAsset, clips: &[&AnimationClip]) -> Option<Self> {
        let centre = model.rest_pose_center;
        let mut radius = 0.0_f32;
        let mut reach = [0.0_f32; MAX_BONES];
        if clips.is_empty()
            || !centre.is_finite()
            || model.points.is_empty()
            || model.stick_particle_indices.len() > MAX_BONES
        {
            return None;
        }
        for point in &model.points {
            let p = point.position.as_vec3();
            radius = radius.max(centre.distance(p)); // bind / bypass
            let bone = point.bone_index as usize;
            let offset = model.inverse_bind_poses.get(bone)?.transform_point3(p);
            if !offset.is_finite() || bone >= model.stick_particle_indices.len() {
                return None;
            }
            reach[bone] = reach[bone].max(offset.length());
        }
        for clip in clips {
            if clip.keyframes.is_empty() {
                return None;
            }
            for key in &clip.keyframes {
                if key.positions.len() != model.particle_count
                    || !key.positions.iter().all(|p| p.is_finite())
                {
                    return None;
                }
                for (bone, &(a, b)) in model.stick_particle_indices.iter().enumerate() {
                    key.positions.get(b)?;
                    radius = radius.max(centre.distance(*key.positions.get(a)?) + reach[bone]);
                }
            }
        }
        radius.is_finite().then_some(Self { centre, radius })
    }

    fn world(self, draw: &Instance) -> Option<Sphere> {
        let world = draw.world;
        // The maximum absolute row sum of A^T A bounds the squared
        // stretch, including shear. For orthogonal axes it is max scale².
        let basis = Mat3::from_mat4(world);
        let stretch = ((basis.transpose() * basis).abs() * Vec3::ONE)
            .max_element()
            .sqrt();
        let center = world.transform_point3(self.centre);
        let radius = self.radius * stretch + padding(draw);
        (world.is_finite() && center.is_finite() && radius.is_finite() && stretch > 0.).then_some(
            Sphere {
                center: center.into(),
                radius,
            },
        )
    }
}

pub(super) fn padding(draw: &Instance) -> f32 {
    let width = |bits| half::f16::from_bits(bits).to_f32() * 0.1;
    let [a, b, c, d] = draw.widths.to_le_bytes();
    let main = width(u16::from_le_bytes([a, b]));
    let outline = width(u16::from_le_bytes([c, d]));
    main.max(outline) * std::f32::consts::FRAC_1_SQRT_2 + EPS
}

// None means outside. All five bits means further tests are required.
// Tangency is ambiguous on both sides, including at the near plane.
fn planes(frustum: &[Vec4; 5], sphere: Sphere, active: u8) -> Option<u8> {
    let mut remaining = 0;
    for (i, p) in frustum.iter().enumerate() {
        let bit = 1 << i;
        if active & bit == 0 {
            continue;
        }
        let d = p.dot(sphere.center.extend(1.));
        let limit = sphere.radius + EPS;
        if !d.is_finite() {
            remaining |= bit;
            continue;
        }
        if d < -limit {
            return None;
        }
        if d <= limit {
            remaining |= bit;
        }
    }
    Some(remaining)
}

pub(super) enum Bound {
    Covered(Sphere),
    Fallback(Character),
}

impl Bound {
    pub(super) fn new(draw: &Instance, bones: &BoneBounds, scope: Option<Motion>) -> Self {
        scope.and_then(|b| b.world(draw)).map_or_else(
            || Self::Fallback(Character::posed(draw, bones)),
            Self::Covered,
        )
    }

    fn classify(&self, view: &View) -> Option<u8> {
        match self {
            Self::Covered(sphere) => planes(&view.raster_planes, *sphere, ALL),
            Self::Fallback(actor) => actor.intersects(&view.frustum).then_some(ALL),
        }
    }
}

pub(super) fn select(views: &[View], actors: &[Bound]) -> Masks {
    let mut masks = Masks::empty(views.len(), actors.len());
    masks.planes = vec![ALL; actors.len() * views.len()];
    for (v, view) in views.iter().enumerate() {
        assert_eq!(view.eligible.len(), actors.len());
        for (i, actor) in actors.iter().enumerate() {
            if view.eligible[i]
                && let Some(bits) = actor.classify(view)
            {
                masks.retain(v, i);
                masks.planes[v * actors.len() + i] = bits;
            }
        }
    }
    masks
}

// Independent fine reference on the actual staged centres. A skipped
// plane must produce the same decision as testing all five for every
// surviving point, including a square that only exposes its outline.
pub(super) fn verify(view: &View, draw: &Instance, centres: &[Vec4], mask: u8) {
    let radius = padding(draw);
    for centre in centres {
        let sphere = Sphere {
            center: (draw.world * *centre).truncate().into(),
            radius,
        };
        assert_eq!(
            planes(&view.raster_planes, sphere, mask),
            planes(&view.raster_planes, sphere, ALL)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_planes_stay_active_and_unknown_bounds_never_skip_tests() {
        let camera = Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * 12.);
        let view = View::new(camera, vec![true]);
        let unknown = Bound::Fallback(Character {
            world: GlobalTransform::IDENTITY,
            bounds: None,
        });
        assert_eq!(unknown.classify(&view), Some(ALL));
        let sphere = |z| Sphere {
            center: Vec3::new(0., 0., z).into(),
            radius: 0.01,
        };
        assert_eq!(planes(&view.raster_planes, sphere(0.), ALL), Some(0));
        assert_eq!(
            planes(&view.raster_planes, sphere(11.89), ALL),
            Some(1 << 4)
        );
        assert_eq!(planes(&view.raster_planes, sphere(11.95), ALL), None);
        for (i, n) in view.raster_planes.iter().enumerate() {
            let on_plane = Sphere {
                center: (-n.truncate() * n.w).into(),
                radius: 0.,
            };
            assert_eq!(planes(&view.raster_planes, on_plane, 1 << i), Some(1 << i));
        }
    }

    #[test]
    fn scale_and_shear_expand_the_motion_but_leave_billboard_width_in_world_units() {
        let mut draw = Instance::new(0..1);
        let bound = Motion {
            centre: Vec3::ZERO,
            radius: 2.,
        };
        draw.world = Mat4::from_scale(Vec3::new(1., 3., -2.));
        let sphere = bound.world(&draw).unwrap();
        assert!((sphere.radius - 6. - padding(&draw)).abs() < EPS);
        draw.world.y_axis.x = 2.;
        let sphere = bound.world(&draw).unwrap();
        for axis in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE.normalize()] {
            assert!(
                sphere.radius >= draw.world.transform_vector3(axis * 2.).length() + padding(&draw)
            );
        }
    }
}
