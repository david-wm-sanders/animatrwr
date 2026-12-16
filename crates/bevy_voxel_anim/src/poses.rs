//! One persistent storage binding for the live characters in this world.
//! Only the backing GPU allocation grows geometrically. Bevy uploads the
//! initialised prefix and can reuse the same allocation between updates.
use super::{VoxelRenderSettings, components::SkeletonData};
use bevy::{
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    mesh::MeshTag,
    prelude::*,
    render::storage::ShaderBuffer,
};
use bevy_rwr_assets::MAX_BONES;

pub(super) type Pose = [Mat4; MAX_BONES];

#[derive(Resource, Default)]
pub(super) struct PoseTable {
    buffer: Option<Handle<ShaderBuffer>>,
    free: Vec<u32>,
    next: u32,
}

// A slot belongs to the character root, never to an individual draw or mesh.
#[derive(Component, Clone, Copy)]
#[component(on_discard = release, clone_behavior = Ignore)]
pub(super) struct PoseSlot(u32);

impl PoseSlot {
    pub(super) fn tag(self) -> MeshTag {
        MeshTag::new(self.0)
    }
}

impl PoseTable {
    pub(super) fn allocate(
        &mut self,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> (PoseSlot, Handle<ShaderBuffer>) {
        let handle = self.buffer.get_or_insert_with(|| {
            let mut buffer = ShaderBuffer::from(Vec::<Pose>::new());
            buffer.label = "voxel poses".into();
            buffers.add(buffer)
        });
        let index = self.free.pop().unwrap_or_else(|| {
            let i = self.next;
            self.next += 1;
            i
        });
        (PoseSlot(index), handle.clone())
    }
}

fn release(mut world: DeferredWorld, context: HookContext) {
    let Some(&PoseSlot(index)) = world.get::<PoseSlot>(context.entity) else {
        return;
    };
    let mut table = world.resource_mut::<PoseTable>();
    table.free.push(index);
    if table.free.len() == table.next as usize {
        // Drop the high-water allocation when the last character goes away.
        *table = PoseTable::default();
    }
}

pub(super) fn upload(
    table: Res<PoseTable>,
    settings: Res<VoxelRenderSettings>,
    characters: Query<(&PoseSlot, &SkeletonData)>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let Some(handle) = &table.buffer else { return };
    let Some(mut buffer) = buffers.get_mut(handle) else {
        return;
    };
    let count = table.next as usize;
    if buffer
        .cast_slice::<Pose>()
        .is_none_or(|poses| poses.len() < count)
    {
        let stride = size_of::<Pose>() as u64;
        buffer.resize(count as u64 * stride);
        buffer.resize_buffer(count.next_power_of_two() as u64 * stride);
    }

    // AssetMut reports a modification on mutable dereference. Compare first
    // so that a fully paused scene produces no upload.
    for (slot, skeleton) in &characters {
        let bones = if settings.bypass_skinning {
            &[Mat4::IDENTITY; MAX_BONES]
        } else {
            &skeleton.skin_matrices
        };
        let index = slot.0 as usize;
        let Some(poses) = buffer.cast_slice::<Pose>() else {
            return;
        };
        if &poses[index] != bones
            && let Some(poses) = buffer.cast_slice_mut::<Pose>()
        {
            poses[index] = *bones;
        }
    }
}
