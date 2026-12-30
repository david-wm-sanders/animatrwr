//! One persistent storage binding for the live characters in this world.
//! Only the backing GPU allocation grows geometrically. Bevy uploads the
//! initialised prefix and can reuse the same allocation between updates.
use super::{AllocationError, VoxelRenderSettings, components::SkeletonData};
use bevy::{
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    mesh::MeshTag,
    prelude::*,
    render::storage::ShaderBuffer,
};
use bevy_rwr_assets::MAX_BONES;

pub(super) type Pose = [Mat4; MAX_BONES];

pub(super) const MAX_POSE_SLOTS: u32 = 1 << 16;
const POSE_BYTES: u64 = size_of::<Pose>() as u64;

#[derive(Resource)]
pub(super) struct PoseTable {
    limit: u32,
    buffer: Option<Handle<ShaderBuffer>>,
    free: Vec<u16>,
    next: u32,
}

impl Default for PoseTable {
    fn default() -> Self {
        Self {
            limit: MAX_POSE_SLOTS,
            buffer: None,
            free: Vec::new(),
            next: 0,
        }
    }
}

// A slot belongs to the character root, never to an individual draw or mesh.
#[derive(Component, Clone, Copy)]
#[component(on_discard = release, clone_behavior = Ignore)]
pub(super) struct PoseSlot(u16);

impl PoseSlot {
    pub(super) fn tag(self) -> MeshTag {
        MeshTag::new(u32::from(self.0))
    }
}

#[cfg(any(test, all(feature = "parallel-playback", not(target_arch = "wasm32"))))]
pub(crate) mod staging;

impl PoseTable {
    fn prepare<'a>(
        &self,
        buffers: &'a mut Assets<ShaderBuffer>,
    ) -> Option<(bevy::asset::AssetMut<'a, ShaderBuffer>, usize)> {
        let mut buffer = buffers.get_mut(self.buffer.as_ref()?)?;
        let count = self.next as usize;
        let initialized = buffer.cast_slice::<Pose>().map_or(0, <[Pose]>::len);
        if initialized < count {
            // Geometric growth must also fit non-power-of-two binding limits.
            let capacity = self.next.next_power_of_two().min(self.limit);
            buffer.resize(u64::from(self.next) * POSE_BYTES);
            buffer.resize_buffer(u64::from(capacity) * POSE_BYTES);
        }

        Some((buffer, initialized))
    }

    pub(super) fn configure_renderer(&mut self, buffer_bytes: u64, binding_bytes: u64) {
        let rows = buffer_bytes.min(binding_bytes) / POSE_BYTES;
        self.limit = u32::try_from(rows).unwrap_or(u32::MAX).min(MAX_POSE_SLOTS);
    }

    pub(super) fn allocate(
        &mut self,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<(PoseSlot, Handle<ShaderBuffer>), AllocationError> {
        let index = if let Some(index) = self.free.pop() {
            index
        } else {
            let index = u16::try_from(self.next)
                .ok()
                .filter(|_| self.next < self.limit)
                .ok_or(AllocationError::PoseTableFull { limit: self.limit })?;
            self.next += 1;
            index
        };
        let handle = self.buffer.get_or_insert_with(|| {
            let mut buffer = ShaderBuffer::from(Vec::<Pose>::new());
            buffer.label = "voxel poses".into();
            buffers.add(buffer)
        });
        Ok((PoseSlot(index), handle.clone()))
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
        *table = PoseTable {
            limit: table.limit,
            ..default()
        };
    }
}

pub(super) fn upload(
    table: Res<PoseTable>,
    settings: Res<VoxelRenderSettings>,
    mut previous_bypass: Local<bool>,
    characters: Query<(Ref<PoseSlot>, Ref<SkeletonData>)>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    #[cfg(test)]
    let _timer = crate::animation::profile::UPLOAD.start();
    let Some((mut buffer, initialized)) = table.prepare(&mut buffers) else {
        return;
    };
    let bypass = settings.bypass_skinning;
    let refresh = *previous_bypass != bypass || table.is_added();
    *previous_bypass = bypass;

    // AssetMut reports a modification on mutable dereference. Compare first
    // so that a fully paused scene produces no upload.
    for (slot, skeleton) in &characters {
        // A new lease can reuse a populated row. A recreated buffer can
        // instead have existing leases but no initialised rows.
        let index = usize::from(slot.0);
        if !refresh
            && index < initialized
            && !slot.is_changed()
            && (bypass || !skeleton.is_changed())
        {
            continue;
        }
        let bones = if bypass {
            &[Mat4::IDENTITY; MAX_BONES]
        } else {
            &skeleton.skin_matrices
        };
        let Some(poses) = buffer.cast_slice::<Pose>() else {
            return;
        };
        #[cfg(test)]
        crate::animation::profile::COMPARES.record();
        if &poses[index] != bones
            && let Some(poses) = buffer.cast_slice_mut::<Pose>()
        {
            poses[index] = *bones;
            #[cfg(test)]
            crate::animation::profile::WRITES.record();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};

    #[test]
    fn rows_follow_skeleton_edits_bypass_recycling_and_buffer_recreation() {
        let mut app = App::new();
        let mut table = PoseTable::default();
        let mut buffers = Assets::default();
        let (first, handle) = table.allocate(&mut buffers).unwrap();
        let (second, _) = table.allocate(&mut buffers).unwrap();
        app.insert_resource(table)
            .insert_resource(buffers)
            .init_resource::<VoxelRenderSettings>()
            .add_systems(Update, upload);
        let a = app.world_mut().spawn((first, SkeletonData::default())).id();
        let b = app
            .world_mut()
            .spawn((second, SkeletonData::default()))
            .id();
        let read = |app: &App| {
            let buffer = app
                .world()
                .resource::<Assets<ShaderBuffer>>()
                .get(&handle)
                .unwrap();
            let rows = buffer.cast_slice::<Pose>().unwrap();
            [rows[0][0], rows[1][0]]
        };
        app.update();
        assert_eq!(read(&app), [Mat4::IDENTITY; 2]);
        let pose = Mat4::from_translation(Vec3::X);
        app.world_mut()
            .get_mut::<SkeletonData>(a)
            .unwrap()
            .skin_matrices[0] = pose;
        app.update();
        assert_eq!(read(&app), [pose, Mat4::IDENTITY]);
        app.world_mut()
            .resource_mut::<VoxelRenderSettings>()
            .bypass_skinning = true;
        app.update();
        assert_eq!(read(&app), [Mat4::IDENTITY; 2]);
        app.world_mut()
            .resource_mut::<VoxelRenderSettings>()
            .bypass_skinning = false;
        app.update();
        assert_eq!(read(&app), [pose, Mat4::IDENTITY]);
        app.world_mut()
            .resource_mut::<Assets<ShaderBuffer>>()
            .insert(handle.id(), ShaderBuffer::from(Vec::<Pose>::new()))
            .unwrap();
        app.update();
        assert_eq!(read(&app), [pose, Mat4::IDENTITY]);

        // Give an already clean skeleton the first actor's populated slot.
        app.world_mut().despawn(a);
        let (lease, _) = app
            .world_mut()
            .resource_scope(|world, mut table: Mut<PoseTable>| {
                table
                    .allocate(&mut world.resource_mut::<Assets<ShaderBuffer>>())
                    .unwrap()
            });
        assert_eq!(lease.0, first.0);
        app.world_mut().entity_mut(b).insert(lease);
        app.update();
        assert_eq!(read(&app), [Mat4::IDENTITY; 2]);
    }

    #[test]
    fn last_pose_slot_does_not_wrap_into_the_first() {
        let mut table = PoseTable::default();
        table.configure_renderer(u64::MAX, u64::MAX);
        let mut buffers = Assets::default();
        // Only lease rows. No large buffer or world is needed for this boundary.
        for index in 0..=u16::MAX {
            let (slot, _) = table.allocate(&mut buffers).unwrap();
            assert_eq!(slot.tag().value, u32::from(index));
        }
        assert!(matches!(
            table.allocate(&mut buffers),
            Err(AllocationError::PoseTableFull { limit: 65_536 })
        ));
        assert_eq!(table.next, 65_536);
        assert_eq!(buffers.len(), 1);
    }

    #[test]
    fn smaller_device_limit_caps_growth_and_allows_reuse_after_spawn_failure() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
        ))
        .init_asset::<ShaderBuffer>()
        .add_plugins(VoxelAnimPlugin);
        let world = app.world_mut();
        let mut table = world.resource_mut::<PoseTable>();
        table.configure_renderer(POSE_BYTES - 1, u64::MAX);
        assert_eq!(table.limit, 0);
        table.configure_renderer(u64::MAX, 3 * POSE_BYTES + 1);
        let model = world
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap());
        let animation = world
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(parse_animation_asset(include_str!("../examples/assets/arm.animations")).unwrap());
        let spawn = |app: &mut App| {
            let id = spawn_voxel_character(
                &mut app.world_mut().commands(),
                model.clone(),
                animation.clone(),
                "swing",
                Transform::IDENTITY,
            );
            app.world_mut().flush();
            app.update();
            id
        };
        let [first, second, third, failed] = std::array::from_fn(|_| spawn(&mut app));
        let world = app.world_mut();
        let handle = world.resource::<PoseTable>().buffer.as_ref().unwrap();
        assert_eq!(
            world
                .resource::<Assets<ShaderBuffer>>()
                .get(handle)
                .unwrap()
                .buffer_size(),
            3 * POSE_BYTES
        );
        let failure = world.get::<VoxelSpawnFailed>(failed).unwrap();
        assert!(matches!(
            failure.reason,
            VoxelSpawnError::Allocation(AllocationError::PoseTableFull { limit: 3 })
        ));
        assert!(world.get::<PendingVoxelCharacter>(failed).is_none());
        assert!(world.get::<PoseSlot>(failed).is_none());
        assert!(world.get::<SkeletonData>(failed).is_none());
        assert!(world.get::<AnimationPlayer>(failed).is_none());
        assert!(world.get::<crate::VoxelCount>(failed).is_none());
        assert!(world.get::<Children>(failed).is_none());
        world.despawn(second);
        let replacement = spawn(&mut app);
        for (id, slot) in [(first, 0), (replacement, 1), (third, 2)] {
            assert_eq!(app.world().get::<PoseSlot>(id).unwrap().0, slot);
            app.world_mut().despawn(id);
        }
        let reset = app.world().resource::<PoseTable>();
        assert_eq!(reset.next, 0);
        assert_eq!(reset.limit, 3);
        assert!(reset.buffer.is_none());
        let world = app.world_mut();
        assert_eq!(
            world.query::<&crate::BillboardDraw>().iter(world).count(),
            0
        );
    }
}
