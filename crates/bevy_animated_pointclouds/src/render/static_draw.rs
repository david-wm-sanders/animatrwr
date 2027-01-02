//! Static vertex draws need only their point page. Keep the phase key shared
//! with animated neighbours so depth ties follow the same submission order.
use super::static_cloud::{Clouds, Uploads};
use crate::VoxelRenderIssue as Issue;
use bevy::{
    ecs::entity::EntityHashMap,
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            BufferId, CachedRenderPipelineId, PipelineCache, ShaderStages,
            SpecializedRenderPipeline, binding_types,
        },
        renderer::RenderDevice,
        storage::GpuShaderBuffer,
    },
};

#[derive(Default, Resource)]
pub(super) struct Bindings {
    variants: HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
    groups: HashMap<BufferId, BindGroup>,
    draws: EntityHashMap<(BufferId, usize)>,
    pub(super) cameras: EntityHashMap<CachedRenderPipelineId>,
    pub(super) blocked: EntityHashMap<Issue>,
}

fn layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "static cloud page",
        &BindGroupLayoutEntries::single(
            ShaderStages::VERTEX,
            binding_types::storage_buffer_read_only::<Vec4>(false),
        ),
    )
}

impl Bindings {
    pub(super) fn specialize(
        &mut self,
        cache: &PipelineCache,
        base: CachedRenderPipelineId,
        pipeline: &super::BillboardPipeline,
        key: bevy::pbr::MeshPipelineKey,
    ) {
        self.variants.entry(base).or_insert_with(|| {
            let mut desc = pipeline.specialize(key);
            desc.layout[3] = layout();
            desc.vertex.shader_defs.push("STATIC_POINTS".into());
            cache.queue_render_pipeline(desc)
        });
    }
    pub(super) fn draw(
        &self,
        entity: Entity,
        base: CachedRenderPipelineId,
    ) -> Option<super::draw::Source<'_>> {
        let &(page, count) = self.draws.get(&entity)?;
        Some((
            count,
            (page, None),
            self.groups.get(&page)?,
            *self.variants.get(&base)?,
        ))
    }
}

pub(super) fn prepare(
    mut bindings: ResMut<Bindings>,
    clouds: Res<Clouds>,
    uploads: Res<Uploads>,
    pages: Res<RenderAssets<GpuShaderBuffer>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
) {
    let bindings = &mut *bindings;
    bindings.draws.clear();
    if !bindings.cameras.is_empty() {
        let layout = cache.get_bind_group_layout(&layout());
        for (&entity, cloud) in &clouds.ready {
            let Some(id) = uploads.ready_page(&cloud.points, &pages) else {
                continue;
            };
            let Some(page) = pages.get(cloud.points.id()) else {
                continue;
            };
            bindings
                .draws
                .insert(entity, (id, cloud.points.point_count()));
            bindings.groups.entry(id).or_insert_with(|| {
                let buffer = &page.buffer;
                device.create_bind_group(
                    "static cloud page",
                    &layout,
                    &BindGroupEntries::single(buffer.as_entire_binding()),
                )
            });
        }
    }
    bindings
        .groups
        .retain(|id, _| bindings.draws.values().any(|(page, _)| page == id));
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Sources<'w, 's> {
    clouds: Res<'w, Clouds>,
    table: Res<'w, super::instances::CloudInstanceTable>,
    indices: Res<'w, super::shared_index_buffer::SharedIndexBuffer>,
    cache: Res<'w, PipelineCache>,
    animated: Query<'w, 's, &'static super::BillboardBuffers>,
    uploads: Res<'w, crate::render::upload::Uploads>,
    groups: Res<'w, super::VoxelBindGroups>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
}

impl Sources<'_, '_> {
    fn ready(
        &self,
        bindings: &Bindings,
        base: CachedRenderPipelineId,
        entity: Entity,
    ) -> Option<()> {
        let row = self.table.draw(entity)?;
        let (count, _, _, variant) = if self.clouds.members.contains(&entity) {
            bindings.draw(entity, base)?
        } else {
            super::draw::animated_source(
                self.animated.get(entity).ok()?,
                row.pose_slot,
                base,
                &self.uploads,
                &self.pages,
                &self.groups,
            )?
        };
        self.indices.prefix(count)?;
        self.cache.get_render_pipeline(variant)?;
        Some(())
    }
}

// Only queued hardware views need a complete direct fallback. A pending
// page or variant must not expose a partial grid while pipelines warm up.
pub(super) fn admit(
    mut bindings: ResMut<Bindings>,
    sources: Sources,
    views: Query<&bevy::render::view::RenderVisibleEntities>,
) {
    let bindings = &mut *bindings;
    bindings.blocked.clear();
    if sources.clouds.members.is_empty() {
        return;
    }
    for (&camera, &base) in &bindings.cameras {
        let Some(draws) = views
            .get(camera)
            .ok()
            .and_then(|v| v.get::<super::BillboardDraw>())
        else {
            continue;
        };
        let members = &draws.entities_cpu_culling;
        if !members
            .iter()
            .any(|(e, _)| sources.clouds.members.contains(e))
        {
            continue;
        }
        let invalid = members.iter().any(|(e, _)| {
            sources.clouds.members.contains(e) && !sources.clouds.ready.contains_key(e)
        });
        if invalid || !draws.entities_gpu_culling.is_empty() {
            bindings.blocked.insert(camera, Issue::Incomplete);
        } else if members
            .iter()
            .any(|(e, _)| sources.ready(bindings, base, *e).is_none())
        {
            bindings.blocked.insert(camera, Issue::Pending);
        }
    }
}
