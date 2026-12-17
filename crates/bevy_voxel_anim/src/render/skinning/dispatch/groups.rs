//! Candidate multi-draw runs in the exact order of Bevy's opaque non-mesh draws.
//! Keep the direct render command authoritative until indirect submission is enabled.
use super::{DrawState, MultiDrawSupport};
use crate::render::{
    DrawBillboard, characters::CharacterTable, shared_index_buffer::SharedIndexBuffer,
};
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    prelude::*,
    render::{
        render_phase::{DrawFunctions, ViewBinnedRenderPhases},
        render_resource::{BindGroupId, BufferId, IndexFormat, RenderPipelineId},
        sync_world::MainEntity,
        view::{ExtractedView, NoIndirectDrawing},
    },
};
use core::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DrawKey {
    view: Entity,
    pipeline: RenderPipelineId,
    indices: BufferId,
    format: IndexFormat,
    characters: BindGroupId,
    // Canonical binding for the point page, posed centres and slot offsets.
    posed: BindGroupId,
}

#[derive(Debug, PartialEq, Eq)]
struct Member {
    main: MainEntity,
    slot: u32,
    index_count: u32,
}

#[derive(Resource, Default)]
pub(in crate::render::skinning) struct DrawGroups {
    runs: Vec<(DrawKey, Range<usize>)>,
    members: Vec<Member>,
}

impl DrawGroups {
    // Never join across bins, even if a different draw function between them
    // uses none of our resources. A missing or direct-only item also ends a run.
    fn append_bin(&mut self, items: impl Iterator<Item = Option<(DrawKey, Member)>>) {
        let mut previous = None;
        for item in items {
            let Some((key, member)) = item else {
                previous = None;
                continue;
            };
            let index = self.members.len();
            self.members.push(member);
            if previous == Some(key)
                && let Some((_, range)) = self.runs.last_mut()
            {
                range.end += 1;
            } else {
                self.runs.push((key, index..index + 1));
            }
            previous = Some(key);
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
        let start = groups.runs.len();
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
        for (key, range) in &groups.runs[start..] {
            trace!(
                "Voxel draw group {key:?} members={:?}",
                &groups.members[range.clone()]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            groups.runs,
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
            assert_eq!(groups.runs, [(a, 0..1), (b, 1..2)]);
        }
    }
}
