//! Shared index buffer draws in the host camera's ordinary opaque phase.
//! Each pass draws a prefix of one device-wide triangle list.
mod shared_index_buffer;
use crate::{BillboardCapture, SkinnedBillboardMaterial};
use bevy::{
    camera::visibility::{self, VisibilityClass},
    core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey},
    ecs::{
        query::QueryItem,
        system::{
            SystemParam, SystemParamItem,
            lifetimeless::{Read, SRes},
        },
    },
    mesh::MeshTag,
    pbr::{
        MeshPipeline, MeshPipelineKey, MeshPipelineSystems, SetMaterialBindGroup,
        SetMeshViewBindGroup, SetMeshViewBindingArrayBindGroup, ViewKeyCache,
    },
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        camera::DirtySpecializations,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_phase::{
            AddRenderCommand, BinnedRenderPhaseType, DrawFunctions, InputUniformIndex, PhaseItem,
            RenderCommand, RenderCommandResult, SetItemPipeline, TrackedRenderPass,
            ViewBinnedRenderPhases,
        },
        render_resource::{
            AsBindGroup, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor,
            BindGroupLayoutEntries, BufferId, CompareFunction, DepthStencilState, FragmentState,
            MultisampleState, PipelineCache, RenderPipelineDescriptor, ShaderStages, ShaderType,
            SpecializedRenderPipeline, SpecializedRenderPipelines, VertexState,
            binding_types::uniform_buffer,
        },
        renderer::RenderDevice,
        sync_component::SyncComponent,
        sync_world::MainEntityHashSet,
        view::{ExtractedView, RenderVisibleEntities},
    },
    shader::ShaderDefVal,
};

/// One main or outline pass over the shared index buffer.
/// A separate visibility class keeps these draws out of the stock mesh queue.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Transform, Visibility, VisibilityClass)]
#[component(on_add = visibility::add_visibility_class::<BillboardDraw>)]
pub struct BillboardDraw {
    /// Number of quads to draw from the shared index buffer.
    pub point_count: usize,
}

/// Length of this render child's prefix in quads.
#[derive(Component)]
pub struct QuadCount(usize);

/// Group 2 replaces Bevy's instance lookup. The dynamic offset selects the
/// render child, while `pose_slot` selects one row of that material's pose table.
#[derive(Component, Clone, ShaderType)]
pub struct Character {
    world_from_local: Mat4,
    pose_slot: u32,
}

impl SyncComponent<RenderApp> for BillboardDraw {
    type Target = (QuadCount, Character);
}

impl ExtractComponent<RenderApp> for BillboardDraw {
    type QueryData = (
        &'static Self,
        &'static GlobalTransform,
        &'static MeshTag,
        &'static ViewVisibility,
    );
    type QueryFilter = ();
    type Out = Self::Target;

    fn extract_component(
        (draw, world, tag, visible): QueryItem<'_, '_, Self::QueryData>,
    ) -> Option<Self::Out> {
        visible.get().then(|| {
            (
                QuadCount(draw.point_count),
                Character {
                    world_from_local: world.to_matrix(),
                    pose_slot: tag.value,
                },
            )
        })
    }
}

pub(super) fn register(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.add_plugins((
        ExtractComponentPlugin::<BillboardDraw>::default(),
        UniformComponentPlugin::<Character>::default(),
    ));
    super::point_pool::register(app.sub_app_mut(RenderApp));
    app.sub_app_mut(RenderApp)
        .init_gpu_resource::<shared_index_buffer::SharedIndexBuffer>()
        .add_systems(bevy::render::ExtractSchedule, shared_index_buffer::report)
        .init_gpu_resource::<SpecializedRenderPipelines<BillboardPipeline>>()
        .add_render_command::<Opaque3d, DrawBillboard>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(
            Render,
            (
                shared_index_buffer::prepare.in_set(RenderSystems::PrepareResources),
                queue_billboards
                    .in_set(RenderSystems::Queue)
                    .after(RenderSystems::QueueMeshes),
                prepare_characters.in_set(RenderSystems::PrepareBindGroups),
            ),
        );
}

#[derive(Resource)]
struct BillboardPipeline {
    mesh: MeshPipeline,
    shader: Handle<Shader>,
    character: BindGroupLayoutDescriptor,
    material: BindGroupLayoutDescriptor,
}

fn init_pipeline(
    mut commands: Commands,
    mesh: Res<MeshPipeline>,
    device: Res<RenderDevice>,
    server: Res<AssetServer>,
) {
    let path = bevy::asset::embedded_path!("skinned_billboard.wesl");
    commands.insert_resource(BillboardPipeline {
        mesh: mesh.clone(),
        shader: server.load(bevy::asset::AssetPath::from(path).with_source("embedded")),
        character: BindGroupLayoutDescriptor::new(
            "voxel character",
            &BindGroupLayoutEntries::single(
                ShaderStages::VERTEX,
                uniform_buffer::<Character>(true),
            ),
        ),
        material: SkinnedBillboardMaterial::bind_group_layout_descriptor(&device),
    });
}

impl SpecializedRenderPipeline for BillboardPipeline {
    type Key = MeshPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let view = self.mesh.get_view_layout(key.into());
        let defs = vec![ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), 3)];
        RenderPipelineDescriptor {
            label: Some("voxel billboard shared index buffer".into()),
            layout: vec![
                view.main_layout,
                view.binding_array_layout,
                self.character.clone(),
                self.material.clone(),
            ],
            vertex: VertexState {
                shader: self.shader.clone(),
                shader_defs: defs.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: defs,
                targets: vec![Some(key.target_format().into())],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState {
                count: key.msaa_samples(),
                ..default()
            },
            ..default()
        }
    }
}

#[derive(SystemParam)]
struct ViewPipelines<'w> {
    keys: Res<'w, ViewKeyCache>,
    cache: Res<'w, PipelineCache>,
    pipeline: Res<'w, BillboardPipeline>,
    variants: ResMut<'w, SpecializedRenderPipelines<BillboardPipeline>>,
}

fn queue_billboards(
    mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    draws: Res<DrawFunctions<Opaque3d>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
    mut pipelines: ViewPipelines,
    dirty: Res<DirtySpecializations>,
    mut queued: Local<MainEntityHashSet>,
) {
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
        // Geometry and material are read at draw time, so missing assets don't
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

#[derive(Resource)]
struct CharacterBinding {
    buffer: BufferId,
    group: BindGroup,
}

fn prepare_characters(
    mut commands: Commands,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    pipeline: Res<BillboardPipeline>,
    uniforms: Res<ComponentUniforms<Character>>,
    current: Option<Res<CharacterBinding>>,
) {
    let (Some(buffer), Some(binding)) = (uniforms.buffer(), uniforms.binding()) else {
        return;
    };
    if current.is_some_and(|current| current.buffer == buffer.id()) {
        return;
    }
    commands.insert_resource(CharacterBinding {
        buffer: buffer.id(),
        group: device.create_bind_group(
            "voxel character",
            &cache.get_bind_group_layout(&pipeline.character),
            &BindGroupEntries::single(binding),
        ),
    });
}

type DrawBillboard = (
    SetItemPipeline,
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    SetMaterialBindGroup<3>,
    DrawCharacter,
);

struct DrawCharacter;

impl RenderCommand<Opaque3d> for DrawCharacter {
    type Param = (
        Option<SRes<CharacterBinding>>,
        SRes<shared_index_buffer::SharedIndexBuffer>,
    );
    type ViewQuery = Option<Read<BillboardCapture>>;
    type ItemQuery = (Read<QuadCount>, Read<DynamicUniformIndex<Character>>);

    fn render<'w>(
        draw: &Opaque3d,
        capture: Option<&BillboardCapture>,
        item: Option<(&'w QuadCount, &'w DynamicUniformIndex<Character>)>,
        (characters, indices): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let Some((quads, offset)) = item else {
            return RenderCommandResult::Skip;
        };
        let Some(characters) = characters else {
            return RenderCommandResult::Skip;
        };
        let Some((buffer, format, count)) = indices.into_inner().prefix(quads.0) else {
            return RenderCommandResult::Skip;
        };
        pass.set_bind_group(2, &characters.into_inner().group, &[offset.index()]);
        pass.set_index_buffer(buffer.slice(..), format);
        pass.draw_indexed(0..count, 0, 0..1);
        if let Some(capture) = capture {
            capture.record(draw.main_entity().id());
        }
        RenderCommandResult::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_draw_reads_its_own_world_transform_and_pose_slot() {
        let source = BillboardDraw { point_count: 123 };
        let world = GlobalTransform::from(Transform {
            translation: Vec3::new(-12., 2., 18.),
            rotation: Quat::from_rotation_y(0.4),
            scale: Vec3::new(1., 2., 0.75),
        });
        let tag = MeshTag::new(7);
        let extract = |visibility: &ViewVisibility| {
            BillboardDraw::extract_component((&source, &world, &tag, visibility))
        };
        assert!(extract(&ViewVisibility::HIDDEN).is_none());
        let (quads, character) = extract(&ViewVisibility::VISIBLE).unwrap();
        assert_eq!(quads.0, source.point_count);
        assert_eq!(character.world_from_local, world.to_matrix());
        assert_eq!(character.pose_slot, 7);
    }
}
