//! Bound the voxel centres fetched from storage and include the billboard extent.
use super::components::{SkeletonData, SkinnedBillboard};
use super::{SkinnedBillboardMaterial, VoxelRenderSettings};
use bevy::{
    camera::primitives::Aabb,
    math::{Affine3A, Vec3A},
    prelude::*,
};
use bevy_rwr_assets::{MAX_BONES, VoxelPoint};
use std::sync::Arc;

/// Keep the bind-space boxes alive with the geometry even after asset reloads.
#[derive(Component, Clone)]
pub struct BoneBounds(Arc<[(usize, Aabb)]>);

impl BoneBounds {
    pub(super) fn new(points: &[VoxelPoint]) -> Self {
        let mut boxes = [(Vec3::INFINITY, Vec3::NEG_INFINITY); MAX_BONES];
        for point in points {
            let (min, max) = &mut boxes[(point.bone_index as usize).min(MAX_BONES - 1)];
            let centre = point.position.as_vec3();
            *min = min.min(centre);
            *max = max.max(centre);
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

    fn bind_boxes(&self) -> &[(usize, Aabb)] {
        &self.0
    }

    /// World-space voxel centres, bounded per bone. Camera-facing padding is applied later.
    pub fn world_corners(
        &self,
        matrices: &[Mat4; MAX_BONES],
        world: &GlobalTransform,
    ) -> Result<Vec<Vec3>, String> {
        if self.bind_boxes().is_empty() {
            return Err("Cannot frame a character without voxel bounds".into());
        }
        let mut corners = Vec::with_capacity(self.bind_boxes().len() * 8);
        for &(bone, bounds) in self.bind_boxes() {
            let skin = matrices[bone];
            if !skin.is_finite() {
                return Err(format!("Non-finite skin matrix for bone {bone}"));
            }
            let transform = world.affine() * Affine3A::from_mat4(skin);
            for i in 0..8 {
                let sign = |bit| if i & bit == 0 { -1.0 } else { 1.0 };
                let direction = Vec3A::new(sign(1), sign(2), sign(4));
                let corner = bounds.center + direction * bounds.half_extents;
                let point = transform.transform_point3a(corner);
                if !point.is_finite() {
                    return Err(format!(
                        "Non-finite world-space voxel bounds for bone {bone}"
                    ));
                }
                corners.push(point.into());
            }
        }
        Ok(corners)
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
    mut passes: Query<RenderPass, With<SkinnedBillboard>>,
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
            let size = material.uniforms.billboard_width();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn voxel(bone_index: u32, position: IVec3) -> VoxelPoint {
        VoxelPoint {
            position: position.try_into().unwrap(),
            bone_index,
            color: LinearRgba::WHITE,
        }
    }

    #[test]
    fn identity_preserves_single_voxel_and_flat_boxes() {
        let bounds = BoneBounds::new(&[
            voxel(0, IVec3::Y),
            voxel(3, IVec3::ZERO),
            voxel(3, IVec3::new(2, 1, 0)),
        ]);
        let corners = bounds
            .world_corners(&[Mat4::IDENTITY; MAX_BONES], &GlobalTransform::IDENTITY)
            .unwrap();
        assert_eq!(corners.len(), 16);
        assert_eq!(&corners[..8], &[Vec3::Y; 8]);
        assert!(corners[8..].contains(&(2. * Vec3::X)));
        assert!(corners[8..].iter().all(|point| point.z == 0.));
    }

    #[test]
    fn each_bone_encloses_its_voxels_after_skinning_then_world_transform() {
        let points = [
            voxel(1, IVec3::new(-1, 2, 3)),
            voxel(1, IVec3::new(4, -3, 2)),
            voxel(1, IVec3::new(1, 0, 2)),
            voxel(4, IVec3::X),
        ];
        let mut skin = [Mat4::IDENTITY; MAX_BONES];
        skin[1] = Mat4::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::Z);
        skin[4] = Mat4::from_translation(Vec3::Y * 5.);
        let world = GlobalTransform::from(
            Transform::from_xyz(2., 5., -3.)
                .with_rotation(Quat::from_rotation_z(0.3))
                .with_scale(Vec3::new(2., 1., 0.5)),
        );
        let bounds = BoneBounds::new(&points);
        let corners = bounds.world_corners(&skin, &world).unwrap();
        assert_eq!(corners.len(), 16);
        for (&(bone, _), group) in bounds.bind_boxes().iter().zip(corners.chunks_exact(8)) {
            let min = group.iter().copied().reduce(Vec3::min).unwrap();
            let max = group.iter().copied().reduce(Vec3::max).unwrap();
            for point in points.iter().filter(|p| p.bone_index as usize == bone) {
                let centre =
                    world.transform_point(skin[bone].transform_point3(point.position.as_vec3()));
                assert!(centre.cmpge(min - 1e-5).all() && centre.cmple(max + 1e-5).all());
            }
        }
    }

    #[test]
    fn rejects_empty_and_non_finite_pose_bounds() {
        let mut skin = [Mat4::IDENTITY; MAX_BONES];
        let world = GlobalTransform::IDENTITY;
        assert!(BoneBounds::new(&[]).world_corners(&skin, &world).is_err());
        let bounds = BoneBounds::new(&[voxel(0, IVec3::ZERO)]);
        let invalid = GlobalTransform::from_translation(Vec3::splat(f32::INFINITY));
        assert!(bounds.world_corners(&skin, &invalid).is_err());
        skin[0].x_axis.x = f32::NAN;
        assert!(bounds.world_corners(&skin, &world).is_err());
    }
}
