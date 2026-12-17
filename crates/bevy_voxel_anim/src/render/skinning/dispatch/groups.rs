//! Candidate multi-draw runs in the exact order of Bevy's opaque non-mesh draws.
//! Only the first item submits a run. The remaining phase items check its result.
use super::{DrawState, MultiDrawSupport};
use crate::BillboardCapture;
use crate::render::{
    DrawBillboard,
    characters::{self, CharacterTable},
    shared_index_buffer::SharedIndexBuffer,
};
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_phase::{DrawFunctions, TrackedRenderPass, ViewBinnedRenderPhases},
        render_resource::{
            BindGroupId, Buffer, BufferId, BufferUsages, DrawIndexedIndirectArgs, IndexFormat,
            RawBufferVec, RenderPipelineId,
        },
        renderer::{RenderDevice, RenderQueue},
        sync_world::MainEntity,
        view::{ExtractedView, NoIndirectDrawing},
    },
};
use core::{
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::render) struct DrawKey {
    pub(in crate::render) view: Entity,
    pub(in crate::render) pipeline: RenderPipelineId,
    pub(in crate::render) indices: BufferId,
    pub(in crate::render) format: IndexFormat,
    pub(in crate::render) characters: BindGroupId,
    // Canonical binding for the point page, posed centres and slot offsets.
    pub(in crate::render) posed: BindGroupId,
}

#[derive(Debug, PartialEq, Eq)]
struct Member {
    main: MainEntity,
    slot: u32,
    index_count: u32,
}

// A render command only has shared access to its resources. Record success
// per run so a skipped leader cannot suppress the remaining direct draws.
struct Run {
    key: DrawKey,
    range: Range<usize>,
    submitted: AtomicBool,
}

pub(in crate::render) struct Group<'a> {
    run: &'a Run,
    members: &'a [Member],
    buffer: &'a Buffer,
    count: u32,
}

impl<'a> Group<'a> {
    pub(in crate::render) fn covered(&self) -> bool {
        self.run.submitted.load(Ordering::Relaxed)
    }

    pub(in crate::render) fn submit(
        &self,
        pass: &mut TrackedRenderPass<'a>,
        main: MainEntity,
        key: DrawKey,
        capture: Option<&BillboardCapture>,
    ) -> bool {
        if self.run.key != key || self.members[0].main != main {
            return false;
        }
        let offset = (self.run.range.start * ARGUMENT_BYTES) as u64;
        pass.multi_draw_indexed_indirect(self.buffer, offset, self.count);
        self.record_submission(capture);
        trace!(
            "Submitted voxel multi-draw view={:?} offset={offset} count={}",
            key.view, self.count
        );
        true
    }

    fn record_submission(&self, capture: Option<&BillboardCapture>) {
        self.run.submitted.store(true, Ordering::Relaxed);
        if let Some(capture) = capture {
            for member in self.members {
                capture.record(member.main.id());
            }
        }
    }
}

#[derive(Resource)]
pub(in crate::render) struct DrawGroups {
    runs: Vec<Run>,
    by_draw: HashMap<(Entity, MainEntity), usize>,
    members: Vec<Member>,
    arguments: RawBufferVec<DrawIndexedIndirectArgs>,
}

const ARGUMENT_BYTES: usize = size_of::<DrawIndexedIndirectArgs>();
const _: () = assert!(ARGUMENT_BYTES == 20);

impl Default for DrawGroups {
    fn default() -> Self {
        let mut usage = BufferUsages::INDIRECT;
        if cfg!(test) {
            usage |= BufferUsages::COPY_SRC;
        }
        let mut arguments = RawBufferVec::new(usage);
        arguments.set_label(Some("voxel indexed draw arguments"));
        Self {
            runs: Vec::new(),
            by_draw: HashMap::default(),
            members: Vec::new(),
            arguments,
        }
    }
}

impl Member {
    fn argument(&self) -> Option<DrawIndexedIndirectArgs> {
        // SharedIndexBuffer::prefix checked the six indices per point against
        // the current allocation. Use the same layer range as draw_indexed.
        let layers = characters::instances(self.slot)?;
        Some(DrawIndexedIndirectArgs {
            index_count: self.index_count,
            instance_count: layers.end - layers.start,
            first_index: 0,
            base_vertex: 0,
            first_instance: layers.start,
        })
    }
}

impl DrawGroups {
    pub(in crate::render) fn lookup(&self, view: Entity, main: MainEntity) -> Option<Group<'_>> {
        let run = self.runs.get(*self.by_draw.get(&(view, main))?)?;
        let members = self.members.get(run.range.clone())?;
        Some(Group {
            run,
            members,
            buffer: self.arguments.buffer()?,
            count: u32::try_from(members.len()).ok()?,
        })
    }

    // Each run addresses the same half-open range in members and arguments.
    // GPU capacity can exceed this frame's length after a view disappears.
    fn encode(&mut self, max_bytes: u64) -> Option<usize> {
        self.arguments.clear();
        self.by_draw.clear();
        let bytes = self.members.len().checked_mul(ARGUMENT_BYTES)?;
        if bytes as u64 > max_bytes {
            return None;
        }
        for (index, run) in self.runs.iter_mut().enumerate() {
            *run.submitted.get_mut() = false;
            let key = &run.key;
            let range = &run.range;
            let members = self.members.get(range.clone())?;
            if members.is_empty() || range.start != self.arguments.len() {
                return None;
            }
            let count = u32::try_from(members.len()).ok()?;
            let offset = range.start * ARGUMENT_BYTES;
            for member in members {
                if self
                    .by_draw
                    .insert((key.view, member.main), index)
                    .is_some()
                {
                    return None;
                }
                self.arguments.push(member.argument()?);
            }
            trace!(
                "Voxel draw group {key:?} offset={offset} count={count} members={members:?} arguments={:?}",
                &self.arguments.values()[range.clone()]
            );
        }
        (self.arguments.len() == self.members.len()).then_some(bytes)
    }

    fn upload(&mut self, device: &RenderDevice, queue: &RenderQueue) {
        let Some(bytes) = self.encode(device.limits().max_buffer_size) else {
            // A partial list must never suppress a direct draw.
            self.arguments.clear();
            self.by_draw.clear();
            self.runs.clear();
            self.members.clear();
            warn_once!("Invalid or oversized voxel draw arguments, retaining direct draws");
            return;
        };
        if bytes > 0 {
            self.arguments.write_buffer(device, queue);
            trace!("Uploaded {bytes} bytes of voxel indexed draw arguments");
        }
    }

    // Never join across bins, even if a different draw function between them
    // uses none of our resources. A missing or direct-only item also ends a run.
    fn append_bin(&mut self, items: impl Iterator<Item = Option<(DrawKey, Member)>>) {
        let mut contiguous = false;
        for item in items {
            let Some((key, member)) = item else {
                contiguous = false;
                continue;
            };
            let index = self.members.len();
            self.members.push(member);
            if contiguous
                && let Some(run) = self.runs.last_mut()
                && run.key == key
            {
                run.range.end += 1;
            } else {
                self.runs.push(Run {
                    key,
                    range: index..index + 1,
                    submitted: AtomicBool::new(false),
                });
            }
            contiguous = true;
        }
    }
}

pub(in crate::render::skinning) fn prepare(
    phases: Res<ViewBinnedRenderPhases<Opaque3d>>,
    functions: Res<DrawFunctions<Opaque3d>>,
    views: Query<(Entity, &ExtractedView, Has<NoIndirectDrawing>)>,
    state: DrawState,
    characters: Res<CharacterTable>,
    indices: Res<SharedIndexBuffer>,
    mut groups: ResMut<DrawGroups>,
) {
    groups.members.clear();
    groups.runs.clear();
    let prepared = &state.prepared;
    if prepared.batches.is_empty() {
        return;
    }
    let draw = functions.read().id::<DrawBillboard>();
    for (view, camera, no_indirect) in &views {
        if state.pipelines.multi_draw.for_view(no_indirect) == MultiDrawSupport::DirectOnly {
            continue;
        }
        let Some(phase) = phases.get(&camera.retained_view_entity) else {
            continue;
        };
        // Mirror BinnedRenderPhase::render_non_meshes. Visibility, dispatch
        // and slot order can all differ from the depth-tie order here.
        for ((batch, _), bin) in &phase.non_mesh_items {
            if batch.draw_function != draw {
                continue;
            }
            let Some(pipeline) = state.pipelines.posed_pipeline(&state.cache, batch.pipeline)
            else {
                continue;
            };
            groups.append_bin(bin.entities.iter().map(|(&main, &entity)| {
                // Dispatch already validated the page, pose and point range.
                let input = prepared.inputs.get(*prepared.by_entity.get(&entity)?)?;
                let posed = prepared.batches.get(&input.pair)?;
                let character = characters.draw(entity)?;
                let (buffer, format, index_count) = indices.prefix(input.job.z as usize)?;
                let key = DrawKey {
                    view,
                    pipeline: pipeline.id(),
                    indices: buffer.id(),
                    format,
                    characters: character.group.id(),
                    posed: posed.draw.id(),
                };
                Some((
                    key,
                    Member {
                        main,
                        slot: input.slot,
                        index_count,
                    },
                ))
            }));
        }
    }
}

pub(in crate::render::skinning) fn upload(
    mut groups: ResMut<DrawGroups>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    groups.upload(&device, &queue);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(groups: &DrawGroups) -> Vec<(DrawKey, Range<usize>)> {
        groups
            .runs
            .iter()
            .map(|run| (run.key, run.range.clone()))
            .collect()
    }

    fn key() -> DrawKey {
        DrawKey {
            view: Entity::from_bits(1),
            pipeline: RenderPipelineId::new(),
            indices: BufferId::new(),
            format: IndexFormat::Uint16,
            characters: BindGroupId::new(),
            posed: BindGroupId::new(),
        }
    }

    fn member(slot: u32) -> Member {
        Member {
            main: Entity::from_bits(100 + u64::from(slot)).into(),
            slot,
            index_count: 6 * (slot + 1),
        }
    }

    #[test]
    fn sparse_slots_and_repeated_views_address_the_same_character_rows() {
        let mut groups = DrawGroups::default();
        let a = key();
        let b = DrawKey {
            view: Entity::from_bits(2),
            ..a
        };
        groups.append_bin([Some((a, member(9))), Some((a, member(2)))].into_iter());
        groups.append_bin(std::iter::once(Some((b, member(9)))));
        assert_eq!(groups.encode(60), Some(60));
        // Read the five words as the backend sees them, including the second
        // camera's first command at byte 40. Slot 9 must select instances 18,19.
        let words: &[u32] = bytemuck::cast_slice(groups.arguments.values());
        assert_eq!(words, &[60, 2, 0, 0, 18, 18, 2, 0, 0, 4, 60, 2, 0, 0, 18]);
    }

    #[test]
    fn duplicate_draw_in_one_view_cannot_suppress_a_direct_draw() {
        let mut groups = DrawGroups::default();
        let a = key();
        groups.append_bin([Some((a, member(9))), None, Some((a, member(9)))].into_iter());
        assert_eq!(groups.encode(40), None);
    }

    #[test]
    #[ignore = "requires an indirect-capable graphics adapter"]
    fn submission_covers_followers_and_the_requested_capture_only_in_its_view_and_frame() {
        let gpu = crate::point_pool::tests::new_device();
        let mut groups = DrawGroups::default();
        let a = key();
        let b = DrawKey {
            view: Entity::from_bits(2),
            ..a
        };
        let leader = member(9).main;
        let follower = member(2).main;
        let capture = BillboardCapture::new(follower.id());
        groups.append_bin([Some((a, member(9))), Some((a, member(2)))].into_iter());
        groups.append_bin(std::iter::once(Some((b, member(9)))));
        groups.upload(&gpu.0, &gpu.1);

        groups
            .lookup(b.view, leader)
            .unwrap()
            .record_submission(Some(&capture));
        assert!(!capture.submitted(follower.id()));
        assert!(!groups.lookup(a.view, follower).unwrap().covered());
        groups
            .lookup(a.view, leader)
            .unwrap()
            .record_submission(Some(&capture));
        assert!(capture.submitted(follower.id()));
        assert!(groups.lookup(a.view, follower).unwrap().covered());

        groups.upload(&gpu.0, &gpu.1);
        assert!(!groups.lookup(a.view, follower).unwrap().covered());
    }

    #[test]
    fn argument_limits_reject_oversize_frames_bad_runs_and_slot_overflow() {
        let mut groups = DrawGroups::default();
        let a = key();
        groups.append_bin((0..266).map(|slot| Some((a, member(slot)))));
        assert_eq!(groups.encode(5_320), Some(5_320));
        assert_eq!(groups.encode(5_319), None);
        for invalid in [0..0, 1..266, 0..265, 0..267] {
            groups.runs[0].range = invalid;
            assert_eq!(groups.encode(5_320), None);
        }
        let mut last = member(0);
        last.slot = u32::MAX / 2 - 1;
        assert_eq!(last.argument().unwrap().first_instance, u32::MAX - 3);
        last.slot += 1;
        assert!(last.argument().is_none());
        last.slot = u32::MAX;
        assert!(last.argument().is_none());
    }

    #[test]
    #[ignore = "requires an indirect-capable graphics adapter"]
    fn gpu_arguments_preserve_order_across_growth_and_clear_invalid_frames() {
        use crate::point_pool::tests::{new_device, read_buffer};

        let gpu = new_device();
        let mut groups = DrawGroups::default();
        let a = key();
        groups.upload(&gpu.0, &gpu.1);
        assert!(groups.arguments.buffer().is_none());
        groups.append_bin(std::iter::once(Some((a, member(3)))));
        groups.upload(&gpu.0, &gpu.1);
        let first = groups.arguments.buffer().unwrap().id();
        groups.append_bin([Some((a, member(7))), Some((a, member(1)))].into_iter());
        groups.upload(&gpu.0, &gpu.1);
        let buffer = groups.arguments.buffer().unwrap();
        assert_ne!(first, buffer.id());
        assert!(buffer.usage().contains(BufferUsages::INDIRECT));
        let expected: [u32; 15] = [24, 2, 0, 0, 6, 48, 2, 0, 0, 14, 12, 2, 0, 0, 2];
        assert_eq!(read_buffer(&gpu, buffer), bytemuck::bytes_of(&expected));

        // Only the live prefix can be submitted after shrinking.
        let allocation = buffer.id();
        groups.members.truncate(1);
        groups.runs.truncate(1);
        groups.members[0] = member(2);
        groups.upload(&gpu.0, &gpu.1);
        let buffer = groups.arguments.buffer().unwrap();
        assert_eq!(allocation, buffer.id());
        assert_eq!(groups.arguments.len(), 1);
        assert_eq!(
            &read_buffer(&gpu, buffer)[..20],
            bytemuck::bytes_of(&[18u32, 2, 0, 0, 4])
        );

        groups.append_bin(std::iter::once(Some((a, member(1)))));
        groups.members[1].slot = u32::MAX;
        groups.upload(&gpu.0, &gpu.1);
        assert!(groups.arguments.is_empty());
        assert!(groups.runs.is_empty());
        assert!(groups.members.is_empty());
    }

    #[test]
    fn groups_preserve_phase_order_holes_and_direct_draw_boundaries() {
        let mut groups = DrawGroups::default();
        let a = key();
        let b = DrawKey {
            posed: BindGroupId::new(),
            ..a
        };
        groups.append_bin(
            [
                Some((a, member(9))),
                Some((a, member(2))),
                Some((b, member(5))),
                Some((a, member(3))),
                None,
                Some((a, member(8))),
            ]
            .into_iter(),
        );
        // An intervening non-voxel bin cannot be folded into either run.
        groups.append_bin(std::iter::once(Some((a, member(6)))));
        assert_eq!(
            ranges(&groups),
            [(a, 0..2), (b, 2..3), (a, 3..4), (a, 4..5), (a, 5..6)]
        );
        assert_eq!(groups.members, [9, 2, 5, 3, 8, 6].map(member));
    }

    #[test]
    fn changing_any_draw_binding_or_view_starts_a_new_run() {
        let a = key();
        for b in [
            DrawKey {
                view: Entity::from_bits(2),
                ..a
            },
            DrawKey {
                pipeline: RenderPipelineId::new(),
                ..a
            },
            DrawKey {
                indices: BufferId::new(),
                ..a
            },
            DrawKey {
                format: IndexFormat::Uint32,
                ..a
            },
            DrawKey {
                characters: BindGroupId::new(),
                ..a
            },
            DrawKey {
                posed: BindGroupId::new(),
                ..a
            },
        ] {
            let mut groups = DrawGroups::default();
            groups.append_bin([Some((a, member(4))), Some((b, member(7)))].into_iter());
            assert_eq!(ranges(&groups), [(a, 0..1), (b, 1..2)]);
        }
    }
}
