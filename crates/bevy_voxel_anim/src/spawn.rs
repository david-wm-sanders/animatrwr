//! Deferred spawning keeps the entity ID stable while assets load.
//! The two render children share geometry and own independent appearance settings.
use super::components::{
    AnimationPlayer, AnimationSet, ClipTransition, PendingVoxelCharacter, SkeletonData,
    SkinnedBillboard, VoxelModelRef, VoxelSpawnFailed,
};
use super::{
    BillboardBuffers, BillboardDraw, SkinnedBillboardMaterial, SkinnedUniforms, VoxelCount,
    VoxelGeometryCache,
};
use bevy::asset::LoadState;
use bevy::camera::visibility::NoAutoAabb;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};

/// Queues a character and returns its entity immediately.
///
/// The entity carries [`PendingVoxelCharacter`] until both assets, a nonempty
/// model and the requested clip are available. It then receives an [`AnimationPlayer`]
/// and two render children. Playback starts at time zero with speed one.
///
/// Failed loads, invalid models, missing clips or a full pose table replace the pending component
/// with [`VoxelSpawnFailed`] on the same entity, without creating render children.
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

/// Queue a full-detail character with an explicit pose clock.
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
    fn resolve(&self, pending: &PendingVoxelCharacter) -> Result<Option<&VoxelModelAsset>, String> {
        let model = self.models.get(&pending.model);
        let animation = self.animations.get(&pending.animations);

        if let Some(model) = model {
            if model.points.is_empty() {
                return Err("Model contains no renderable voxels".into());
            }
        } else if let Some(LoadState::Failed(error)) =
            self.server.get_load_state(pending.model.id())
        {
            return Err(format!("Model load failed: {error}"));
        }

        if let Some(animation) = animation {
            if animation
                .name_to_index
                .get(&pending.clip_name)
                .and_then(|&index| animation.clips.get(index))
                .is_none()
            {
                return Err(format!(
                    "Animation clip '{}' was not found",
                    pending.clip_name
                ));
            }
        } else if let Some(LoadState::Failed(error)) =
            self.server.get_load_state(pending.animations.id())
        {
            return Err(format!("Animation load failed: {error}"));
        }

        Ok(animation.and(model))
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct GeometryAssets<'w> {
    cache: ResMut<'w, VoxelGeometryCache>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    materials: ResMut<'w, Assets<SkinnedBillboardMaterial>>,
}

pub(super) fn prepare_pending_characters(
    mut commands: Commands,
    pending: Query<(Entity, &PendingVoxelCharacter)>,
    assets: SpawnAssets,
    mut render: GeometryAssets,
    mut poses: ResMut<super::poses::PoseTable>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
) {
    if let Some(device) = device
        && device.is_changed()
    {
        let limits = device.limits();
        poses.configure_renderer(
            limits.max_buffer_size,
            limits.max_storage_buffer_binding_size,
        );
    }
    for (entity, pending) in &pending {
        let result = match assets.resolve(pending) {
            Ok(None) => continue,
            Ok(Some(model)) => {
                render
                    .cache
                    .get_or_create(pending.model.id(), model, &mut render.buffers)
            }
            Err(reason) => Err(reason),
        };
        let prepared = result.and_then(|geometry| {
            let (slot, buffer) = poses.allocate(&mut render.buffers)?;
            Ok((geometry, slot, buffer))
        });
        let (geometry, slot, buffer) = match prepared {
            Ok(prepared) => prepared,
            Err(reason) => {
                warn!(
                    "Failed to spawn character {entity} (model {:?}, animations {:?}): {reason}",
                    pending.model, pending.animations
                );
                commands
                    .entity(entity)
                    .remove::<PendingVoxelCharacter>()
                    .insert(VoxelSpawnFailed { reason });
                continue;
            }
        };

        let point_count = geometry.points.point_count();
        let buffers = BillboardBuffers {
            points: geometry.points,
            poses: buffer,
        };

        commands.entity(entity).insert((
            slot,
            SkeletonData::default(),
            geometry.bounds,
            VoxelCount(point_count),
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
        commands
            .entity(entity)
            .remove::<(PendingVoxelCharacter, VoxelSpawnFailed)>();

        let material = buffers.acquire_material(&mut render.materials);
        let children = [1, 0].map(|outline_mode| {
            commands
                .spawn((
                    slot.tag(),
                    SkinnedUniforms {
                        outline_mode,
                        ..default()
                    },
                    BillboardDraw { point_count },
                    buffers.clone(),
                    MeshMaterial3d(material.clone()),
                    SkinnedBillboard {
                        skeleton: entity,
                        model: pending.model.clone(),
                    },
                    Transform::default(),
                    NoAutoAabb,
                    ChildOf(entity),
                ))
                .id()
        });
        super::render::link_passes(&mut commands, children);
    }
}
