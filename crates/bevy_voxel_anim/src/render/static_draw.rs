//! Static vertex draws need only their point page. Keep the phase key shared
//! with animated neighbours so depth ties follow the same submission order.
use super::static_cloud::{Clouds, Uploads};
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
    pub(super) active: bool,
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
        self.active = true;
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
    if bindings.active {
        let layout = cache.get_bind_group_layout(&layout());
        for (&entity, cloud) in &clouds.0 {
            if !cloud.points.opaque() {
                continue;
            }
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
