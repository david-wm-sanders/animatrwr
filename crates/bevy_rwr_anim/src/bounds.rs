//! Bound the voxel centres fetched from storage and include the billboard extent.
use super::components::{SkeletonData, SkinnedBillboard};
use super::{BoundsError, SkinnedUniforms, VoxelRenderSettings};
use bevy::{
    camera::primitives::Aabb,
    ecs::change_detection::Tick,
    math::{Affine3A, Vec3A},
    prelude::*,
};
use bevy_rwr_assets::{MAX_BONES, VoxelPoint};
use std::sync::Arc;

/// Keep the bind-space boxes alive with the geometry even after asset reloads.
#[derive(Component, Clone)]
#[require(CachedCenters)]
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

    pub(super) fn bind_boxes(&self) -> &[(usize, Aabb)] {
        &self.0
    }

    pub(super) fn shares_geometry(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// World-space voxel centres, bounded per bone. Camera-facing padding is applied later.
    pub fn world_corners(
        &self,
        matrices: &[Mat4; MAX_BONES],
        world: &GlobalTransform,
    ) -> Result<Vec<Vec3>, BoundsError> {
        if self.bind_boxes().is_empty() {
            return Err(BoundsError::Empty);
        }
        let mut corners = Vec::with_capacity(self.bind_boxes().len() * 8);
        for &(bone, bounds) in self.bind_boxes() {
            let skin = matrices[bone];
            if !skin.is_finite() {
                return Err(BoundsError::NonFiniteSkin(bone));
            }
            let transform = world.affine() * Affine3A::from_mat4(skin);
            for i in 0..8 {
                let sign = |bit| if i & bit == 0 { -1.0 } else { 1.0 };
                let direction = Vec3A::new(sign(1), sign(2), sign(4));
                let corner = bounds.center + direction * bounds.half_extents;
                let point = transform.transform_point3a(corner);
                if !point.is_finite() {
                    return Err(BoundsError::NonFiniteWorld(bone));
                }
                corners.push(point.into());
            }
        }
        Ok(corners)
    }

    pub(super) fn posed(&self, matrices: &[Mat4; MAX_BONES]) -> Aabb {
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

pub(super) fn padded(mut bounds: Aabb, transform: &GlobalTransform, size: f32) -> Option<Aabb> {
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
fn unsafe_transforms_leave_the_draw_unculled() {
    let collapsed = GlobalTransform::from_scale(Vec3::new(1., 0., 1.));
    let sheared = GlobalTransform::from_scale(Vec3::new(2., 1., 1.))
        * Transform::from_rotation(Quat::from_rotation_z(0.5));
    for transform in [collapsed, sheared] {
        assert!(padded(Aabb::default(), &transform, 1.9).is_none());
    }
}

type RenderChild<'a> = (
    Ref<'a, GlobalTransform>,
    Ref<'a, SkinnedUniforms>,
    Option<&'a mut Aabb>,
);

// Only the skinned centres are shared by all children. World scale and
// billboard widths affect padding after transform propagation.
#[derive(Component, Default)]
pub(crate) struct CachedCenters {
    pub(super) bounds: Aabb,
    // Geometry tick and, unless skinning is bypassed, the sampled pose tick.
    inputs: Option<(Tick, Option<Tick>)>,
}

impl CachedCenters {
    // The worker and PostUpdate see different change-detection windows.
    // Compare the actual inputs so a later host edit wins in the same frame.
    pub(crate) fn refresh(
        cache: &mut Mut<Self>,
        boxes: Ref<BoneBounds>,
        skeleton: Ref<SkeletonData>,
        bypass: bool,
    ) {
        let inputs = (
            boxes.last_changed(),
            (!bypass).then(|| skeleton.last_changed()),
        );
        if cache.inputs == Some(inputs) {
            return;
        }
        #[cfg(test)]
        crate::animation::profile::REBUILDS.record();
        cache.bounds = if bypass {
            boxes.posed(&[Mat4::IDENTITY; MAX_BONES])
        } else {
            boxes.posed(&skeleton.skin_matrices)
        };
        cache.inputs = Some(inputs);
    }
}

type Character<'a> = (
    Ref<'a, BoneBounds>,
    Ref<'a, SkeletonData>,
    &'a mut CachedCenters,
    Option<Ref<'a, Children>>,
);

pub(super) fn update_bounds(
    mut commands: Commands,
    settings: Res<VoxelRenderSettings>,
    outlines: Option<Res<crate::VoxelOutlineSettings>>,
    mut previous_outlines: Local<crate::VoxelOutlineSettings>,
    mut characters: Query<Character>,
    mut draws: Query<RenderChild, With<SkinnedBillboard>>,
) {
    #[cfg(test)]
    let _timer = crate::animation::profile::BOUNDS.start();
    let bypass = settings.bypass_skinning;
    let outlines = outlines.as_deref().copied().unwrap_or_default();
    let style_changed = *previous_outlines != outlines;
    *previous_outlines = outlines;
    for (boxes, skeleton, mut centers, children) in &mut characters {
        CachedCenters::refresh(&mut centers, boxes, skeleton, bypass);
        let Some(children) = children else { continue };
        update_children(
            &mut commands,
            &mut draws,
            &children,
            centers.bounds,
            outlines,
            centers.is_changed() || style_changed || children.is_changed(),
        );
    }
}

fn update_children(
    commands: &mut Commands,
    draws: &mut Query<RenderChild, With<SkinnedBillboard>>,
    children: &Children,
    centers: Aabb,
    outlines: crate::VoxelOutlineSettings,
    refresh: bool,
) {
    for child in children.iter() {
        let Ok((transform, appearance, current)) = draws.get_mut(child) else {
            continue;
        };
        if !refresh
            && !transform.is_changed()
            && !appearance.is_changed()
            && current.as_ref().is_some_and(|bounds| !bounds.is_changed())
        {
            continue;
        }
        let bounds = outlines
            .apply(*appearance)
            .dimensions()
            .ok()
            .and_then(|d| padded(centers, &transform, d.max_width()));
        match (current, bounds) {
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

// The prototype caches model-space centres only. Child transforms and
// appearance are still read at the usual point after propagation.
#[cfg(test)]
#[derive(Component, Default)]
pub(crate) struct PosedCenters(pub Aabb);

#[cfg(test)]
pub(crate) fn apply_centers(
    mut commands: Commands,
    outlines: Option<Res<crate::VoxelOutlineSettings>>,
    mut previous: Local<crate::VoxelOutlineSettings>,
    mut characters: Query<(Ref<PosedCenters>, Ref<Children>, Option<&mut CachedCenters>)>,
    mut draws: Query<RenderChild, With<SkinnedBillboard>>,
) {
    let _timer = crate::animation::profile::BOUNDS.start();
    let outlines = outlines.as_deref().copied().unwrap_or_default();
    let style_changed = *previous != outlines;
    *previous = outlines;
    for (centers, children, cached) in &mut characters {
        if let Some(mut cached) = cached
            && (centers.is_changed() || cached.is_added())
        {
            cached.bounds = centers.0;
            cached.inputs = None;
        }
        update_children(
            &mut commands,
            &mut draws,
            &children,
            centers.0,
            outlines,
            style_changed || centers.is_changed() || children.is_changed(),
        );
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
    fn paused_centers_follow_pose_inputs_but_padding_follows_each_draw() {
        let mut app = App::new();
        app.init_resource::<VoxelRenderSettings>()
            .add_systems(Update, update_bounds);
        let root = app
            .world_mut()
            .spawn((
                BoneBounds::new(&[voxel(0, IVec3::X)]),
                SkeletonData::default(),
            ))
            .id();
        let draw = |app: &mut App| {
            app.world_mut()
                .spawn((
                    ChildOf(root),
                    SkinnedBillboard {
                        skeleton: root,
                        model: default(),
                    },
                    GlobalTransform::IDENTITY,
                    SkinnedUniforms::default(),
                ))
                .id()
        };
        let child = draw(&mut app);
        let bounds = |app: &App| *app.world().get::<Aabb>(child).unwrap();
        let stamp = |app: &App| {
            app.world()
                .entity(root)
                .get_ref::<CachedCenters>()
                .unwrap()
                .last_changed()
        };
        app.update();
        let cached = stamp(&app);
        let initial = bounds(&app);
        let moved =
            GlobalTransform::from(Transform::from_xyz(10., 0., 0.).with_scale(Vec3::splat(2.)));
        app.world_mut().entity_mut(child).insert(moved);
        app.update();
        assert_eq!(
            moved.transform_point(bounds(&app).center.into()),
            Vec3::X * 12.
        );
        assert_eq!(bounds(&app).half_extents, initial.half_extents * 0.5);
        app.world_mut()
            .get_mut::<SkinnedUniforms>(child)
            .unwrap()
            .point_size = 6.;
        app.update();
        let wide = bounds(&app);
        assert!(wide.half_extents.x > initial.half_extents.x);
        app.insert_resource(crate::VoxelOutlineSettings {
            enabled: false,
            ..default()
        });
        app.update();
        assert!(bounds(&app).half_extents.x < wide.half_extents.x);
        app.world_mut()
            .remove_resource::<crate::VoxelOutlineSettings>();
        let other = draw(&mut app);
        app.update();
        assert_eq!(bounds(&app), wide);
        assert_eq!(*app.world().get::<Aabb>(other).unwrap(), initial);
        app.world_mut()
            .entity_mut(child)
            .insert(GlobalTransform::from_scale(Vec3::ZERO));
        app.update();
        assert!(app.world().get::<Aabb>(child).is_none());
        app.world_mut().entity_mut(child).insert(moved);
        app.update();
        assert_eq!(bounds(&app), wide);
        assert_eq!(stamp(&app), cached);

        app.world_mut()
            .get_mut::<SkeletonData>(root)
            .unwrap()
            .skin_matrices[0] = Mat4::from_translation(Vec3::Y);
        app.update();
        assert_eq!(bounds(&app).center, Vec3A::X + Vec3A::Y);
        app.world_mut()
            .resource_mut::<VoxelRenderSettings>()
            .bypass_skinning = true;
        app.update();
        assert_eq!(bounds(&app).center, Vec3A::X);
        app.world_mut()
            .entity_mut(root)
            .insert(BoneBounds::new(&[voxel(0, IVec3::Z)]));
        app.update();
        assert_eq!(bounds(&app).center, Vec3A::Z);
        app.world_mut()
            .resource_mut::<VoxelRenderSettings>()
            .bypass_skinning = false;
        app.update();
        assert_eq!(bounds(&app).center, Vec3A::Y + Vec3A::Z);
    }

    #[test]
    fn late_pose_edit_reaches_staging_and_child_bounds_in_the_same_update() {
        use crate::{
            BillboardBuffers, VoxelAnimSet, VoxelPlaybackExecution, VoxelPlaybackStatus,
            plugin_tests, poses::Pose,
        };
        use bevy::render::storage::ShaderBuffer;

        let mut app = App::new();
        app.insert_resource(VoxelPlaybackExecution::Parallel);
        let mut app = plugin_tests::full_host_with(app);
        app.add_plugins(TransformPlugin);
        let root = plugin_tests::spawn_paused_arm(app.world_mut());
        app.update();
        app.update();
        // A second rebuild in PostUpdate would overwrite the worker's change tick.
        let actor = app.world().entity(root);
        let sampled = actor.get_ref::<SkeletonData>().unwrap().last_changed();
        let cached = actor.get_ref::<CachedCenters>().unwrap().last_changed();
        if app.world().resource::<VoxelPlaybackStatus>().effective
            == VoxelPlaybackExecution::Parallel
        {
            assert_eq!(cached, sampled);
        }
        let child = app.world().get::<Children>(root).unwrap()[0];
        let edited = Mat4::from_translation(Vec3::new(7., 5., -4.));
        // Make the worker sample a new pose before the host overrides it.
        app.world_mut()
            .get_mut::<crate::components::AnimationPlayer>(root)
            .unwrap()
            .time = 0.75;
        app.add_systems(
            Update,
            (move |mut query: Query<(&mut SkeletonData, Ref<BoneBounds>, Ref<CachedCenters>)>,
                   status: Res<VoxelPlaybackStatus>| {
                let (mut pose, boxes, centers) = query.get_mut(root).unwrap();
                if status.effective == VoxelPlaybackExecution::Parallel {
                    assert!(centers.is_changed());
                    assert_eq!(centers.bounds, boxes.posed(&pose.skin_matrices));
                }
                pose.skin_matrices.fill(edited);
            })
            .after(VoxelAnimSet::Animate)
            .before(VoxelAnimSet::UploadMaterials)
            .run_if(run_once),
        );
        app.update();
        let world = app.world();
        let handle = &world.get::<BillboardBuffers>(child).unwrap().poses;
        let poses = world
            .resource::<Assets<ShaderBuffer>>()
            .get(handle)
            .unwrap()
            .cast_slice::<Pose>()
            .unwrap();
        assert_eq!(poses, &[[edited; MAX_BONES]]);
        let expected = world.get::<BoneBounds>(root).unwrap().posed(&poses[0]);
        assert_eq!(world.get::<CachedCenters>(root).unwrap().bounds, expected);
        assert_eq!(world.get::<Aabb>(child).unwrap().center, expected.center);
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
        for (&(bone, _), group) in bounds.bind_boxes().iter().zip(corners.as_chunks::<8>().0) {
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
        assert_eq!(
            BoneBounds::new(&[]).world_corners(&skin, &world),
            Err(BoundsError::Empty)
        );
        let bounds = BoneBounds::new(&[voxel(0, IVec3::ZERO)]);
        let invalid = GlobalTransform::from_translation(Vec3::splat(f32::INFINITY));
        assert_eq!(
            bounds.world_corners(&skin, &invalid),
            Err(BoundsError::NonFiniteWorld(0))
        );
        skin[0].x_axis.x = f32::NAN;
        assert_eq!(
            bounds.world_corners(&skin, &world),
            Err(BoundsError::NonFiniteSkin(0))
        );
    }
}
