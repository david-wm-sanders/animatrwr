//! Validate main-world draws and retain the buffers needed by visible characters.
#[cfg(test)]
mod tests;

use super::{
    BillboardBuffers, BillboardDraw, DrawSource, VoxelBindGroups,
    input::{CloudDeformation, CloudInput},
    instances,
};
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
    Has<crate::components::SkinnedBillboard>,
);

// A missing or mismatched binding must clear the previous frame's extracted draw.
pub(super) fn extract_billboards(
    mut commands: Commands,
    draws: Extract<Query<DrawQuery, With<BillboardDraw>>>,
    assets: Extract<Res<Assets<ShaderBuffer>>>,
    mut groups: ResMut<VoxelBindGroups>,
    mut table: ResMut<instances::CloudInstanceTable>,
    mut previous_len: Local<usize>,
    (settings, mut outlines): (
        Extract<Option<Res<crate::VoxelOutlineSettings>>>,
        ResMut<crate::VoxelOutlineSettings>,
    ),
) {
    outlines.set_if_neq(settings.as_deref().copied().unwrap_or_default());
    let mut values = Vec::with_capacity(*previous_len);
    for (entity, source, appearance, world, visible, live) in &draws {
        let appearance = appearance.map(|local| if live { outlines.apply(*local) } else { *local });
        if let Some((draw, buffers, tag)) = source
            && let Ok(slot) = u16::try_from(tag.value)
            && let Some(appearance) = appearance
            && draw.point_count == buffers.points.point_count()
        {
            let input = CloudInput {
                points: &buffers.points,
                deformation: CloudDeformation::Matrix17 {
                    page: &buffers.poses,
                    slot,
                },
                world_from_local: world,
                appearance: &appearance,
            };
            if let Some(instance) = input.gpu_row(&assets) {
                if visible.get() {
                    match BillboardBuffers::try_from(input.retain()) {
                        Ok(draw) => {
                            table.request(entity, instance);
                            groups.request(&draw, true);
                            values.push((entity, draw));
                            continue;
                        }
                        Err(error) => error_once!("{error}"),
                    }
                } else {
                    // Keep the row and any existing group without pinning a culled draw.
                    table.request(entity, instance);
                    groups.request(buffers, false);
                }
            }
        }
        commands.entity(entity).remove::<BillboardBuffers>();
    }
    *previous_len = values.len();
    commands.try_insert_batch(values);
}
