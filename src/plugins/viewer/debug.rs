//! Draw evaluated stick constraints or their rest-pose counterparts in world space.
use super::AnimationViewer;
use crate::{
    VoxelAnimSet, VoxelRenderSettings,
    assets::{VoxelAnimationAsset, VoxelModelAsset},
    components::{AnimationPlayer, AnimationSet, VoxelModelRef},
    plugins::voxel_anim::sample_clip,
};
use bevy::prelude::*;

pub(super) fn register(app: &mut App) {
    app.add_systems(Update, draw_stick_skeletons.in_set(VoxelAnimSet::DebugDraw));
}

fn draw_stick_skeletons(
    settings: Res<VoxelRenderSettings>,
    viewer: Res<AnimationViewer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<(
        &AnimationSet,
        &VoxelModelRef,
        &AnimationPlayer,
        &GlobalTransform,
    )>,
    mut gizmos: Gizmos,
) {
    if !viewer.show_sticks {
        return;
    }
    for (set, model_ref, player, transform) in &characters {
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        if settings.bypass_skinning {
            for &(start, end) in &model.stick_particle_indices {
                let (Some(&from), Some(&to)) = (
                    model.rest_particle_positions.get(start),
                    model.rest_particle_positions.get(end),
                ) else {
                    continue;
                };
                gizmos.line(
                    transform.transform_point(from),
                    transform.transform_point(to),
                    Color::srgb(0.2, 0.9, 0.35),
                );
            }
            continue;
        }
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        let Some(&idx) = animation.name_to_index.get(&player.clip_name) else {
            continue;
        };
        let Some((a, b, amount)) = sample_clip(&animation.clips[idx], player.time) else {
            continue;
        };
        for &(start, end) in &model.stick_particle_indices {
            let (Some(a0), Some(a1), Some(b0), Some(b1)) = (
                a.positions.get(start),
                b.positions.get(start),
                a.positions.get(end),
                b.positions.get(end),
            ) else {
                continue;
            };
            let from = transform.transform_point(a0.lerp(*a1, amount));
            let to = transform.transform_point(b0.lerp(*b1, amount));
            gizmos.line(from, to, Color::srgb(0.2, 0.9, 0.35));
        }
    }
}
