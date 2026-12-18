//! Validate main-world draws and retain the buffers needed by visible characters.
#[cfg(test)]
mod tests;

use super::{BillboardBuffers, BillboardDraw, Character, DrawSource, VoxelBindGroups, characters};
use crate::SkinnedUniforms;
use bevy::{
    ecs::system::lifetimeless::Read,
    prelude::*,
    render::{Extract, storage::ShaderBuffer, sync_world::RenderEntity},
};

type DrawQuery = (
    RenderEntity,
    Option<DrawSource>,
    Option<Read<SkinnedUniforms>>,
    Read<GlobalTransform>,
    Read<ViewVisibility>,
);

// A missing or mismatched binding must clear the previous frame's extracted draw.
pub(super) fn extract_billboards(
    mut commands: Commands,
    draws: Extract<Query<DrawQuery, With<BillboardDraw>>>,
    assets: Extract<Res<Assets<ShaderBuffer>>>,
    mut groups: ResMut<VoxelBindGroups>,
    mut table: ResMut<characters::CharacterTable>,
    mut previous_len: Local<usize>,
) {
    let mut values = Vec::with_capacity(*previous_len);
    for (entity, source, appearance, world, visible) in &draws {
        if let Some((draw, buffers, tag)) = source
            && let Some(poses) = assets
                .get(&buffers.poses)
                .and_then(ShaderBuffer::cast_slice::<crate::poses::Pose>)
            && (tag.value as usize) < poses.len()
            && let Some(appearance) = appearance
            && draw.point_count == buffers.points.point_count()
            && let Some(character) =
                Character::new(world, tag.value, buffers.points.point_offset(), appearance)
        {
            // Reserve a single row across all views, even when temporarily culled.
            table.request(entity, character);
            groups.request(buffers, visible.get());
            if visible.get() {
                values.push((entity, buffers.clone()));
                continue;
            }
        }
        commands.entity(entity).remove::<BillboardBuffers>();
    }
    *previous_len = values.len();
    commands.try_insert_batch(values);
}
