//! One storage row per render entity, independent of the view and pose buffer.
use super::{BillboardPipeline, Character, POSE_SLOT_MASK};
use bevy::{
    ecs::entity::EntityHashMap,
    prelude::*,
    render::{
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayout, BindGroupLayoutDescriptor,
            BindGroupLayoutEntries, BufferId, BufferUsages, PipelineCache, RawBufferVec,
            ShaderStages, binding_types::storage_buffer_read_only,
        },
        renderer::{RenderDevice, RenderQueue},
        view::VISIBILITY_RANGES_STORAGE_BUFFER_COUNT,
    },
};
use core::ops::Range;

fn instances(slot: u32) -> Option<Range<u32>> {
    let start = slot.checked_mul(2)?;
    Some(start..start.checked_add(2)?)
}

fn row_limit(max_size: u64, max_binding: u64, vertex_buffers: u32) -> usize {
    // Group 3 needs two storage bindings. Bevy can also use one in group 0.
    let visibility = u32::from(vertex_buffers >= VISIBILITY_RANGES_STORAGE_BUFFER_COUNT);
    if vertex_buffers < 3 + visibility {
        return 0;
    }
    let bytes = max_size.min(max_binding).min(isize::MAX as u64);
    let rows = bytes / size_of::<Character>() as u64;
    usize::try_from(rows.min(u64::from(u32::MAX / 2))).unwrap_or(0)
}

pub(super) fn capacity(device: &RenderDevice) -> usize {
    let limits = device.limits();
    row_limit(
        limits.max_buffer_size,
        limits.max_storage_buffer_binding_size,
        limits.max_storage_buffers_per_shader_stage,
    )
}

pub(super) fn layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "voxel characters",
        &BindGroupLayoutEntries::single(
            ShaderStages::VERTEX,
            storage_buffer_read_only::<Character>(false),
        ),
    )
}

pub(super) struct CharacterDraw<'a> {
    pub group: &'a BindGroup,
    pub instances: Range<u32>,
    pub pose_slot: u32,
}

#[derive(Resource)]
pub(super) struct CharacterTable {
    requested: EntityHashMap<Character>,
    slots: EntityHashMap<u32>,
    free: Vec<u32>,
    rows: RawBufferVec<Character>,
    ready: bool,
    binding: Option<(BufferId, BindGroup)>,
}

impl Default for CharacterTable {
    fn default() -> Self {
        let mut usage = BufferUsages::STORAGE;
        if cfg!(test) {
            usage |= BufferUsages::COPY_SRC;
        }
        let mut rows = RawBufferVec::new(usage);
        rows.set_label(Some("voxel characters"));
        Self {
            requested: default(),
            slots: default(),
            free: default(),
            rows,
            ready: false,
            binding: None,
        }
    }
}

impl CharacterTable {
    pub(super) fn request(&mut self, entity: Entity, character: Character) {
        self.ready = false;
        self.requested.insert(entity, character);
    }

    pub(super) fn row(&self, entity: Entity) -> Option<(u32, &Character)> {
        let slot = *self.slots.get(&entity)?;
        Some((slot, self.rows.values().get(slot as usize)?))
    }

    // Resolve at submission time. A phase item may outlive its original row.
    pub(super) fn draw(&self, entity: Entity) -> Option<CharacterDraw<'_>> {
        if !self.ready {
            return None;
        }
        let (_, group) = self.binding.as_ref()?;
        let (slot, character) = self.row(entity)?;
        Some(CharacterDraw {
            group,
            instances: instances(slot)?,
            pose_slot: character.packed_pose_palette_bias & POSE_SLOT_MASK,
        })
    }

    // Reconcile the complete extraction before reusing slots. A recycled entity
    // index with a new generation cannot resolve the old owner's draw.
    pub(super) fn sync(&mut self, limit: usize) {
        self.ready = false;
        let mut end = 0;
        self.slots.retain(|entity, slot| {
            if self.requested.contains_key(entity) {
                end = end.max(*slot as usize + 1);
                true
            } else {
                self.rows.set(*slot, Character::default());
                self.free.push(*slot);
                false
            }
        });
        self.rows.truncate(end);
        self.free.retain(|&slot| (slot as usize) < end);

        for (entity, record) in self.requested.drain() {
            if let Some(&slot) = self.slots.get(&entity) {
                self.rows.set(slot, record);
                continue;
            }
            let slot = if let Some(slot) = self.free.pop() {
                self.rows.set(slot, record);
                slot
            } else {
                let Ok(slot) = u32::try_from(self.rows.len()) else {
                    continue;
                };
                if self.rows.len() >= limit || instances(slot).is_none() {
                    error_once!("Voxel character table exceeds the device limit of {limit} rows");
                    continue;
                }
                self.rows.push(record);
                slot
            };
            self.slots.insert(entity, slot);
        }
    }

    fn upload(
        &mut self,
        device: &RenderDevice,
        queue: &RenderQueue,
        layout: &BindGroupLayout,
        limit: usize,
    ) {
        if self.rows.is_empty() {
            self.binding = None;
            return;
        }
        if self.rows.len() > self.rows.capacity() {
            self.rows
                .reserve(self.rows.len().next_power_of_two().min(limit), device);
        }
        // Queue writes precede this frame's draws and follow previous submissions.
        // On growth the old buffer stays alive for work already in flight.
        self.rows.write_buffer(device, queue);
        let Some(buffer) = self.rows.buffer() else {
            self.binding = None;
            return;
        };
        if self
            .binding
            .as_ref()
            .is_none_or(|(id, _)| *id != buffer.id())
        {
            let group = device.create_bind_group(
                "voxel characters",
                layout,
                &BindGroupEntries::single(buffer.as_entire_binding()),
            );
            self.binding = Some((buffer.id(), group));
        }
        self.ready = true;
    }
}

pub(super) fn prepare(
    mut table: ResMut<CharacterTable>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
    pipeline: Res<BillboardPipeline>,
) {
    let limit = pipeline.character_limit;
    table.sync(limit);
    if limit > 0 {
        let layout = cache.get_bind_group_layout(&pipeline.character);
        table.upload(&device, &queue, &layout, limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::tests::{new_device, read_buffer};
    use crate::render::uniform_tests::sample;
    use bevy::render::render_resource::{BindingType, BufferBindingType, encase};

    fn record(offset: u32) -> Character {
        Character {
            point_offset: offset,
            packed_pose_palette_bias: 0,
            ..sample()
        }
    }

    #[test]
    fn character_slots_follow_render_entities_across_views_and_captures() {
        let mut world = World::new();
        let live = world.spawn_empty().id();
        let photo = world.spawn_empty().id();
        let other_photo = world.spawn_empty().id();
        let mut table = CharacterTable::default();
        table.request(live, record(1));
        table.request(live, record(1));
        table.sync(3);
        assert_eq!(table.rows.len(), 1);
        for (entity, offset) in [(live, 1), (photo, 2), (other_photo, 3)] {
            table.request(entity, record(offset));
        }
        table.sync(3);
        assert_eq!(table.slots[&live], 0);
        assert_eq!(table.rows.len(), 3);
        // Retire the interior row while the other photograph remains live.
        let (retired, kept) = if table.slots[&photo] == 1 {
            (photo, other_photo)
        } else {
            (other_photo, photo)
        };
        world.despawn(retired);
        table.request(kept, record(4));
        table.request(live, record(1));
        table.sync(3);
        assert_eq!(table.slots[&kept], 2);
        assert_eq!(table.rows.values()[1].point_offset, 0);
        // Simulate immediate reuse without depending on Bevy's allocation order.
        let next = Entity::from_index_and_generation(
            retired.index(),
            retired.generation().after_versions(1),
        );
        for (entity, offset) in [(next, 5), (kept, 4), (live, 1)] {
            table.request(entity, record(offset));
        }
        table.sync(3);
        assert!(!table.slots.contains_key(&retired));
        assert_eq!(table.slots[&next], 1);
        assert_eq!(table.rows.values()[1].point_offset, 5);
        let replacement =
            Entity::from_index_and_generation(next.index(), next.generation().after_versions(1));
        table.request(live, record(1));
        table.request(replacement, record(6));
        table.sync(3);
        assert!(!table.slots.contains_key(&next));
        assert_eq!(table.slots[&replacement], 1);
        assert_eq!(table.rows.values()[1].point_offset, 6);
        table.request(live, record(1));
        table.sync(3);
        assert_eq!(table.rows.len(), 1);
        table.sync(3);
        assert!(table.slots.is_empty() && table.rows.is_empty() && table.free.is_empty());
    }

    #[test]
    fn instance_ranges_and_storage_limits_are_checked() {
        assert_eq!(instances(3), Some(6..8));
        let last = u32::MAX / 2 - 1;
        assert_eq!(instances(last), Some(u32::MAX - 3..u32::MAX - 1));
        assert!(instances(last + 1).is_none());
        assert!(instances(u32::MAX).is_none());
        assert_eq!(row_limit(128, 512, 2), 0);
        assert_eq!(row_limit(128, 512, 3), 2);
        assert_eq!(row_limit(512, 191, 4), 2);
        assert_eq!(row_limit(63, 512, 8), 0);
        let mut world = World::new();
        let old = world.spawn_empty().id();
        let new = world.spawn_empty().id();
        let mut table = CharacterTable::default();
        table.request(old, record(1));
        table.sync(1);
        table.request(old, record(2));
        table.request(new, record(3));
        table.sync(1);
        assert!(!table.slots.contains_key(&new));
        assert_eq!(table.rows.values()[0].point_offset, 2);
        table.request(new, record(3));
        table.sync(1);
        assert_eq!(table.slots[&new], 0);
        assert_eq!(table.rows.values()[0].point_offset, 3);
    }

    #[test]
    fn storage_layout_matches_both_character_records() {
        let records = [sample(), record(27)];
        let mut encoded = encase::StorageBuffer::new(Vec::<u8>::new());
        encoded.write(&records).unwrap();
        assert_eq!(size_of::<Character>(), 64);
        assert_eq!(
            encoded.into_inner(),
            bytemuck::cast_slice::<_, u8>(&records)
        );
        let shader = include_str!("../skinned_billboard.wesl");
        let fields = shader
            .split_once("struct Character {")
            .unwrap()
            .1
            .split_once('}')
            .unwrap()
            .0;
        assert_eq!(
            fields.split_whitespace().collect::<String>(),
            "world_from_local:mat3x4<f32>,packed_outline_color:u32,packed_pose_palette_bias:u32,point_offset:u32,packed_widths:u32,"
        );
        let layout = layout();
        let entry = &layout.entries[0];
        assert_eq!(entry.binding, 0);
        assert_eq!(entry.visibility, ShaderStages::VERTEX);
        assert!(matches!(entry.ty, BindingType::Buffer {
            ty: BufferBindingType::Storage {read_only:true},has_dynamic_offset:false,
            min_binding_size:Some(size)
        } if size.get()==64));
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn gpu_character_table_draws_use_current_slots_in_any_order() {
        let gpu = new_device();
        let layout = gpu
            .0
            .create_bind_group_layout("test characters", &layout().entries);
        let mut world = World::new();
        let mut table = CharacterTable::default();
        for _ in 0..4 {
            table.request(world.spawn_empty().id(), record(0));
        }
        table.sync(4);
        let owner = |index| {
            *table
                .slots
                .iter()
                .find(|(_, slot)| **slot == index)
                .unwrap()
                .0
        };
        let first = owner(1);
        let last = owner(3);
        let retired = owner(2);
        table.upload(&gpu.0, &gpu.1, &layout, 4);
        assert!(table.draw(retired).is_some());

        // Leave holes in rows 0 and 2. The retained binding must not expose last frame's rows.
        table.request(first, record(5));
        table.request(last, sample());
        assert!(table.draw(first).is_none());
        table.sync(4);
        assert!(table.draw(last).is_none());
        table.upload(&gpu.0, &gpu.1, &layout, 4);
        assert!(table.draw(retired).is_none());
        let group = table.binding.as_ref().unwrap().1.id();
        for (entity, range, pose) in [
            (last, 6..8, 7),
            (first, 2..4, 0),
            (first, 2..4, 0),
            (last, 6..8, 7),
        ] {
            let draw = table.draw(entity).unwrap();
            assert_eq!(draw.group.id(), group);
            assert_eq!(draw.instances, range);
            assert_eq!(draw.pose_slot, pose);
        }

        let replacement =
            Entity::from_index_and_generation(last.index(), last.generation().after_versions(1));
        table.request(replacement, record(0));
        table.sync(4);
        assert!(table.draw(replacement).is_none());
        table.upload(&gpu.0, &gpu.1, &layout, 4);
        assert!(table.draw(last).is_none());
        assert_eq!(table.draw(replacement).unwrap().instances, 0..2);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn gpu_character_table_upload_growth_and_recovery() {
        let mut world = World::new();
        let live = world.spawn_empty().id();
        let frozen = world.spawn_empty().id();
        // Reinitialise the GPU resource and re-extract the same entities on each device.
        for _ in 0..2 {
            let gpu = new_device();
            let mut table = CharacterTable::default();
            let layout = gpu
                .0
                .create_bind_group_layout("test characters", &layout().entries);
            let upload = |table: &mut CharacterTable| {
                table.sync(3);
                table.upload(&gpu.0, &gpu.1, &layout, 3);
            };
            table.request(live, sample());
            upload(&mut table);
            let (old_buffer, old_group) = table.binding.clone().unwrap();
            table.request(live, record(7));
            upload(&mut table);
            assert_eq!(old_group.id(), table.binding.as_ref().unwrap().1.id());
            let first = table.rows.buffer().unwrap().clone();
            table.request(live, record(8));
            table.request(frozen, record(9));
            upload(&mut table);
            let (id, group) = table.binding.as_ref().unwrap();
            assert_ne!(*id, old_buffer);
            assert_ne!(group.id(), old_group.id());
            assert_eq!(read_buffer(&gpu, &first), bytemuck::bytes_of(&record(7)));
            let buffer = table.rows.buffer().unwrap();
            assert_eq!(*id, buffer.id());
            assert_eq!(
                read_buffer(&gpu, buffer),
                bytemuck::cast_slice::<_, u8>(&[record(8), record(9)])
            );
            upload(&mut table);
            assert!(table.binding.is_none());
        }
    }
}
