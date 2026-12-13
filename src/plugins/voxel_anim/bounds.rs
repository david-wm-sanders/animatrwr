//! Bound the points fetched from storage, since the mesh vertices are placeholders.
use super::{SkinnedBillboardMaterial, VoxelRenderSettings};
use crate::components::{MAX_BONES, SkeletonData, SkinnedMeshInstance, VoxelPoint};
use bevy::{
    camera::primitives::Aabb,
    math::{Affine3A, Vec3A},
    prelude::*,
};
use std::sync::Arc;

/// Keep the bind-space boxes alive with the geometry even after asset reloads.
#[derive(Component, Clone)]
pub(super) struct BoneBounds(Arc<[(usize, Aabb)]>);

impl BoneBounds {
    pub fn new(points: &[VoxelPoint]) -> Self {
        let mut boxes = [(Vec3::INFINITY, Vec3::NEG_INFINITY); MAX_BONES];
        for point in points {
            let (min, max) = &mut boxes[(point.bone_index as usize).min(MAX_BONES - 1)];
            *min = min.min(point.position);
            *max = max.max(point.position);
        }
        Self(
            boxes
                .into_iter()
                .enumerate()
                .filter(|(_, (min, max))| min.x <= max.x)
                .map(|(i, (min, max))| (i, Aabb::from_min_max(min, max)))
                .collect(),
        )
    }

    fn posed(&self, matrices: &[Mat4; MAX_BONES]) -> Aabb {
        let mut min = Vec3A::INFINITY;
        let mut max = Vec3A::NEG_INFINITY;
        for &(bone, bounds) in self.0.iter() {
            let skin = Affine3A::from_mat4(matrices[bone]);
            let center = skin.transform_point3a(bounds.center);
            // Absolute basis columns project the full box, including rotated corners.
            let extent = skin.matrix3.abs() * bounds.half_extents;
            min = min.min(center - extent);
            max = max.max(center + extent);
        }
        Aabb::from_min_max(min.into(), max.into())
    }
}

fn padded(mut bounds: Aabb, transform: &GlobalTransform, size: f32) -> Option<Aabb> {
    // The shader adds a world-space square after the character transform.
    // Its half diagonal encloses all corners for any camera orientation.
    let basis = transform.affine().matrix3;
    let scale = Vec3A::new(
        basis.x_axis.length(),
        basis.y_axis.length(),
        basis.z_axis.length(),
    );
    if scale.min_element() <= f32::EPSILON || !scale.is_finite() {
        return None;
    }
    // Bevy's preliminary sphere test assumes orthogonal transform axes.
    let [x, y, z] = [
        basis.x_axis / scale.x,
        basis.y_axis / scale.y,
        basis.z_axis / scale.z,
    ];
    if x.dot(y).abs().max(x.dot(z).abs()).max(y.dot(z).abs()) > 1e-5 {
        return None;
    }
    let radius = size.abs() * std::f32::consts::FRAC_1_SQRT_2;
    bounds.half_extents += Vec3A::splat(radius + 0.001) / scale;
    Some(bounds)
}

#[test]
fn unsafe_transforms_leave_the_pass_unculled() {
    let collapsed = GlobalTransform::from_scale(Vec3::new(1., 0., 1.));
    let sheared = GlobalTransform::from_scale(Vec3::new(2., 1., 1.))
        * Transform::from_rotation(Quat::from_rotation_z(0.5));
    for transform in [collapsed, sheared] {
        assert!(padded(Aabb::default(), &transform, 1.9).is_none());
    }
}

type RenderPass<'a> = (
    &'a GlobalTransform,
    &'a MeshMaterial3d<SkinnedBillboardMaterial>,
    Option<&'a mut Aabb>,
);

pub(super) fn update_bounds(
    mut commands: Commands,
    settings: Res<VoxelRenderSettings>,
    materials: Res<Assets<SkinnedBillboardMaterial>>,
    characters: Query<(&BoneBounds, &SkeletonData, &Children)>,
    mut passes: Query<RenderPass, With<SkinnedMeshInstance>>,
) {
    for (boxes, skeleton, children) in &characters {
        let centers = if settings.bypass_skinning {
            boxes.posed(&[Mat4::IDENTITY; MAX_BONES])
        } else {
            boxes.posed(&skeleton.skin_matrices)
        };
        for child in children.iter() {
            let Ok((transform, handle, current)) = passes.get_mut(child) else {
                continue;
            };
            let Some(material) = materials.get(&handle.0) else {
                continue;
            };
            let u = &material.uniforms;
            let size = if u.outline_mode == 0 {
                u.point_size
            } else {
                u.point_size + 2. * u.outline_offset
            };
            match (current, padded(centers, transform, size)) {
                (Some(mut old), Some(new)) => {
                    old.set_if_neq(new);
                }
                (None, Some(new)) => {
                    commands.entity(child).insert(new);
                }
                // NoAutoAabb keeps singular or sheared transforms safely uncullable.
                (Some(_), None) => {
                    commands.entity(child).remove::<Aabb>();
                }
                (None, None) => {}
            }
        }
    }
}
