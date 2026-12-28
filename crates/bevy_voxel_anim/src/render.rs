//! Shared index buffer draws in the host camera's ordinary opaque phase.
//! Each character draws a shared index prefix twice in one instanced submission.
mod bindings;
mod characters;
mod compute;
pub mod diagnostics;
mod dither;
mod draw;
mod extract;
pub(crate) mod indirect;
mod pipeline;
mod queue;
#[cfg(feature = "compute-rasterisation")]
pub(crate) mod raster;
mod shared_index_buffer;
mod skinning;
mod standard;
pub(crate) mod status;
mod surface;
#[cfg(test)]
mod uniform_tests;
pub(crate) mod visibility;

use crate::{PointAllocation, SkinnedUniforms, VoxelPath, point_buffer::pack_color};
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

fn register_paths(app: &mut App) {
    let mut request = *app.world().resource::<crate::VoxelRenderPreferences>();
    // Translate the original benchmark marker once for existing plugin hosts.
    if request.path() == VoxelPath::ComputeIndirect
        && !request.compacts_voxels()
        && app
            .world()
            .contains_resource::<diagnostics::CompactBenchmark>()
    {
        request = crate::VoxelRenderPreferences::compacted_with_fallback(
            crate::VoxelFallback::RequireRequested,
        );
        app.insert_resource(request);
    }
    let compute = request.path() != VoxelPath::VertexDirect;
    let visibility = request.gpu_visibility()
        || (request.path() == VoxelPath::ComputeIndirect
            && app
                .world()
                .contains_resource::<visibility::VoxelVisibilityProbe>());
    // Both the vertex-only and compute paths consume these libraries.
    bevy::shader::load_shader_library!(app, "shaders/formats/voxel8.wesl");
    bevy::shader::load_shader_library!(app, "shaders/animation/skinning.wesl");
    bevy::shader::load_shader_library!(app, "shaders/common/colour.wesl");
    if compute || cfg!(feature = "compute-rasterisation") {
        bevy::asset::embedded_asset!(app, "skin_centres.wesl");
    }
    let surfaces = matches!(
        request.path(),
        VoxelPath::ComputeDirect | VoxelPath::ComputeIndirect
    );
    if surfaces {
        bevy::asset::embedded_asset!(app, "surface_composite.wesl");
    }
    if visibility {
        bevy::asset::embedded_asset!(app, "voxel_visibility.wesl");
    }
    if request.gpu_visibility() {
        bevy::asset::embedded_asset!(app, "voxel_commands.wesl");
    }
    if request.compacts_voxels() && request.fallback() == crate::VoxelFallback::Allow {
        app.init_resource::<diagnostics::VisibilityDiagnostics>();
    }
    let render = app.sub_app_mut(RenderApp);
    status::register(render, request);
    if compute {
        skinning::register(render);
    }
    if visibility {
        visibility::register(render, request.gpu_visibility());
    }
    if surfaces {
        surface::register(render);
    } else {
        dither::register(render);
    }
    match request.path() {
        VoxelPath::ComputeIndirect if request.compacts_voxels() => {
            indirect::hybrid::register(render);
        }
        VoxelPath::ComputeIndirect => indirect::register(render),
        VoxelPath::GpuIndirect => indirect::gpu::register(render),
        VoxelPath::ComputeDirect | VoxelPath::VertexDirect => {}
    }
}

pub(super) fn register(app: &mut App) {
    let high = app
        .world()
        .get_resource::<crate::VoxelRenderPreferences>()
        .is_some_and(|p| p.compacts_voxels());
    if high || cfg!(feature = "compute-rasterisation") {
        bevy::asset::embedded_asset!(app, "shaders/raster/camera.wesl");
        #[cfg(feature = "compute-rasterisation")]
        bevy::asset::embedded_asset!(app, "shaders/raster/distribute.wesl");
        bevy::asset::embedded_asset!(app, "shaders/raster/contours.wesl");
        if app.get_sub_app(RenderApp).is_some() {
            bevy::shader::load_shader_library!(app, "shaders/raster/footprint.wesl");
            bevy::shader::load_shader_library!(app, "shaders/raster/candidate.wesl");
            bevy::shader::load_shader_library!(app, "shaders/raster/compact.wesl");
            bevy::shader::load_shader_library!(app, "shaders/raster/atlas.wesl");
        } else {
            bevy::asset::embedded_asset!(app, "shaders/raster/footprint.wesl");
            bevy::asset::embedded_asset!(app, "shaders/raster/candidate.wesl");
            bevy::asset::embedded_asset!(app, "shaders/raster/compact.wesl");
            bevy::asset::embedded_asset!(app, "shaders/raster/atlas.wesl");
        }
    }
    // Asset-only hosts can load the billboard shader without a render world.
    bevy::asset::embedded_asset!(app, "skinned_billboard.wesl");
    if app.get_sub_app(RenderApp).is_none() {
        // Asset-only hosts may install ShaderLoader later. Embed without loading.
        bevy::asset::embedded_asset!(app, "shaders/formats/voxel8.wesl");
        bevy::asset::embedded_asset!(app, "shaders/animation/skinning.wesl");
        bevy::asset::embedded_asset!(app, "shaders/common/colour.wesl");
        bevy::asset::embedded_asset!(app, "skin_centres.wesl");
        return;
    }
    app.add_plugins(SyncComponentPlugin::<BillboardDraw>::default());
    super::point_pool::register(app.sub_app_mut(RenderApp));
    if high {
        app.add_plugins(bevy::render::extract_component::ExtractComponentPlugin::<
            indirect::standard::VoxelStandardCamera,
        >::default());
    }
    register_paths(app);
    #[cfg(feature = "compute-rasterisation")]
    raster::register(app);
    #[cfg(feature = "visibility-probe")]
    if app
        .world()
        .contains_resource::<diagnostics::VisibilityProbe>()
    {
        diagnostics::register(app);
    }
    app.sub_app_mut(RenderApp)
        .init_resource::<crate::VoxelOutlineSettings>()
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

#[test]
#[ignore = "requires a graphics adapter"]
fn startup_only_installs_requested_render_resources() {
    use VoxelPath::{ComputeDirect, ComputeIndirect, GpuIndirect, VertexDirect};
    use bevy::render::render_resource::PipelineCache;

    let gpu = crate::point_pool::tests::new_device();
    for (path, probe, compact) in [
        (VertexDirect, false, false),
        (ComputeDirect, false, false),
        (ComputeIndirect, false, false),
        (ComputeIndirect, true, false),
        (GpuIndirect, false, false),
        (ComputeIndirect, false, true),
    ] {
        let mut app = App::new();
        let request = if compact {
            crate::VoxelRenderPreferences::compacted()
        } else {
            crate::VoxelRenderPreferences::new(path, default())
        };
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Shader>()
            .insert_resource(request);
        if probe {
            app.init_resource::<visibility::VoxelVisibilityProbe>();
        }
        let mut render = SubApp::new();
        render
            .insert_resource(app.world().resource::<AssetServer>().clone())
            .insert_resource(gpu.0.clone())
            .insert_resource(gpu.2.clone())
            .insert_resource(gpu.3.clone())
            .insert_resource(PipelineCache::new(gpu.0.clone(), true));
        app.insert_sub_app(RenderApp, render);
        register_paths(&mut app);
        let live = app
            .world()
            .get_resource::<diagnostics::VisibilityDiagnostics>();
        assert_eq!(
            live.map(|d| d.mode),
            compact.then_some(diagnostics::VisibilityMode::Off)
        );
        let world = app.sub_app_mut(RenderApp).world_mut();
        world.run_schedule(RenderStartup);
        assert_eq!(
            world.contains_resource::<dither::Views>(),
            matches!(path, VertexDirect | GpuIndirect)
        );
        assert_eq!(
            world.contains_resource::<surface::Surfaces>(),
            matches!(path, ComputeDirect | ComputeIndirect)
        );
        assert_eq!(
            world.contains_resource::<indirect::hybrid::Hybrid>(),
            compact
        );
        assert_eq!(
            world.contains_resource::<skinning::Pipelines>(),
            path != VertexDirect
        );
        assert_eq!(
            world.contains_resource::<skinning::Prepared>(),
            path != VertexDirect
        );
        assert_eq!(
            world.contains_resource::<indirect::DrawGroups>(),
            path == ComputeIndirect
        );
        assert_eq!(
            world.contains_resource::<visibility::VoxelVisibilityMasks>(),
            probe || path == GpuIndirect
        );
        assert_eq!(
            world.contains_resource::<skinning::SkinningMask>(),
            path == GpuIndirect
        );
        assert_eq!(
            world.contains_resource::<indirect::gpu::Commands>(),
            path == GpuIndirect
        );
        assert_eq!(
            world.contains_resource::<compute::ComputeEncoder>(),
            path == GpuIndirect
        );
    }
}
