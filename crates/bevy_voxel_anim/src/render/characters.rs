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

// Half-open row ranges, independent of extraction order and GPU capacity.
// No ranges means no writes. One range spanning every row means a full write.
fn planned_writes(dirty: &[bool]) -> impl Iterator<Item = Range<usize>> {
    let mut end = 0;
    dirty.chunk_by(|a, b| a == b).filter_map(move |run| {
        let start = end;
        end += run.len();
        run[0].then_some(start..end)
    })
}

// Trial limits for updates to an existing buffer. Replacement buffers always
// need the entire populated span, regardless of which rows changed.
const WRITE_BUDGET: usize = 8;
const MAX_GAP_ROWS: usize = 1;

fn budgeted_writes<const B: usize>(
    dirty: &[bool],
    max_gap: usize,
) -> impl Iterator<Item = Range<usize>> {
    const { assert!(B >= 1) };

    let mut runs = planned_writes(dirty);
    let mut gaps = [const { 0..0 }; B];
    let mut count = 0;
    let mut start = 0;
    if let Some(first) = runs.next() {
        start = first.start;
        let mut end = first.end;
        for run in runs {
            let gap = end..run.start;
            end = run.end;
            if gap.len() <= max_gap {
                continue;
            }

            // Each skipped gap saves its length in rows. Keep the largest B - 1,
            // placing ties after earlier gaps so the earlier slots win.
            let index = gaps[..count].partition_point(|kept| kept.len() >= gap.len());
            if index < B - 1 {
                count = (count + 1).min(B - 1);
                gaps[index..count].rotate_right(1);
                gaps[index] = gap;
            }
        }
        gaps[..count].sort_unstable_by_key(|gap| gap.start);
        // The final boundary closes the last write at the last dirty row.
        gaps[count] = end..end;
        count += 1;
    }

    gaps.into_iter().take(count).map(move |gap| {
        let write = start..gap.start;
        start = gap.end;
        write
    })
}

pub(super) fn instances(slot: u32) -> Option<Range<u32>> {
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
    // One flag per slot keeps pending changes in row order across extractions.
    dirty: Vec<bool>,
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
            dirty: Vec::new(),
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
                self.dirty[*slot as usize] = false;
                self.free.push(*slot);
                false
            }
        });
        self.rows.truncate(end);
        self.dirty.truncate(end);
        self.free.retain(|&slot| (slot as usize) < end);

        for (entity, record) in self.requested.drain() {
            if let Some(&slot) = self.slots.get(&entity) {
                // Compare the exact packed GPU bytes, including quantised appearance.
                let index = slot as usize;
                let previous = &mut self.rows.values_mut()[index];
                if bytemuck::bytes_of(previous) != bytemuck::bytes_of(&record) {
                    *previous = record;
                    self.dirty[index] = true;
                }
                continue;
            }
            let slot = if let Some(slot) = self.free.pop() {
                self.rows.set(slot, record);
                self.dirty[slot as usize] = true;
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
                self.dirty.push(true);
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
        let len = self.rows.len();
        self.rows
            .reserve(len.next_power_of_two().min(limit), device);

        if let Some((id, _)) = &self.binding
            && self.rows.buffer().is_some_and(|buffer| buffer.id() == *id)
        {
            // An empty plan leaves the current buffer and its binding ready for reuse.
            // A merged range resends the CPU copy of clean rows and cleared holes.
            // Only live owners can resolve a draw, even after a hole is rewritten.
            for range in budgeted_writes::<WRITE_BUDGET>(&self.dirty, MAX_GAP_ROWS) {
                if range == (0..len) {
                    self.rows.write_buffer(device, queue);
                    break;
                }
                // Bevy slices the populated CPU rows, which can be shorter than capacity.
                if range.end > len || self.rows.write_buffer_range(queue, range).is_err() {
                    // This later write supersedes any ranges already queued for this frame.
                    warn_once!(
                        "Could not upload a voxel character range, refreshing the full table"
                    );
                    self.rows.write_buffer(device, queue);
                    break;
                }
            }
        } else {
            // A replacement buffer contains none of the previous frame's unchanged rows.
            self.rows.write_buffer(device, queue);
            let Some(buffer) = self.rows.buffer() else {
                self.binding = None;
                return;
            };
            let group = device.create_bind_group(
                "voxel characters",
                layout,
                &BindGroupEntries::single(buffer.as_entire_binding()),
            );
            self.binding = Some((buffer.id(), group));
        }
        self.dirty.fill(false);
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
    fn planned_writes_cover_each_dirty_run_once() {
        use std::iter::once;

        fn check(len: usize, edits: &[usize], expected: impl IntoIterator<Item = Range<usize>>) {
            let mut dirty = vec![false; len];
            for &slot in edits {
                dirty[slot] = true;
            }
            assert!(
                planned_writes(&dirty).eq(expected),
                "edits {edits:?} in {len} rows"
            );
        }

        check(0, &[], []);
        check(8, &[], []);
        check(8, &[2], once(2..3));
        check(8, &[3, 1, 2], once(1..4));
        check(8, &[7, 3, 4, 3], [3..5, 7..8]);
        check(8, &[0, 2, 4, 6], [0..1, 2..3, 4..5, 6..7]);
        check(1, &[0], once(0..1));
        check(4, &[2, 1, 0, 3], once(0..4));
    }

    fn planned_cost(dirty: &[bool]) -> (usize, usize) {
        planned_writes(dirty).fold((0, 0), |(calls, bytes), range| {
            (calls + 1, bytes + range.len() * size_of::<Character>())
        })
    }

    #[test]
    fn planned_writes_trade_calls_for_bytes_on_the_full_grid() {
        let mut dirty = [false; 266];
        let full_bytes = dirty.len() * size_of::<Character>();
        assert_eq!(full_bytes, 17_024);
        assert_eq!(planned_cost(&dirty), (0, 0));
        for slot in [7, 3, 4, 3] {
            dirty[slot] = true;
        }
        assert_eq!(planned_cost(&dirty), (2, 192));
        for (slot, flag) in dirty.iter_mut().enumerate() {
            *flag = slot % 2 == 0;
        }
        assert_eq!(planned_cost(&dirty), (133, full_bytes / 2));
        dirty.fill(true);
        assert_eq!(planned_cost(&dirty), (1, full_bytes));
    }

    #[test]
    fn budgeted_writes_merge_short_gaps_then_keep_the_largest_in_slot_order() {
        use std::iter::once;

        assert!(budgeted_writes::<8>(&[], 1).next().is_none());
        assert!(budgeted_writes::<8>(&[false; 8], 1).next().is_none());
        assert!(budgeted_writes::<8>(&[false, true, false], 1).eq(once(1..2)));
        assert!(budgeted_writes::<8>(&[true; 8], 1).eq(once(0..8)));

        let alternating: [bool; 266] = std::array::from_fn(|slot| slot % 2 == 0);
        assert!(budgeted_writes::<8>(&alternating, 1).eq(once(0..265)));
        assert!(budgeted_writes::<1>(&alternating, 0).eq(once(0..265)));
        // Eight runs fit exactly. With a ninth, bridge the last of eight equal gaps.
        let first_eight = (0..8).map(|i| 2 * i..2 * i + 1);
        assert!(budgeted_writes::<8>(&alternating[..16], 0).eq(first_eight.clone()));
        assert!(
            budgeted_writes::<8>(&alternating[..18], 0).eq(first_eight.take(7).chain(once(14..17)))
        );

        // Gaps of 5, 6 and 15. A three-write budget costs five extra rows.
        let mut dirty = [false; 35];
        for slot in [1, 2, 8, 15, 31, 32] {
            dirty[slot] = true;
        }
        assert!(budgeted_writes::<3>(&dirty, 1).eq([1..9, 15..16, 31..33]));
        assert!(budgeted_writes::<3>(&dirty, 6).eq([1..16, 31..33]));
        assert!(budgeted_writes::<1>(&dirty, 1).eq(once(1..33)));
    }

    // Try every legal split between dirty slots, independently of the run planner.
    fn minimum_rows(slots: &[usize], max_gap: usize, budget: usize) -> usize {
        let Some((&first, &last)) = slots.first().zip(slots.last()) else {
            return 0;
        };
        let mut best = last - first + 1;
        if budget > 1 {
            for i in 1..slots.len() {
                if slots[i] - slots[i - 1] - 1 > max_gap {
                    let left = slots[i - 1] - first + 1;
                    best = best.min(left + minimum_rows(&slots[i..], max_gap, budget - 1));
                }
            }
        }
        best
    }

    #[test]
    fn budgeted_writes_minimise_rows_across_all_small_partitions() {
        fn check<const B: usize>(dirty: &[bool], slots: &[usize], max_gap: usize) {
            let writes: Vec<_> = budgeted_writes::<B>(dirty, max_gap).collect();
            assert!(writes.len() <= B);
            assert!(
                writes
                    .iter()
                    .all(|r| !r.is_empty() && dirty[r.start] && dirty[r.end - 1])
            );
            assert!(writes.windows(2).all(|w| w[0].end + max_gap < w[1].start));
            assert!(
                slots
                    .iter()
                    .all(|slot| writes.iter().any(|r| r.contains(slot)))
            );
            assert_eq!(
                writes.iter().map(ExactSizeIterator::len).sum::<usize>(),
                minimum_rows(slots, max_gap, B),
                "slots {slots:?}, gap {max_gap}, budget {B}, writes {writes:?}"
            );
        }

        for mask in 0..(1 << 10) {
            let dirty: [bool; 10] = std::array::from_fn(|slot| mask & (1 << slot) != 0);
            let slots: Vec<_> = (0..dirty.len()).filter(|&i| dirty[i]).collect();
            for gap in [0, 8, 4, 2, 6, 1, 3, 5, 7] {
                check::<1>(&dirty, &slots, gap);
                check::<2>(&dirty, &slots, gap);
                check::<3>(&dirty, &slots, gap);
                check::<4>(&dirty, &slots, gap);
                check::<8>(&dirty, &slots, gap);
            }
        }
    }

    #[test]
    fn dirty_rows_follow_the_packed_character_bytes() {
        use crate::SkinnedUniforms;

        let mut table = CharacterTable::default();
        let entity = World::new().spawn_empty().id();
        let pack =
            |appearance| Character::new(&GlobalTransform::IDENTITY, 0, 0, &appearance).unwrap();
        let base = pack(SkinnedUniforms::default());
        let mut changed = |record| {
            table.request(entity, record);
            table.sync(1);
            // Simulate consumption between independent edits.
            std::mem::take(&mut table.dirty[0])
        };
        assert!(changed(base));
        assert!(!changed(base));

        // Exercise every word in the 64-byte record independently.
        for word in 0..16 {
            let mut edited = base;
            bytemuck::bytes_of_mut(&mut edited)[word * 4] ^= 1;
            assert!(changed(edited), "word {word}");
            assert!(changed(base));
        }
        for appearance in [
            SkinnedUniforms {
                outline_color: Vec4::new(0.001, 0., 0., 1.),
                ..default()
            },
            SkinnedUniforms {
                point_size: 1.500_01,
                ..default()
            },
        ] {
            assert!(!changed(pack(appearance)));
        }
        for edited in [
            Character::new(&GlobalTransform::IDENTITY, 1, 0, &default()).unwrap(),
            Character::new(&GlobalTransform::IDENTITY, 0, 1, &default()).unwrap(),
            pack(SkinnedUniforms {
                bone_color_mode: 1,
                ..default()
            }),
            pack(SkinnedUniforms {
                outline_depth_offset: 3.,
                ..default()
            }),
            pack(SkinnedUniforms {
                outline_offset: 0.4,
                ..default()
            }),
        ] {
            assert!(changed(edited));
            assert!(changed(base));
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
        assert_eq!(table.dirty, [true]);
        table.dirty.fill(false);
        for (entity, offset) in [(live, 1), (photo, 2), (other_photo, 3)] {
            table.request(entity, record(offset));
        }
        table.sync(3);
        assert_eq!(table.slots[&live], 0);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.dirty, [false, true, true]);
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
        assert_eq!(table.dirty, [false, false, true]);
        table.dirty.fill(false);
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
        assert_eq!(table.dirty, [false, true, false]);
        table.dirty.fill(false);
        // The new owner needs an initial write even with identical packed bytes.
        let replacement =
            Entity::from_index_and_generation(next.index(), next.generation().after_versions(1));
        table.request(live, record(1));
        table.request(replacement, record(5));
        table.sync(3);
        assert!(!table.slots.contains_key(&next));
        assert_eq!(table.slots[&replacement], 1);
        assert_eq!(table.rows.values()[1].point_offset, 5);
        assert_eq!(table.dirty, [false, true]);
        table.request(live, record(1));
        table.sync(3);
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.dirty, [false]);
        table.sync(3);
        assert!(table.dirty.is_empty());
        assert!(table.slots.is_empty() && table.rows.is_empty() && table.free.is_empty());
    }

    #[test]
    fn visibility_and_draw_metadata_do_not_dirty_the_character() {
        use crate::{
            BillboardBuffers, BillboardDraw, VoxelBindGroups,
            point_pool::{PointPool, tests::point},
            render::extract_billboards,
        };
        use bevy::{
            ecs::system::RunSystemOnce,
            mesh::MeshTag,
            render::{MainWorld, storage::ShaderBuffer, sync_world::RenderEntity},
        };

        let mut render = World::new();
        render.init_resource::<CharacterTable>();
        render.init_resource::<VoxelBindGroups>();
        let entity = render.spawn_empty().id();
        let mut main = MainWorld::default();
        let source = main
            .spawn((
                RenderEntity::from(entity),
                MeshTag::new(0),
                crate::SkinnedUniforms::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();

        // Force separate pages at offset zero, including a different point count.
        let mut pool = PointPool::default();
        pool.configure_renderer(16, 16);
        let mut buffers = Assets::default();
        let one = pool.allocate(&[point(0)], &mut buffers).unwrap();
        let two = pool.allocate(&[point(1); 2], &mut buffers).unwrap();
        let other = pool.allocate(&[point(2); 2], &mut buffers).unwrap();
        assert_ne!(two.id(), other.id());
        let mut poses = |matrix| {
            buffers.add(ShaderBuffer::from(vec![
                [matrix; bevy_rwr_assets::MAX_BONES],
            ]))
        };
        let live = poses(Mat4::IDENTITY);
        let frozen = poses(Mat4::from_translation(Vec3::X));
        main.insert_resource(buffers);
        render.insert_resource(main);

        let mut extract = |points: &crate::PointAllocation,
                           poses: &Handle<ShaderBuffer>,
                           visibility: ViewVisibility| {
            assert_eq!(points.point_offset(), 0);
            let draw = BillboardBuffers {
                points: points.clone(),
                poses: poses.clone(),
            };
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert((
                    BillboardDraw {
                        point_count: points.point_count(),
                    },
                    draw.clone(),
                    visibility,
                ));
            render.run_system_once(extract_billboards).unwrap();
            assert_eq!(
                render.get::<BillboardBuffers>(entity),
                visibility.get().then_some(&draw)
            );
            let mut table = render.resource_mut::<CharacterTable>();
            table.sync(1);
            assert_eq!(table.row(entity).unwrap().0, 0);
            std::mem::take(&mut table.dirty[0])
        };
        assert!(extract(&one, &live, ViewVisibility::VISIBLE));
        assert!(!extract(&one, &live, ViewVisibility::HIDDEN));
        assert!(!extract(&one, &live, ViewVisibility::VISIBLE));
        assert!(!extract(&two, &live, ViewVisibility::VISIBLE));
        assert!(!extract(&other, &live, ViewVisibility::VISIBLE));
        assert!(!extract(&other, &frozen, ViewVisibility::VISIBLE));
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
    fn gpu_character_table_merges_across_live_and_retired_rows_before_reuse() {
        let gpu = new_device();
        let layout = gpu
            .0
            .create_bind_group_layout("test characters", &layout().entries);
        let mut world = World::new();
        let mut table = CharacterTable::default();
        let mut owners: [_; 6] = std::array::from_fn(|_| world.spawn_empty().id());
        for owner in owners {
            table.request(owner, record(1));
        }
        table.sync(6);
        table.upload(&gpu.0, &gpu.1, &layout, 6);
        owners.sort_unstable_by_key(|owner| table.slots[owner]);
        let group = table.draw(owners[0]).unwrap().group.id();
        let check = |table: &CharacterTable, expected: &[Character; 6]| {
            assert_eq!(table.binding.as_ref().unwrap().1.id(), group);
            assert_eq!(
                read_buffer(&gpu, table.rows.buffer().unwrap()),
                bytemuck::cast_slice::<_, u8>(expected)
            );
        };

        // Write 0..2 and 4..5. Row 2 is retired, so its old GPU bytes distinguish
        // sparse writes from an accidental full write of the cleared CPU row.
        let mut expected = [record(1); 6];
        expected[0] = record(2);
        expected[1] = record(3);
        expected[4] = record(4);
        let retired = owners[2];
        for &slot in &[5, 4, 3, 1, 0] {
            table.request(owners[slot], expected[slot]);
        }
        table.sync(6);
        assert_eq!(planned_cost(&table.dirty), (2, 192));
        table.upload(&gpu.0, &gpu.1, &layout, 6);
        check(&table, &expected);
        assert!(table.draw(retired).is_none());

        // A clean frame restores readiness without rewriting the hole.
        for &slot in &[0, 1, 3, 4, 5] {
            table.request(owners[slot], expected[slot]);
        }
        table.sync(6);
        assert_eq!(planned_cost(&table.dirty), (0, 0));
        assert!(table.draw(owners[1]).is_none());
        table.upload(&gpu.0, &gpu.1, &layout, 6);
        assert!(table.draw(owners[1]).is_some());
        check(&table, &expected);

        // Now merge 1..6 across both the retired slot and an unchanged live row.
        // The cleared hole must reach the GPU without making its old owner drawable.
        expected[1] = record(6);
        expected[2] = Character::default();
        expected[3] = record(7);
        expected[5] = record(8);
        for &slot in &[0, 1, 3, 4, 5] {
            table.request(owners[slot], expected[slot]);
        }
        table.sync(6);
        assert_eq!(planned_cost(&table.dirty), (3, 192));
        assert!(
            budgeted_writes::<WRITE_BUDGET>(&table.dirty, MAX_GAP_ROWS).eq(std::iter::once(1..6))
        );
        table.upload(&gpu.0, &gpu.1, &layout, 6);
        check(&table, &expected);
        assert!(table.draw(retired).is_none());
        assert_eq!(table.draw(owners[4]).unwrap().instances, 8..10);

        owners[2] = world.spawn_empty().id();
        expected[2] = record(5);
        for (owner, row) in owners.into_iter().zip(expected) {
            table.request(owner, row);
        }
        table.sync(6);
        assert!(table.draw(owners[2]).is_none());
        table.upload(&gpu.0, &gpu.1, &layout, 6);
        assert_eq!(table.draw(owners[2]).unwrap().instances, 4..6);
        assert!(table.draw(retired).is_none());
        check(&table, &expected);
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn gpu_character_table_budget_bridges_only_the_last_equal_gap() {
        // One more run than the budget, with gaps too wide for automatic merging.
        const STRIDE: usize = MAX_GAP_ROWS + 2;
        const LEN: usize = WRITE_BUDGET * STRIDE + 1;
        let gpu = new_device();
        let layout = gpu
            .0
            .create_bind_group_layout("test characters", &layout().entries);
        let mut world = World::new();
        let mut table = CharacterTable::default();
        let mut owners: [_; LEN] = std::array::from_fn(|_| world.spawn_empty().id());
        for owner in owners {
            table.request(owner, record(1));
        }
        table.sync(LEN);
        table.upload(&gpu.0, &gpu.1, &layout, LEN);
        let group = table.binding.as_ref().unwrap().1.id();
        owners.sort_unstable_by_key(|owner| table.slots[owner]);

        // Retire a slot in each gap. Only the last hole should be overwritten.
        let mut expected = [record(1); LEN];
        for (slot, owner) in owners.into_iter().enumerate() {
            match slot % STRIDE {
                0 => expected[slot] = record(2),
                1 => continue,
                _ => {}
            }
            table.request(owner, expected[slot]);
        }
        table.sync(LEN);
        assert_eq!(planned_writes(&table.dirty).count(), WRITE_BUDGET + 1);
        table.upload(&gpu.0, &gpu.1, &layout, LEN);
        expected[LEN - STRIDE] = Character::default();
        assert_eq!(
            read_buffer(&gpu, table.rows.buffer().unwrap()),
            bytemuck::cast_slice::<_, u8>(&expected)
        );
        assert_eq!(table.binding.as_ref().unwrap().1.id(), group);
        for (slot, owner) in owners.into_iter().enumerate() {
            assert_eq!(table.draw(owner).is_some(), slot % STRIDE != 1);
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn gpu_character_table_invalid_range_restores_the_populated_span() {
        let gpu = new_device();
        let layout = gpu
            .0
            .create_bind_group_layout("test characters", &layout().entries);
        let mut world = World::new();
        let mut table = CharacterTable::default();
        for _ in 0..5 {
            table.request(world.spawn_empty().id(), record(1));
        }
        table.sync(8);
        table.upload(&gpu.0, &gpu.1, &layout, 8);
        let owners: Vec<_> = table.slots.keys().copied().collect();
        for owner in owners {
            match table.slots[&owner] {
                0 | 2 => table.request(owner, record(2)),
                4 => table.request(owner, record(1)),
                _ => {}
            }
        }
        table.sync(8);
        // After the merged 0..3 write, force an invalid range inside GPU capacity.
        // Only full recovery can clear the retired row at slot 3.
        table.dirty.push(true);
        assert!(budgeted_writes::<WRITE_BUDGET>(&table.dirty, MAX_GAP_ROWS).eq([0..3, 5..6]));
        table.upload(&gpu.0, &gpu.1, &layout, 8);
        let bytes = read_buffer(&gpu, table.rows.buffer().unwrap());
        let hole = Character::default();
        assert_eq!(
            &bytes[..5 * size_of::<Character>()],
            bytemuck::cast_slice::<_, u8>(&[record(2), hole, record(2), hole, record(1)])
        );
        assert!(table.ready);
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
            let upload = |table: &mut CharacterTable, expected: &[bool]| {
                table.sync(3);
                assert_eq!(table.dirty, expected);
                table.upload(&gpu.0, &gpu.1, &layout, 3);
                assert!(table.dirty.iter().all(|dirty| !dirty));
            };
            table.request(live, sample());
            upload(&mut table, &[true]);
            let (old_buffer, old_group) = table.binding.clone().unwrap();
            table.request(live, sample());
            upload(&mut table, &[false]);
            assert_eq!(table.draw(live).unwrap().group.id(), old_group.id());
            table.request(live, record(7));
            upload(&mut table, &[true]);
            assert_eq!(old_group.id(), table.binding.as_ref().unwrap().1.id());
            let first = table.rows.buffer().unwrap().clone();
            // Growth must copy the unchanged live row to the new buffer too.
            table.request(live, record(7));
            table.request(frozen, record(9));
            upload(&mut table, &[false, true]);
            let (id, group) = table.binding.as_ref().unwrap();
            assert_ne!(*id, old_buffer);
            assert_ne!(group.id(), old_group.id());
            assert_eq!(read_buffer(&gpu, &first), bytemuck::bytes_of(&record(7)));
            let buffer = table.rows.buffer().unwrap();
            assert_eq!(*id, buffer.id());
            assert_eq!(
                read_buffer(&gpu, buffer),
                bytemuck::cast_slice::<_, u8>(&[record(7), record(9)])
            );
            table.request(live, record(7));
            table.request(frozen, record(10));
            upload(&mut table, &[false, true]);
            assert_eq!(
                read_buffer(&gpu, table.rows.buffer().unwrap()),
                bytemuck::cast_slice::<_, u8>(&[record(7), record(10)])
            );
            // Shrink the populated span without shrinking the retained GPU buffer.
            table.request(live, record(11));
            table.sync(3);
            assert!(table.rows.capacity() > table.rows.len());
            let full_bytes = table.rows.len() * size_of::<Character>();
            assert_eq!(planned_cost(&table.dirty), (1, full_bytes));
            table.upload(&gpu.0, &gpu.1, &layout, 3);
            upload(&mut table, &[]);
            assert!(table.binding.is_none());
            assert!(table.draw(live).is_none());
            assert!(table.draw(frozen).is_none());
        }
    }
}
