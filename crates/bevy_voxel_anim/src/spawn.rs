//! Deferred spawning keeps the entity ID stable while assets load.
pub(super) mod rendered;

use super::VoxelSpawnError;
use super::components::{
    AnimationPlayer, AnimationSet, ClipTransition, PendingVoxelCharacter, SkeletonData,
    VoxelModelRef, VoxelSpawnFailed,
};
use bevy::asset::LoadState;
use bevy::prelude::*;
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};

/// Queues a character and returns its entity immediately.
///
/// The entity carries [`PendingVoxelCharacter`] until both assets and the requested
/// clip are available. Playback starts at time zero with speed one.
/// [`crate::VoxelAnimPlugin`] also requires bound voxels and creates one render
/// child. [`crate::VoxelPlaybackPlugin`] only uses the model's skeleton.
///
/// Failed loads, invalid models, missing clips or allocation failures replace the pending component
/// with [`VoxelSpawnFailed`] on the same entity, without creating a render child.
///
/// # Examples
///
/// A single default-layer camera renders both coloured voxels and depth-biased outlines.
///
/// ```no_run
/// use bevy_voxel_anim::prelude::{VoxelAnimPlugin, spawn_voxel_character};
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

/// Queue a character with an explicit pose clock in either plugin setup.
pub fn spawn_voxel_character_with_playback(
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

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct SpawnAssets<'w> {
    server: Res<'w, AssetServer>,
    models: Res<'w, Assets<VoxelModelAsset>>,
    animations: Res<'w, Assets<VoxelAnimationAsset>>,
}

impl SpawnAssets<'_> {
    /// Check both handles even if one is still loading. A reserved handle can
    /// have no server state until its owner inserts the asset directly.
    /// Run the host's model check as soon as the model arrives, even if the
    /// animation is pending. Playback itself only needs the skeleton.
    fn resolve(
        &self,
        pending: &PendingVoxelCharacter,
        validate_model: impl FnOnce(&VoxelModelAsset) -> Result<(), VoxelSpawnError>,
    ) -> Result<Option<&VoxelModelAsset>, VoxelSpawnError> {
        let model = self.models.get(&pending.model);
        let animation = self.animations.get(&pending.animations);

        if let Some(model) = model {
            validate_model(model)?;
        } else if let Some(LoadState::Failed(error)) =
            self.server.get_load_state(pending.model.id())
        {
            return Err(VoxelSpawnError::ModelLoad(error));
        }

        if let Some(animation) = animation {
            if animation
                .name_to_index
                .get(&pending.clip_name)
                .and_then(|&index| animation.clips.get(index))
                .is_none()
            {
                return Err(VoxelSpawnError::ClipNotFound(pending.clip_name.clone()));
            }
        } else if let Some(LoadState::Failed(error)) =
            self.server.get_load_state(pending.animations.id())
        {
            return Err(VoxelSpawnError::AnimationLoad(error));
        }

        Ok(animation.and(model))
    }
}

pub(super) fn prepare_playback(
    mut commands: Commands,
    pending: Query<(Entity, &PendingVoxelCharacter)>,
    assets: SpawnAssets,
) {
    for (entity, pending) in &pending {
        match assets.resolve(pending, |_| Ok(())) {
            Ok(None) => {}
            Ok(Some(_)) => pending.publish(&mut commands, entity, ()),
            Err(reason) => pending.fail(&mut commands, entity, reason),
        }
    }
}

impl PendingVoxelCharacter {
    // Insert all root components together once the selected host has finished
    // its fallible preparation. Keep the queued entity and its host components.
    fn publish(&self, commands: &mut Commands, entity: Entity, extra: impl Bundle) {
        commands
            .entity(entity)
            .insert((
                SkeletonData::default(),
                VoxelModelRef(self.model.clone()),
                AnimationSet(self.animations.clone()),
                AnimationPlayer {
                    clip_name: self.clip_name.clone(),
                    time: self.time,
                    playing: self.playing,
                    speed: self.speed,
                },
                ClipTransition::default(),
                self.transform,
                extra,
            ))
            .remove::<(PendingVoxelCharacter, VoxelSpawnFailed)>();
    }

    fn fail(&self, commands: &mut Commands, entity: Entity, reason: VoxelSpawnError) {
        warn!(
            "Failed to spawn character {entity} (model {:?}, animations {:?}): {reason}",
            self.model, self.animations
        );
        commands
            .entity(entity)
            .remove::<PendingVoxelCharacter>()
            .insert(VoxelSpawnFailed { reason });
    }
}
