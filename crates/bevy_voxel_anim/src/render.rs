//! Shared index buffer draws in the host camera's ordinary opaque phase.
//! Each character draws a shared index prefix twice in one instanced submission.
mod bindings;
mod characters;
#[cfg(feature = "experimental-compute-skinning")]
mod compute;
mod draw;
mod extract;
#[cfg(feature = "experimental-compute-skinning")]
mod indirect;
mod pipeline;
mod queue;
mod shared_index_buffer;
#[cfg(feature = "experimental-compute-skinning")]
mod skinning;
pub(crate) mod status;
#[cfg(test)]
mod uniform_tests;
#[cfg(feature = "experimental-multi-draw")]
pub(crate) mod visibility;

use crate::{PointAllocation, SkinnedUniforms, point_buffer::pack_color};
use bevy::{
    camera::visibility::{VisibilityClass, add_visibility_class},
    core_pipeline::core_3d::Opaque3d,
    math::{Affine3, Affine3Ext},
    mesh::MeshTag,
    pbr::MeshPipelineSystems,
    prelude::*,
    render::{
        ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        render_phase::AddRenderCommand,
        render_resource::{ShaderType, SpecializedRenderPipelines},
        storage::ShaderBuffer,
        sync_component::{SyncComponent, SyncComponentPlugin},
    },
};
pub use bindings::VoxelBindGroups;
use draw::DrawBillboard;
use pipeline::BillboardPipeline;

/// One indexed draw for both the main and outline layers.
/// A separate visibility class keeps these draws out of the stock mesh queue.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Transform, Visibility, VisibilityClass)]
#[component(on_add = add_visibility_class::<BillboardDraw>)]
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

// embedded_path! resolves relative to this file, beside the shader and lib.rs.
fn billboard_shader(server: &AssetServer) -> Handle<Shader> {
    let path = bevy::asset::embedded_path!("skinned_billboard.wesl");
    server.load(bevy::asset::AssetPath::from(path).with_source("embedded"))
}

pub(super) fn register(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.add_plugins(SyncComponentPlugin::<BillboardDraw>::default());
    super::point_pool::register(app.sub_app_mut(RenderApp));
    let request = *app.world().resource::<crate::VoxelRenderPreferences>();
    status::register(app.sub_app_mut(RenderApp), request);
    #[cfg(feature = "experimental-multi-draw")]
    if matches!(
        request.path(),
        crate::VoxelPath::ComputeIndirect | crate::VoxelPath::GpuIndirect
    ) && (request.gpu_visibility()
        || app
            .world()
            .contains_resource::<visibility::VoxelVisibilityProbe>())
    {
        visibility::register(app.sub_app_mut(RenderApp), request.gpu_visibility());
    }
    #[cfg(feature = "experimental-compute-skinning")]
    {
        let render = app.sub_app_mut(RenderApp);
        skinning::register(render, request);
        indirect::register(render, request);
    }
    app.sub_app_mut(RenderApp)
        .init_gpu_resource::<characters::CharacterTable>()
        .init_gpu_resource::<shared_index_buffer::SharedIndexBuffer>()
        .init_gpu_resource::<VoxelBindGroups>()
        .add_systems(
            ExtractSchedule,
            (extract::extract_billboards, shared_index_buffer::report),
        )
        .init_gpu_resource::<SpecializedRenderPipelines<BillboardPipeline>>()
        .add_render_command::<Opaque3d, DrawBillboard>()
        .add_systems(
            RenderStartup,
            pipeline::init_pipeline.after(MeshPipelineSystems),
        )
        .add_systems(
            Render,
            (
                shared_index_buffer::prepare.in_set(RenderSystems::PrepareResources),
                queue::queue_billboards
                    .in_set(RenderSystems::Queue)
                    .after(RenderSystems::QueueMeshes),
                (characters::prepare, bindings::prepare).in_set(RenderSystems::PrepareBindGroups),
            ),
        );
}
