//! Deferred spawning keeps the entity ID stable while assets load.
//! The two render children share geometry and have distinct material uniforms.
use super::{
    SkinnedBillboardMaterial, SkinnedUniforms, build_voxel_billboard_mesh,
    mesh::build_voxel_point_buffer,
};
use crate::assets::{VoxelAnimationAsset, VoxelModelAsset};
use crate::components::*;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;

/// Queues a character and returns its entity immediately.
///
/// The entity carries [`PendingVoxelCharacter`] until both assets, a nonempty
/// model and the requested clip are available. It then receives an [`AnimationPlayer`]
/// and two render children. Playback starts at time zero with speed one.
///
/// # Examples
///
/// This minimal camera shows the main pass on layer 0. To include outlines,
/// add an earlier camera for layer 1 and disable clearing on the main camera,
/// as in [`crate::plugins::viewer::setup_scene`].
///
/// ```no_run
/// use animatrwr::{VoxelAnimPlugin, spawn_voxel_character};
/// use bevy::prelude::*;
///
/// fn setup(mut commands: Commands, assets: Res<AssetServer>) {
///     commands.spawn((
///         Camera3d::default(),
///         Transform::from_xyz(0., 28., 100.).looking_at(Vec3::Y * 28., Vec3::Y),
///     ));
///     spawn_voxel_character(
///         &mut commands,
///         assets.load("models/agent.model"),
///         assets.load("animations/soldier.animations"),
///         "walking",
///         Transform::IDENTITY,
///     );
/// }
///
/// App::new()
///     .add_plugins((DefaultPlugins, VoxelAnimPlugin))
///     .add_systems(Startup, setup)
///     .run();
/// ```
pub fn spawn_voxel_character(
    commands: &mut Commands,
    model: Handle<VoxelModelAsset>,
    animations: Handle<VoxelAnimationAsset>,
    clip_name: impl Into<String>,
    transform: Transform,
) -> Entity {
    spawn_voxel_character_with_playback(
        commands,
        model,
        animations,
        transform,
        AnimationPlayer {
            clip_name: clip_name.into(),
            time: 0.0,
            playing: true,
            speed: 1.0,
        },
    )
}

pub(crate) fn spawn_voxel_character_with_playback(
    commands: &mut Commands,
    model: Handle<VoxelModelAsset>,
    animations: Handle<VoxelAnimationAsset>,
    transform: Transform,
    playback: AnimationPlayer,
) -> Entity {
    commands
        .spawn(PendingVoxelCharacter {
            model,
            animations,
            clip_name: playback.clip_name,
            transform,
            time: playback.time,
            speed: playback.speed,
            playing: playback.playing,
        })
        .id()
}

pub(crate) fn prepare_pending_characters(
    mut commands: Commands,
    pending: Query<(Entity, &PendingVoxelCharacter)>,
    models: Res<Assets<VoxelModelAsset>>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut point_buffers: ResMut<Assets<ShaderBuffer>>,
) {
    for (entity, pending) in &pending {
        let Some(model) = models.get(&pending.model) else {
            continue;
        };
        let Some(animation) = animations.get(&pending.animations) else {
            continue;
        };
        if !animation.name_to_index.contains_key(&pending.clip_name) {
            warn_once!("Animation clip '{}' was not found", pending.clip_name);
            continue;
        }
        if model.points.is_empty() {
            warn_once!("Cannot spawn a voxel character with an empty model");
            continue;
        }

        let mesh_handle = meshes.add(build_voxel_billboard_mesh(&model.points));
        let point_buffer = point_buffers.add(build_voxel_point_buffer(&model.points));
        let main_material = materials.add(SkinnedBillboardMaterial {
            uniforms: SkinnedUniforms::default(),
            points: point_buffer.clone(),
        });
        let outline_material = materials.add(SkinnedBillboardMaterial {
            uniforms: SkinnedUniforms {
                outline_mode: 1,
                ..default()
            },
            points: point_buffer,
        });

        commands.entity(entity).insert((
            SkeletonData::default(),
            VoxelModelRef(pending.model.clone()),
            AnimationSet(pending.animations.clone()),
            AnimationPlayer {
                clip_name: pending.clip_name.clone(),
                time: pending.time,
                playing: pending.playing,
                speed: pending.speed,
            },
            ClipTransition::default(),
            pending.transform,
            Visibility::default(),
        ));
        commands.entity(entity).remove::<PendingVoxelCharacter>();

        commands.spawn((
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(outline_material),
            SkinnedMeshInstance {
                skeleton: entity,
                model: pending.model.clone(),
            },
            Transform::default(),
            NoFrustumCulling,
            RenderLayers::layer(1),
            ChildOf(entity),
        ));
        commands.spawn((
            Mesh3d(mesh_handle),
            MeshMaterial3d(main_material),
            SkinnedMeshInstance {
                skeleton: entity,
                model: pending.model.clone(),
            },
            Transform::default(),
            NoFrustumCulling,
            RenderLayers::layer(0),
            ChildOf(entity),
        ));
    }
}
