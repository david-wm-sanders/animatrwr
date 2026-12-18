//! Prepare the render resources before publishing a playable character.
use super::{PendingVoxelCharacter, SpawnAssets, VoxelSpawnError};
use crate::{
    BillboardBuffers, BillboardDraw, BoneBounds, SkinnedUniforms, VoxelCount, VoxelGeometryCache,
    components::SkinnedBillboard,
    poses::{PoseSlot, PoseTable},
};
use bevy::{
    camera::visibility::NoAutoAabb,
    prelude::*,
    render::{renderer::RenderDevice, storage::ShaderBuffer},
};
use bevy_rwr_assets::VoxelModelAsset;

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct RenderPreparation<'w> {
    cache: ResMut<'w, VoxelGeometryCache>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    poses: ResMut<'w, PoseTable>,
}

struct PreparedDraw {
    slot: PoseSlot,
    bounds: BoneBounds,
    buffers: BillboardBuffers,
}

fn require_points(model: &VoxelModelAsset) -> Result<(), VoxelSpawnError> {
    if model.points.is_empty() {
        return Err(VoxelSpawnError::EmptyModel);
    }
    Ok(())
}

impl RenderPreparation<'_> {
    fn prepare(
        &mut self,
        assets: &SpawnAssets,
        pending: &PendingVoxelCharacter,
    ) -> Result<Option<PreparedDraw>, VoxelSpawnError> {
        let Some(model) = assets.resolve(pending, require_points)? else {
            return Ok(None);
        };
        let geometry = self
            .cache
            .get_or_create(pending.model.id(), model, &mut self.buffers)?;
        // Allocate last. Only a slot attached to the root has a release hook.
        let (slot, poses) = self.poses.allocate(&mut self.buffers)?;
        Ok(Some(PreparedDraw {
            slot,
            bounds: geometry.bounds,
            buffers: BillboardBuffers {
                points: geometry.points,
                poses,
            },
        }))
    }
}

pub(crate) fn prepare(
    mut commands: Commands,
    pending: Query<(Entity, &PendingVoxelCharacter)>,
    assets: SpawnAssets,
    mut render: RenderPreparation,
    device: Option<Res<RenderDevice>>,
) {
    if let Some(device) = device
        && device.is_changed()
    {
        let limits = device.limits();
        render.poses.configure_renderer(
            limits.max_buffer_size,
            limits.max_storage_buffer_binding_size,
        );
    }
    for (entity, pending) in &pending {
        let PreparedDraw {
            slot,
            bounds,
            buffers,
        } = match render.prepare(&assets, pending) {
            Ok(None) => continue,
            Ok(Some(draw)) => draw,
            Err(reason) => {
                pending.fail(&mut commands, entity, reason);
                continue;
            }
        };
        let point_count = buffers.points.point_count();
        pending.publish(
            &mut commands,
            entity,
            (slot, bounds, VoxelCount(point_count), Visibility::default()),
        );

        commands.spawn((
            slot.tag(),
            SkinnedUniforms::default(),
            BillboardDraw { point_count },
            buffers,
            SkinnedBillboard {
                skeleton: entity,
                model: pending.model.clone(),
            },
            Transform::default(),
            NoAutoAabb,
            ChildOf(entity),
        ));
    }
}
