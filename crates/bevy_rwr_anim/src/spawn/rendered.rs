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
use bevy_animated_pointclouds::{PointCloud, PointCloud3d};
use bevy_rwr_assets::VoxelModelAsset;
type Pages = bevy_animated_pointclouds::CloudPages<crate::RwrLayout>;
type ModelCloud = PointCloud<crate::RwrLayout>;

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct RenderPreparation<'w> {
    cache: ResMut<'w, VoxelGeometryCache>,
    clouds: ResMut<'w, Assets<ModelCloud>>,
    pages: ResMut<'w, Pages>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    poses: ResMut<'w, PoseTable>,
}

struct PreparedDraw {
    source: Handle<ModelCloud>,
    slot: PoseSlot,
    bounds: BoneBounds,
    capsule: crate::proximity::CameraCapsule,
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
        let geometry = self.cache.get_or_create(
            pending.model.id(),
            model,
            &mut self.buffers,
            &mut self.clouds,
            &mut self.pages,
        )?;
        // Allocate last. Only a slot attached to the root has a release hook.
        let (slot, poses) = self.poses.allocate(&mut self.buffers)?;
        Ok(Some(PreparedDraw {
            source: geometry.source,
            slot,
            bounds: geometry.bounds,
            capsule: geometry.capsule,
            buffers: BillboardBuffers {
                points: geometry.points,
                poses,
            },
        }))
    }
}

// Both allocations must use the same device limits on the first update after
// startup or device replacement. Hosts without a device retain their limits.
pub(crate) fn configure_limits(
    device: Option<Res<RenderDevice>>,
    mut pages: ResMut<Pages>,
    mut poses: ResMut<PoseTable>,
) {
    let Some(device) = device.filter(DetectChanges::is_changed) else {
        return;
    };
    let limits = device.limits();
    let buffer = limits.max_buffer_size;
    let binding = limits.max_storage_buffer_binding_size;
    pages.pool.configure_renderer(buffer, binding);
    poses.configure_renderer(buffer, binding);
}

pub(crate) fn prepare(
    mut commands: Commands,
    pending: Query<(Entity, &PendingVoxelCharacter)>,
    assets: SpawnAssets,
    mut render: RenderPreparation,
) {
    for (entity, pending) in &pending {
        let PreparedDraw {
            source,
            slot,
            bounds,
            capsule,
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
            PointCloud3d(source),
            bevy_animated_pointclouds::CloudOwner(entity),
            capsule,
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
