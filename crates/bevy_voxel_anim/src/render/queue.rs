//! Maintain the visible billboard entries in each view's opaque phase.
#[cfg(feature = "experimental-compute-skinning")]
use super::skinning;
use super::{BillboardDraw, BillboardPipeline, DrawBillboard};
use bevy::{
    core_pipeline::core_3d::{Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey},
    ecs::system::SystemParam,
    pbr::ViewKeyCache,
    prelude::*,
    render::{
        camera::DirtySpecializations,
        render_phase::{
            BinnedRenderPhaseType, DrawFunctions, InputUniformIndex, ViewBinnedRenderPhases,
        },
        render_resource::{PipelineCache, SpecializedRenderPipelines},
        sync_world::MainEntityHashSet,
        view::{ExtractedView, RenderVisibleEntities},
    },
};

#[derive(SystemParam)]
pub(super) struct ViewPipelines<'w> {
    #[cfg(feature = "experimental-compute-skinning")]
    skinning: ResMut<'w, skinning::Pipelines>,
    keys: Res<'w, ViewKeyCache>,
    cache: Res<'w, PipelineCache>,
    pipeline: Res<'w, BillboardPipeline>,
    variants: ResMut<'w, SpecializedRenderPipelines<BillboardPipeline>>,
}

pub(super) fn queue_billboards(
    mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    draws: Res<DrawFunctions<Opaque3d>>,
    views: Query<(Entity, &ExtractedView, &RenderVisibleEntities)>,
    #[cfg(feature = "experimental-multi-draw")] mut candidates: Option<
        ResMut<super::visibility::Candidates>,
    >,
    mut pipelines: ViewPipelines,
    dirty: Res<DirtySpecializations>,
    mut queued: Local<MainEntityHashSet>,
) {
    if pipelines.pipeline.character_limit == 0 {
        return;
    }
    let draw_function = draws.read().id::<DrawBillboard>();
    for (camera, view, entities) in &views {
        #[cfg(not(feature = "experimental-multi-draw"))]
        let _ = camera;
        let id = view.retained_view_entity;
        let (Some(phase), Some(&key)) = (phases.get_mut(&id), pipelines.keys.get(&id)) else {
            continue;
        };
        let visible = entities.get::<BillboardDraw>();
        #[cfg(feature = "experimental-multi-draw")]
        let candidate = candidates.as_deref_mut().and_then(|c| {
            c.views
                .iter_mut()
                .find(|v| v.camera == camera && !v.eligible.is_empty())
        });
        #[cfg(feature = "experimental-multi-draw")]
        let needed = candidate.is_some();
        #[cfg(not(feature = "experimental-multi-draw"))]
        let needed = false;
        if visible.is_none() && !needed {
            continue;
        }
        let pipeline = pipelines
            .variants
            .specialize(&pipelines.cache, &pipelines.pipeline, key);
        #[cfg(feature = "experimental-compute-skinning")]
        pipelines
            .skinning
            .specialize(&pipelines.cache, pipeline, &pipelines.pipeline, key);
        #[cfg(feature = "experimental-multi-draw")]
        if let Some(candidate) = candidate {
            candidate.pipeline = Some(pipeline);
        }
        let Some(visible) = visible else { continue };
        // Preserve the CPU phase for direct fallback and as the depth-tie reference.
        for &(_, entity) in &visible.removed_entities {
            phase.remove(entity);
        }
        // Geometry and bindings are read at draw time, so missing assets don't
        // require retry queues.
        for (&entity, &main) in dirty.iter_to_queue(id, visible, &default(), &mut queued) {
            phase.remove(main);
            phase.add(
                Opaque3dBatchSetKey {
                    draw_function,
                    pipeline,
                    material_bind_group_index: None,
                    lightmap_slab: None,
                    slabs: default(),
                },
                Opaque3dBinKey {
                    // A single bin for every draw. This key allocates no mesh.
                    asset_id: AssetId::<Mesh>::default().untyped(),
                },
                (entity, main),
                InputUniformIndex::default(),
                BinnedRenderPhaseType::NonMesh,
            );
        }
    }
}
