//! Maintain the visible billboard entries in each view's opaque phase.
use super::{BillboardDraw, BillboardPipeline, DrawBillboard, skinning};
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
    #[cfg(feature = "static-cloud")]
    statics: Option<ResMut<'w, super::static_draw::Bindings>>,
    extended: Option<Res<'w, super::submission::ExtendedDraws>>,
    raster: Option<Res<'w, super::raster::Views>>,
    skinning: Option<ResMut<'w, skinning::Pipelines>>,
    keys: Res<'w, ViewKeyCache>,
    cache: Res<'w, PipelineCache>,
    pipeline: Res<'w, BillboardPipeline>,
    variants: ResMut<'w, SpecializedRenderPipelines<BillboardPipeline>>,
}

// Phase membership is CPU state. Keep the removed entries across GPU
// resource recreation so that an unchanged camera can fall back immediately.
#[derive(Default)]
pub(super) struct QueueHistory {
    queued: MainEntityHashSet,
    suppressed: bevy::ecs::entity::EntityHashSet,
}

pub(super) fn queue_billboards(
    mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    draws: Res<DrawFunctions<Opaque3d>>,
    views: Query<(Entity, &ExtractedView, &RenderVisibleEntities)>,
    mut candidates: Option<ResMut<super::visibility::Candidates>>,
    mut pipelines: ViewPipelines,
    dirty: Res<DirtySpecializations>,
    mut history: Local<QueueHistory>,
) {
    #[cfg(feature = "static-cloud")]
    if let Some(s) = &mut pipelines.statics {
        s.cameras.clear();
    }
    if pipelines.pipeline.instance_limit == 0 {
        return;
    }
    history.suppressed.retain(|camera| views.contains(*camera));
    let draw_function = draws.read().id::<DrawBillboard>();
    for (camera, view, entities) in &views {
        let id = view.retained_view_entity;
        let (Some(phase), Some(&key)) = (phases.get_mut(&id), pipelines.keys.get(&id)) else {
            continue;
        };
        let visible = entities.get::<BillboardDraw>();
        let candidate = candidates.as_deref_mut().and_then(|c| {
            c.views
                .iter_mut()
                .find(|v| v.camera == camera && !v.eligible.is_empty())
        });
        // Hardware cannot replay a 32-matrix pose. Withhold the complete
        // phase on fallback instead of drawing just its static neighbours.
        let extended = pipelines.extended.as_ref().is_some_and(|d| {
            visible.is_some_and(|v| {
                v.entities_cpu_culling
                    .iter()
                    .any(|(e, _)| d.members.contains(e))
            })
        });
        if extended || pipelines.raster.as_ref().is_some_and(|v| v.owns(camera)) {
            history.suppressed.insert(camera);
            if let Some(candidate) = candidate {
                candidate.eligible.clear();
            }
            if let Some(draws) = visible {
                for &(_, main) in draws
                    .removed_entities
                    .iter()
                    .chain(&draws.entities_cpu_culling)
                {
                    phase.remove(main);
                }
            }
            continue;
        }
        if visible.is_none() && candidate.is_none() {
            continue;
        }
        let pipeline = pipelines
            .variants
            .specialize(&pipelines.cache, &pipelines.pipeline, key);
        #[cfg(feature = "static-cloud")]
        if let Some(s) = &mut pipelines.statics {
            s.cameras.insert(camera, pipeline);
            s.specialize(&pipelines.cache, pipeline, &pipelines.pipeline, key);
        }
        if let Some(skinning) = &mut pipelines.skinning {
            skinning.specialize(&pipelines.cache, pipeline, &pipelines.pipeline, key);
        }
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
        // Restore cached entries even when neither the camera nor actor moved.
        let restore = if history.suppressed.remove(&camera) {
            visible.entities_cpu_culling.iter().copied().collect()
        } else {
            default()
        };
        for (&entity, &main) in dirty.iter_to_queue(id, visible, &restore, &mut history.queued) {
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
