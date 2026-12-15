//! Draw evaluated stick constraints or their rest-pose counterparts in world space.
use super::AnimationViewer;
use crate::plugins::skeleton::WorldPose;
use bevy::prelude::*;
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::prelude::{SkeletonData, VoxelAnimSet, VoxelModelRef, VoxelRenderSettings};

pub(super) fn register(app: &mut App) {
    app.add_systems(Update, draw_stick_skeletons.in_set(VoxelAnimSet::DebugDraw));
}

fn draw_stick_skeletons(
    settings: Res<VoxelRenderSettings>,
    viewer: Res<AnimationViewer>,
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<(&VoxelModelRef, &SkeletonData, &GlobalTransform)>,
    mut pose: Local<WorldPose>,
    mut gizmos: Gizmos,
) {
    if !viewer.show_sticks {
        return;
    }
    for (model_ref, skeleton, transform) in &characters {
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        pose.update(model, skeleton, transform, settings.bypass_skinning);
        for (_, from, to) in pose.sticks(model).flatten() {
            gizmos.line(from, to, Color::srgb(0.2, 0.9, 0.35));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_use_evaluated_or_rest_joints_without_an_animation_asset() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<GizmoAsset>()
            .init_gizmo_group::<DefaultGizmoConfigGroup>()
            .init_asset::<VoxelModelAsset>()
            .init_resource::<VoxelRenderSettings>()
            .insert_resource(AnimationViewer {
                show_sticks: true,
                ..default()
            });
        register(&mut app);

        let model = bevy_rwr_assets::parse_voxel_model(include_str!(
            "../../assets/soldier_agent_female_xmas.model"
        ))
        .unwrap();
        let sticks = model.stick_particle_indices.clone();
        let rest = model.rest_particle_positions.clone();
        let pose: Vec<_> = rest.iter().map(|p| *p + Vec3::Y).collect();
        let handle = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(model);
        let transform = GlobalTransform::from_xyz(65., 0., -65.);
        app.world_mut().spawn((
            VoxelModelRef(handle),
            SkeletonData {
                particle_positions: pose.clone(),
                ..default()
            },
            transform,
        ));

        for (bypass, joints) in [(false, pose), (true, rest)] {
            app.world_mut()
                .resource_mut::<VoxelRenderSettings>()
                .bypass_skinning = bypass;
            app.update();
            let expected: Vec<_> = sticks
                .iter()
                .flat_map(|&(a, b)| [a, b])
                .map(|i| transform.transform_point(joints[i]))
                .collect();
            let gizmos = app.world().resource::<Assets<GizmoAsset>>();
            let (_, lines) = gizmos.iter().next().unwrap();
            assert_eq!(lines.buffer().list_positions, expected);
        }
    }
}
