//! Shared index buffer draws in the host camera's ordinary opaque phase.
//! Each pass draws a prefix of one device-wide triangle list.
mod bindings;
pub use bindings::VoxelBindGroups;
mod shared_index_buffer;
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
        extract_component::{ComponentUniforms, DynamicUniformIndex, UniformComponentPlugin},
        render_asset::RenderAssets,
        render_phase::{
            AddRenderCommand, BinnedRenderPhaseType, DrawFunctions, InputUniformIndex, PhaseItem,
            RenderCommand, RenderCommandResult, SetItemPipeline, TrackedRenderPass,
            ViewBinnedRenderPhases,
        },
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            BufferId, CompareFunction, DepthStencilState, FragmentState, MultisampleState,
            PipelineCache, RenderPipelineDescriptor, ShaderStages, ShaderType,
            SpecializedRenderPipeline, SpecializedRenderPipelines, VertexState,
            binding_types::uniform_buffer,
        },
        renderer::RenderDevice,
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_component::{SyncComponent, SyncComponentPlugin},
        sync_world::{MainEntityHashSet, RenderEntity},
        view::{ExtractedView, RenderVisibleEntities},
    },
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
#[derive(Component, Clone, ShaderType)]
pub struct Character {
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
        main: &SkinnedUniforms,
        outline: &SkinnedUniforms,
    ) -> Option<Self> {
        // A host can replace MeshTag. Never let an invalid row spill into the palette bit.
        if slot > POSE_SLOT_MASK {
            return None;
        }
        let body = main.dimensions().ok()?;
        let edge = outline.dimensions().ok()?;
        let palette = if main.bone_color_mode == 0 {
            0
        } else {
            FLAG_BONE_COLOR
        };
        let bias = u32::from(edge.bias.to_bits()) << BIAS_SHIFT;
        Some(Self {
            world_from_local: Affine3::from(world.affine()).to_transpose(),
            packed_outline_color: pack_color(outline.outline_color.to_array()),
            packed_pose_palette_bias: slot | palette | bias,
            point_offset,
            packed_widths: body.packed_widths(&edge),
        })
    }
}

/// Each child selects one of the two shader instances until submission is combined.
#[derive(Component)]
pub struct BillboardLayer(u32);

impl SyncComponent<RenderApp> for BillboardDraw {
    type Target = (BillboardBuffers, Character, BillboardLayer);
}

// Keep plugin-created pairs consistent even if a consumer replaces one child's
// buffers or tag. A frozen pair has no character parent to look up.
#[derive(Component)]
struct OtherPass(#[entities] Entity);

pub(super) fn link_passes(commands: &mut Commands, [a, b]: [Entity; 2]) {
    commands.entity(a).insert(OtherPass(b));
    commands.entity(b).insert(OtherPass(a));
}

/// Both passes must agree on the count, allocation identity, pose table and row.
pub(super) type DrawSource = (
    &'static BillboardDraw,
    &'static BillboardBuffers,
    &'static MeshTag,
);

type PassQuery = (
    RenderEntity,
    Option<DrawSource>,
    Option<Read<SkinnedUniforms>>,
    Read<GlobalTransform>,
    Read<ViewVisibility>,
    Option<Read<OtherPass>>,
);

// A missing or mismatched binding must clear the previous frame's extracted draw.
fn extract_billboards(
    mut commands: Commands,
    draws: Extract<Query<PassQuery, With<BillboardDraw>>>,
    assets: Extract<Res<Assets<ShaderBuffer>>>,
    mut groups: ResMut<VoxelBindGroups>,
    mut previous_len: Local<usize>,
) {
    let mut values = Vec::with_capacity(*previous_len);
    for (entity, source, appearance, world, visible, peer) in &draws {
        // Resolve the existing two-child API in main/outline order from either side.
        let layers = || {
            let current = appearance?;
            let Some(peer) = peer else {
                // A standalone draw only consumes its own half of the width word.
                return (current.outline_mode <= 1).then_some((current, current));
            };
            let (_, other, settings, ..) = draws.get(peer.0).ok()?;
            let settings = settings.filter(|_| other == source)?;
            match (current.outline_mode, settings.outline_mode) {
                (0, 1) => Some((current, settings)),
                (1, 0) => Some((settings, current)),
                _ => None,
            }
        };
        if let Some((draw, buffers, tag)) = source
            && let Some(poses) = assets
                .get(&buffers.poses)
                .and_then(ShaderBuffer::cast_slice::<crate::poses::Pose>)
            && (tag.value as usize) < poses.len()
            && let Some(appearance) = appearance
            && draw.point_count == buffers.points.point_count()
            && let Some((main, outline)) = layers()
            && let Some(character) = Character::new(
                world,
                tag.value,
                buffers.points.point_offset(),
                main,
                outline,
            )
        {
            groups.request(buffers, visible.get());
            if visible.get() {
                values.push((
                    entity,
                    (
                        buffers.clone(),
                        character,
                        BillboardLayer(appearance.outline_mode),
                    ),
                ));
                continue;
            }
        }
        commands
            .entity(entity)
            .remove::<(BillboardBuffers, Character, BillboardLayer)>();
    }
    *previous_len = values.len();
    commands.try_insert_batch(values);
}

pub(super) fn register(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.add_plugins((
        SyncComponentPlugin::<BillboardDraw>::default(),
        UniformComponentPlugin::<Character>::default(),
    ));
    super::point_pool::register(app.sub_app_mut(RenderApp));
    app.sub_app_mut(RenderApp)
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
                (prepare_characters, bindings::prepare).in_set(RenderSystems::PrepareBindGroups),
            ),
        );
}

#[derive(Resource)]
struct BillboardPipeline {
    mesh: MeshPipeline,
    shader: Handle<Shader>,
    character: BindGroupLayoutDescriptor,
    storage: BindGroupLayoutDescriptor,
}

fn init_pipeline(mut commands: Commands, mesh: Res<MeshPipeline>, server: Res<AssetServer>) {
    let path = bevy::asset::embedded_path!("skinned_billboard.wesl");
    commands.remove_resource::<CharacterBinding>();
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
        commands.remove_resource::<CharacterBinding>();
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
    DrawCharacter,
);

struct DrawCharacter;

impl RenderCommand<Opaque3d> for DrawCharacter {
    type Param = (
        Option<SRes<CharacterBinding>>,
        SRes<shared_index_buffer::SharedIndexBuffer>,
        SRes<Uploads>,
        SRes<VoxelBindGroups>,
        SRes<RenderAssets<GpuShaderBuffer>>,
    );
    type ViewQuery = Option<Read<BillboardCapture>>;
    type ItemQuery = (
        Read<BillboardBuffers>,
        Read<Character>,
        Read<BillboardLayer>,
        Read<DynamicUniformIndex<Character>>,
    );

    fn render<'w>(
        draw: &Opaque3d,
        capture: Option<&BillboardCapture>,
        item: Option<(
            &'w BillboardBuffers,
            &'w Character,
            &'w BillboardLayer,
            &'w DynamicUniformIndex<Character>,
        )>,
        (characters, indices, uploads, groups, pages): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let Some((buffers, character, layer, offset)) = item else {
            return RenderCommandResult::Skip;
        };
        let Some(characters) = characters else {
            return RenderCommandResult::Skip;
        };
        let Some(page) = uploads.ready_page(&buffers.points, &pages) else {
            return RenderCommandResult::Skip;
        };
        let Some(poses) = pages.get(&buffers.poses) else {
            return RenderCommandResult::Skip;
        };
        let slot = character.packed_pose_palette_bias & POSE_SLOT_MASK;
        if u64::from(slot) >= poses.buffer.size() / size_of::<crate::poses::Pose>() as u64 {
            return RenderCommandResult::Skip;
        }
        let Some((buffer, format, count)) =
            indices.into_inner().prefix(buffers.points.point_count())
        else {
            return RenderCommandResult::Skip;
        };
        let Some(group) = groups.into_inner().get(page, poses.buffer.id()) else {
            return RenderCommandResult::Skip;
        };
        pass.set_bind_group(3, group, &[]);
        pass.set_bind_group(2, &characters.into_inner().group, &[offset.index()]);
        pass.set_index_buffer(buffer.slice(..), format);
        pass.draw_indexed(0..count, 0, layer.0..layer.0 + 1);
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
    fn extraction_rejects_both_passes_if_a_neighbour_range_or_pose_slot_is_substituted() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::render::MainWorld;
        let mut main = MainWorld::default();
        let mut render = World::new();
        render.init_resource::<VoxelBindGroups>();
        let mut pool = crate::point_pool::PointPool::default();
        let mut buffers = Assets::default();
        let model =
            bevy_rwr_assets::parse_voxel_model(include_str!("../examples/assets/arm.model"))
                .unwrap();
        let child = BillboardBuffers {
            points: pool.allocate(&model.points, &mut buffers).unwrap(),
            poses: buffers.add(ShaderBuffer::from(vec![
                [Mat4::IDENTITY;
                    bevy_rwr_assets::MAX_BONES];
                8
            ])),
        };
        let neighbour = pool.allocate(&model.points, &mut buffers).unwrap();
        assert_eq!(child.points.id(), neighbour.id());
        assert_ne!(child.points, neighbour);
        let entities = [render.spawn_empty().id(), render.spawn_empty().id()];
        let children = [0, 1].map(|index| {
            let entity = entities[index];
            main.spawn((
                RenderEntity::from(entity),
                BillboardDraw {
                    point_count: child.points.point_count(),
                },
                child.clone(),
                SkinnedUniforms {
                    outline_mode: u32::from(index == 1),
                    ..default()
                },
                MeshTag::new(3),
                GlobalTransform::IDENTITY,
                ViewVisibility::VISIBLE,
            ))
            .id()
        });
        link_passes(&mut main.commands(), children);
        main.flush();
        main.insert_resource(buffers);
        render.insert_resource(main);
        let check = |render: &mut World, valid| {
            render.run_system_once(extract_billboards).unwrap();
            for entity in entities {
                assert_eq!(render.get::<BillboardBuffers>(entity).is_some(), valid);
                assert_eq!(render.get::<Character>(entity).is_some(), valid);
            }
        };
        check(&mut render, true);
        for (layer, entity) in [0, 1].into_iter().zip(entities) {
            let data = render.get::<Character>(entity).unwrap();
            assert_eq!(render.get::<BillboardLayer>(entity).unwrap().0, layer);
            assert_eq!(data.packed_widths, 0x4cc0_4b80); // 19 and 15 tenths
            assert_eq!(data.packed_pose_palette_bias, 0x8200_0003);
        }
        render
            .resource_mut::<MainWorld>()
            .entity_mut(children[0])
            .insert(BillboardBuffers {
                points: neighbour,
                ..child.clone()
            });
        check(&mut render, false);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(children[0])
            .insert((child, MeshTag::new(4)));
        check(&mut render, false);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(children[0])
            .insert(MeshTag::new(3));
        check(&mut render, true);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(children[0])
            .insert(SkinnedUniforms {
                outline_mode: 1,
                ..default()
            });
        check(&mut render, false);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(children[0])
            .insert(SkinnedUniforms::default());
        check(&mut render, true);
        render
            .resource_mut::<MainWorld>()
            .entity_mut(children[0])
            .remove::<BillboardBuffers>();
        check(&mut render, false);
    }

    #[test]
    fn extraction_rejects_invalid_tags_and_clears_stale_draws() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::render::MainWorld;
        let mut main = MainWorld::default();
        let mut render = World::new();
        render.init_resource::<VoxelBindGroups>();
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
        render.run_system_once(extract_billboards).unwrap();
        let character = render.get::<Character>(entity).unwrap();
        assert_eq!(
            Affine3::from_transpose(character.world_from_local),
            Affine3::from(transform.affine())
        );
        assert_eq!(character.packed_pose_palette_bias, 7);
        assert_eq!(character.point_offset as usize, first.point_count());
        assert_eq!(render.get::<BillboardBuffers>(entity), Some(&bindings));

        // Reject both a row beyond the source data and a flag-bit overflow.
        for slot in [8, 65_536] {
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert(MeshTag::new(slot));
            render.run_system_once(extract_billboards).unwrap();
            assert!(render.get::<Character>(entity).is_none());
        }
        render
            .resource_mut::<MainWorld>()
            .entity_mut(source)
            .insert(MeshTag::new(7));

        // Neither a hidden pass nor an excessive count can retain the old range.
        for (visibility, count) in [
            (ViewVisibility::HIDDEN, points.point_count()),
            (ViewVisibility::VISIBLE, points.point_count() + 1),
        ] {
            render
                .resource_mut::<MainWorld>()
                .entity_mut(source)
                .insert((visibility, BillboardDraw { point_count: count }));
            render.run_system_once(extract_billboards).unwrap();
            assert!(render.get::<BillboardBuffers>(entity).is_none());
            assert!(render.get::<Character>(entity).is_none());
        }
    }
}
