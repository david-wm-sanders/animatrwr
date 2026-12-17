//! Shared index buffer draws in the host camera's ordinary opaque phase.
//! Each character draws a shared index prefix twice in one instanced submission.
mod bindings;
mod characters;
pub use bindings::VoxelBindGroups;
mod shared_index_buffer;
#[cfg(feature = "experimental-compute-skinning")]
mod skinning;
#[cfg(test)]
mod uniform_tests;
use crate::{
    BillboardCapture, PointAllocation, SkinnedUniforms, point_buffer::pack_color,
    point_pool::Uploads,
};
use bevy::{
    camera::visibility::{self, VisibilityClass},
    core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey},
    ecs::system::{
        SystemParam, SystemParamItem,
        lifetimeless::{Read, SRes},
    },
    math::{Affine3, Affine3Ext},
    mesh::MeshTag,
    pbr::{
        MeshPipeline, MeshPipelineKey, MeshPipelineSystems, SetMeshViewBindGroup,
        SetMeshViewBindingArrayBindGroup, ViewKeyCache,
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderStartup,
        RenderSystems,
        camera::DirtySpecializations,
        render_asset::RenderAssets,
        render_phase::{
            AddRenderCommand, BinnedRenderPhaseType, DrawFunctions, InputUniformIndex, PhaseItem,
            RenderCommand, RenderCommandResult, TrackedRenderPass, ViewBinnedRenderPhases,
        },
        render_resource::{
            BindGroupLayoutDescriptor, CompareFunction, DepthStencilState, FragmentState,
            MultisampleState, PipelineCache, RenderPipelineDescriptor, ShaderType,
            SpecializedRenderPipeline, SpecializedRenderPipelines, VertexState,
        },
        renderer::RenderDevice,
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_component::{SyncComponent, SyncComponentPlugin},
        sync_world::{MainEntityHashSet, RenderEntity},
        view::{ExtractedView, RenderVisibleEntities},
    },
};

/// One indexed draw for both the main and outline layers.
/// A separate visibility class keeps these draws out of the stock mesh queue.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Transform, Visibility, VisibilityClass)]
#[component(on_add = visibility::add_visibility_class::<BillboardDraw>)]
pub struct BillboardDraw {
    /// Number of quads to draw from the shared index buffer.
    pub point_count: usize,
}

/// Resources owned by one live or frozen render child. [`MeshTag`] selects its pose row.
/// Extraction clones this component to pin the range until the render world releases it.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct BillboardBuffers {
    /// Exact range within the pooled point page, including its lifetime.
    pub points: PointAllocation,
    /// Live pose table or independent frozen pose buffer.
    pub poses: Handle<ShaderBuffer>,
}

const POSE_SLOT_MASK: u32 = crate::poses::MAX_POSE_SLOTS - 1;
const FLAG_BONE_COLOR: u32 = 1 << 16;
const BIAS_SHIFT: u32 = 17;

/// Group 2 mirrors `Character` in `skinned_billboard.wesl` and describes both layers.
#[repr(C)]
#[derive(Clone, Copy, Default, ShaderType, bytemuck::Pod, bytemuck::Zeroable)]
struct Character {
    // First three rows of the affine transform, including translation.
    world_from_local: [Vec4; 3],
    packed_outline_color: u32,
    packed_pose_palette_bias: u32,
    point_offset: u32,
    packed_widths: u32,
}

impl Character {
    fn new(
        world: &GlobalTransform,
        slot: u32,
        point_offset: u32,
        appearance: &SkinnedUniforms,
    ) -> Option<Self> {
        // A host can replace MeshTag. Never let an invalid row spill into the palette bit.
        if slot > POSE_SLOT_MASK {
            return None;
        }
        let dimensions = appearance.dimensions().ok()?;
        let palette = if appearance.bone_color_mode == 0 {
            0
        } else {
            FLAG_BONE_COLOR
        };
        let bias = u32::from(dimensions.bias.to_bits()) << BIAS_SHIFT;
        Some(Self {
            world_from_local: Affine3::from(world.affine()).to_transpose(),
            packed_outline_color: pack_color(appearance.outline_color.to_array()),
            packed_pose_palette_bias: slot | palette | bias,
            point_offset,
            packed_widths: dimensions.packed_widths(),
        })
    }
}

impl SyncComponent<RenderApp> for BillboardDraw {
    type Target = BillboardBuffers;
}

pub(super) type DrawSource = (
    &'static BillboardDraw,
    &'static BillboardBuffers,
    &'static MeshTag,
);

type DrawQuery = (
    RenderEntity,
    Option<DrawSource>,
    Option<Read<SkinnedUniforms>>,
    Read<GlobalTransform>,
    Read<ViewVisibility>,
);

// A missing or mismatched binding must clear the previous frame's extracted draw.
fn extract_billboards(
    mut commands: Commands,
    draws: Extract<Query<DrawQuery, With<BillboardDraw>>>,
    assets: Extract<Res<Assets<ShaderBuffer>>>,
    mut groups: ResMut<VoxelBindGroups>,
    mut table: ResMut<characters::CharacterTable>,
    mut previous_len: Local<usize>,
) {
    let mut values = Vec::with_capacity(*previous_len);
    for (entity, source, appearance, world, visible) in &draws {
        if let Some((draw, buffers, tag)) = source
            && let Some(poses) = assets
                .get(&buffers.poses)
                .and_then(ShaderBuffer::cast_slice::<crate::poses::Pose>)
            && (tag.value as usize) < poses.len()
            && let Some(appearance) = appearance
            && draw.point_count == buffers.points.point_count()
            && let Some(character) =
                Character::new(world, tag.value, buffers.points.point_offset(), appearance)
        {
            // Reserve a single row across all views, even when temporarily culled.
            table.request(entity, character);
            groups.request(buffers, visible.get());
            if visible.get() {
                values.push((entity, buffers.clone()));
                continue;
            }
        }
        commands.entity(entity).remove::<BillboardBuffers>();
    }
    *previous_len = values.len();
    commands.try_insert_batch(values);
}

pub(super) fn register(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.add_plugins(SyncComponentPlugin::<BillboardDraw>::default());
    super::point_pool::register(app.sub_app_mut(RenderApp));
    #[cfg(feature = "experimental-compute-skinning")]
    skinning::register(app.sub_app_mut(RenderApp));
    app.sub_app_mut(RenderApp)
        .init_gpu_resource::<characters::CharacterTable>()
        .init_gpu_resource::<shared_index_buffer::SharedIndexBuffer>()
        .init_gpu_resource::<VoxelBindGroups>()
        .add_systems(
            ExtractSchedule,
            (extract_billboards, shared_index_buffer::report),
        )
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
                (characters::prepare, bindings::prepare).in_set(RenderSystems::PrepareBindGroups),
            ),
        );
}

#[derive(Resource)]
struct BillboardPipeline {
    mesh: MeshPipeline,
    shader: Handle<Shader>,
    character: BindGroupLayoutDescriptor,
    character_limit: usize,
    storage: BindGroupLayoutDescriptor,
}

fn init_pipeline(
    mut commands: Commands,
    mesh: Res<MeshPipeline>,
    server: Res<AssetServer>,
    device: Res<RenderDevice>,
) {
    let path = bevy::asset::embedded_path!("skinned_billboard.wesl");
    let character_limit = characters::capacity(&device);
    if character_limit == 0 {
        error!("Insufficient vertex storage bindings or buffer space for voxel characters");
    }
    commands.insert_resource(BillboardPipeline {
        mesh: mesh.clone(),
        shader: server.load(bevy::asset::AssetPath::from(path).with_source("embedded")),
        character: characters::layout(),
        character_limit,
        storage: bindings::layout(),
    });
}

impl SpecializedRenderPipeline for BillboardPipeline {
    type Key = MeshPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let view = self.mesh.get_view_layout(key.into());
        RenderPipelineDescriptor {
            label: Some("voxel billboard shared index buffer".into()),
            layout: vec![
                view.main_layout,
                view.binding_array_layout,
                self.character.clone(),
                self.storage.clone(),
            ],
            vertex: VertexState {
                shader: self.shader.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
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
    #[cfg(feature = "experimental-compute-skinning")]
    skinning: ResMut<'w, skinning::Pipelines>,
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

#[cfg(not(feature = "experimental-compute-skinning"))]
type DrawBillboard = (
    bevy::render::render_phase::SetItemPipeline,
    BillboardCommands,
);
#[cfg(feature = "experimental-compute-skinning")]
type DrawBillboard = BillboardCommands;

type BillboardCommands = (
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    DrawCharacter,
);

struct DrawCharacter;

#[derive(SystemParam)]
struct DrawBindings<'w> {
    direct: Res<'w, VoxelBindGroups>,
    #[cfg(feature = "experimental-compute-skinning")]
    skinning: skinning::DrawState<'w>,
    #[cfg(feature = "experimental-compute-skinning")]
    indirect: Res<'w, skinning::DrawGroups>,
}

#[derive(bevy::ecs::query::QueryData)]
struct DrawView {
    #[cfg(feature = "experimental-compute-skinning")]
    entity: Entity,
    capture: Option<Read<BillboardCapture>>,
    #[cfg(feature = "experimental-compute-skinning")]
    no_indirect: Has<bevy::render::view::NoIndirectDrawing>,
}

impl RenderCommand<Opaque3d> for DrawCharacter {
    type Param = (
        SRes<characters::CharacterTable>,
        SRes<shared_index_buffer::SharedIndexBuffer>,
        SRes<Uploads>,
        DrawBindings<'static>,
        SRes<RenderAssets<GpuShaderBuffer>>,
    );
    type ViewQuery = DrawView;
    type ItemQuery = Read<BillboardBuffers>;

    fn render<'w>(
        draw: &Opaque3d,
        view: DrawViewItem<'w, '_>,
        item: Option<&'w BillboardBuffers>,
        (characters, indices, uploads, groups, pages): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        #[cfg(feature = "experimental-compute-skinning")]
        let candidate = if cfg!(feature = "experimental-multi-draw") {
            let run = groups
                .indirect
                .into_inner()
                .lookup(view.entity, draw.main_entity());
            if let Some(group) = &run
                && group.covered()
            {
                return RenderCommandResult::Success;
            }
            run
        } else {
            None
        };
        let Some(buffers) = item else {
            return RenderCommandResult::Skip;
        };
        let Some(character) = characters.into_inner().draw(draw.entity()) else {
            return RenderCommandResult::Skip;
        };
        let Some(page) = uploads.ready_page(&buffers.points, &pages) else {
            return RenderCommandResult::Skip;
        };
        let Some(poses) = pages.get(&buffers.poses) else {
            return RenderCommandResult::Skip;
        };
        if u64::from(character.pose_slot)
            >= poses.buffer.size() / size_of::<crate::poses::Pose>() as u64
        {
            return RenderCommandResult::Skip;
        }
        let Some((buffer, format, count)) =
            indices.into_inner().prefix(buffers.points.point_count())
        else {
            return RenderCommandResult::Skip;
        };
        let Some(group) = groups.direct.into_inner().get(page, poses.buffer.id()) else {
            return RenderCommandResult::Skip;
        };
        #[cfg(feature = "experimental-compute-skinning")]
        let Some((group, posed_pipeline)) = groups.skinning.select(
            draw,
            pass,
            (page, poses.buffer.id()),
            group,
            view.no_indirect,
        ) else {
            return RenderCommandResult::Skip;
        };
        pass.set_bind_group(3, group, &[]);
        pass.set_bind_group(2, character.group, &[]);
        pass.set_index_buffer(buffer.slice(..), format);
        #[cfg(feature = "experimental-compute-skinning")]
        if let (Some(run), Some(pipeline)) = (candidate, posed_pipeline) {
            let key = skinning::DrawKey {
                view: view.entity,
                pipeline,
                indices: buffer.id(),
                format,
                characters: character.group.id(),
                posed: group.id(),
            };
            if run.submit(pass, draw.main_entity(), key, view.capture) {
                return RenderCommandResult::Success;
            }
        }
        #[cfg(feature = "experimental-compute-skinning")]
        trace!(
            "Direct voxel draw view={:?} main={:?} slot={} index_count={count}",
            view.entity,
            draw.main_entity(),
            character.instances.start / 2
        );
        pass.draw_indexed(0..count, 0, character.instances);
        if let Some(capture) = view.capture {
            capture.record(draw.main_entity().id());
        }
        RenderCommandResult::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_extraction(render: &mut World, entity: Entity, visible: bool, valid: bool) {
        use bevy::ecs::system::RunSystemOnce;
        render.run_system_once(extract_billboards).unwrap();
        assert_eq!(render.get::<BillboardBuffers>(entity).is_some(), visible);
        let mut table = render.resource_mut::<characters::CharacterTable>();
        table.sync(1);
        assert_eq!(table.row(entity).is_some(), valid);
    }

    #[test]
    fn extraction_rejects_invalid_tags_and_clears_stale_draws() {
        use bevy::render::MainWorld;
        let mut main = MainWorld::default();
        let mut render = World::new();
        render.init_resource::<VoxelBindGroups>();
        render.init_resource::<characters::CharacterTable>();
        let mut pool = crate::point_pool::PointPool::default();
        let mut buffers = Assets::default();
        let model =
            bevy_rwr_assets::parse_voxel_model(include_str!("../examples/assets/arm.model"))
                .unwrap();
        let first = pool.allocate(&model.points, &mut buffers).unwrap();
        let points = pool.allocate(&model.points, &mut buffers).unwrap();
        let transform = GlobalTransform::from(Transform {
            translation: Vec3::new(-12., 2., 18.),
            rotation: Quat::from_rotation_y(0.4),
            scale: Vec3::new(1., 2., 0.75),
        });
        let bindings = BillboardBuffers {
            points: points.clone(),
            poses: buffers.add(ShaderBuffer::from(vec![
                [Mat4::IDENTITY;
                    bevy_rwr_assets::MAX_BONES];
                8
            ])),
        };
        let entity = render.spawn_empty().id();
        let source = main
            .spawn((
                RenderEntity::from(entity),
                BillboardDraw {
                    point_count: points.point_count(),
                },
                transform,
                MeshTag::new(7),
                SkinnedUniforms::default(),
                bindings.clone(),
                ViewVisibility::VISIBLE,
            ))
            .id();
        main.insert_resource(buffers);
        render.insert_resource(main);
        check_extraction(&mut render, entity, true, true);
        let (_, character) = render
            .resource::<characters::CharacterTable>()
            .row(entity)
            .unwrap();
        assert_eq!(
            Affine3::from_transpose(character.world_from_local),
            Affine3::from(transform.affine())
        );
        assert_eq!(character.packed_pose_palette_bias, 0x8200_0007);
        assert_eq!(character.packed_widths, 0x4cc0_4b80); // 19 and 15 tenths
        assert_eq!(character.point_offset as usize, first.point_count());
        assert_eq!(render.get::<BillboardBuffers>(entity), Some(&bindings));

        // Each failure starts with a valid extraction and must release the previous range.
        for slot in [8, 65_536] {
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert(MeshTag::new(slot));
            check_extraction(&mut render, entity, false, false);
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert(MeshTag::new(7));
            check_extraction(&mut render, entity, true, true);
        }
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .remove::<BillboardBuffers>();
        check_extraction(&mut render, entity, false, false);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert(bindings);
        check_extraction(&mut render, entity, true, true);

        for (visibility, count) in [
            (ViewVisibility::HIDDEN, points.point_count()),
            (ViewVisibility::VISIBLE, points.point_count() + 1),
        ] {
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert((visibility, BillboardDraw { point_count: count }));
            let valid = visibility == ViewVisibility::HIDDEN;
            check_extraction(&mut render, entity, false, valid);
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert((
                    ViewVisibility::VISIBLE,
                    BillboardDraw {
                        point_count: points.point_count(),
                    },
                ));
            check_extraction(&mut render, entity, true, true);
        }
    }
}
