//! Draw evaluated stick constraints or their rest-pose counterparts in world space.
use super::AnimationViewer;
use crate::{
    VoxelAnimSet, VoxelRenderSettings,
    assets::VoxelModelAsset,
    components::{SkeletonData, VoxelModelRef},
};
use bevy::prelude::*;

pub(super) fn register(app: &mut App) {
    app.add_systems(Update, draw_stick_skeletons.in_set(VoxelAnimSet::DebugDraw));
}

fn draw_stick_skeletons(
    settings: Res<VoxelRenderSettings>,
    viewer: Res<AnimationViewer>,
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<(&VoxelModelRef, &SkeletonData, &GlobalTransform)>,
    mut gizmos: Gizmos,
) {
    if !viewer.show_sticks {
        return;
    }
    for (model_ref, skeleton, transform) in &characters {
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        let positions = if settings.bypass_skinning {
            &model.rest_particle_positions
        } else {
            &skeleton.particle_positions
        };
        for &(start, end) in &model.stick_particle_indices {
            let (Some(&a), Some(&b)) = (positions.get(start), positions.get(end)) else {
                continue;
            };
            let from = transform.transform_point(a);
            let to = transform.transform_point(b);
            gizmos.line(from, to, Color::srgb(0.2, 0.9, 0.35));
        }
    }
}
