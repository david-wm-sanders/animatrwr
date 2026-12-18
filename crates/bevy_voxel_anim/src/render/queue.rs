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
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
    mut pipelines: ViewPipelines,
    dirty: Res<DirtySpecializations>,
    mut queued: Local<MainEntityHashSet>,
) {
    if pipelines.pipeline.character_limit == 0 {
        return;
    }
    let draw_function = draws.read().id::<DrawBillboard>();
    for (view, entities) in &views {
        let id = view.retained_view_entity;
        let (Some(phase), Some(visible), Some(&key)) = (
            phases.get_mut(&id),
            entities.get::<BillboardDraw>(),
            pipelines.keys.get(&id),
        ) else {
            continue;
        };
        // The opaque phase is shared with ordinary meshes. Remove only our
        // own visibility changes, never every globally dirty mesh in the view.
        for &(_, entity) in &visible.removed_entities {
            phase.remove(entity);
        }
        let pipeline = pipelines
            .variants
            .specialize(&pipelines.cache, &pipelines.pipeline, key);
        #[cfg(feature = "experimental-compute-skinning")]
        pipelines
            .skinning
            .specialize(&pipelines.cache, pipeline, &pipelines.pipeline, key);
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
