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
    pub(super) fn slot_count(&self) -> usize {
        self.rows.len()
    }

    #[cfg(feature = "compute-rasterisation")]
    pub(super) fn extracted(&self, entity: Entity) -> Option<Character> {
        self.requested.get(&entity).copied()
    }

    pub(super) fn row_buffer(&self) -> Option<&bevy::render::render_resource::Buffer> {
        self.rows.buffer()
    }

    pub(super) fn request(&mut self, entity: Entity, character: Character) {
        self.ready = false;
        self.requested.insert(entity, character);
    }

    pub(super) fn slot(&self, entity: Entity) -> Option<u32> {
        self.slots.get(&entity).copied()
    }

    pub(super) fn row(&self, entity: Entity) -> Option<(u32, &Character)> {
        let slot = self.slot(entity)?;
        Some((slot, self.rows.values().get(slot as usize)?))
    }

    pub(super) fn ready_row(&self, entity: Entity) -> Option<(u32, &Character, &BindGroup)> {
        if !self.ready {
            return None;
        }
        let (_, group) = self.binding.as_ref()?;
        let (slot, character) = self.row(entity)?;
        Some((slot, character, group))
    }

    // Resolve at submission time. A phase item may outlive its original row.
    pub(super) fn draw(&self, entity: Entity) -> Option<CharacterDraw<'_>> {
        let (slot, character, group) = self.ready_row(entity)?;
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
mod tests;
