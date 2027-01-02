//! Shared index buffer draws in the host camera's ordinary opaque phase.
//! Each character draws a shared index prefix twice in one instanced submission.
mod bindings;
mod compute;
pub mod diagnostics;
mod dither;
mod draw;
mod extract;
pub(crate) mod glow;
pub(crate) mod indirect;
mod input;
mod instances;
mod pipeline;
mod queue;
pub(crate) mod raster;
mod registry;
mod shared_index_buffer;
mod skinning;
mod standard;
#[cfg(feature = "static-cloud")]
pub mod static_cloud;
#[cfg(feature = "static-cloud")]
mod static_draw;
pub(crate) mod status;
mod submission;
mod surface;
mod upload;
#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/fixtures.rs"
));

pub(crate) mod visibility;

use crate::VoxelPath;
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    mesh::MeshTag,
    pbr::MeshPipelineSystems,
    prelude::*,
    render::{
        ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems,
        render_phase::AddRenderCommand, render_resource::SpecializedRenderPipelines,
        sync_component::SyncComponentPlugin,
    },
};
pub use bindings::VoxelBindGroups;
use draw::DrawBillboard;
use pipeline::BillboardPipeline;
pub use status::VoxelRenderStatus;
pub use visibility::{VoxelVisibilityMasks, VoxelVisibilityProbe};

use bevy_animated_pointclouds::draw::{FLAG_BONE_COLOR, GpuCloudInstance, POSE_SLOT_MASK};
pub use bevy_animated_pointclouds::{BillboardBuffers, BillboardDraw};
pub(super) type DrawSource = (
    &'static BillboardDraw,
    &'static BillboardBuffers,
    &'static MeshTag,
);

fn billboard_shader(server: &AssetServer) -> Handle<Shader> {
    server.load("embedded://bevy_animated_pointclouds/skinned_billboard.wesl")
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
    let surfaces = matches!(
        request.path(),
        VoxelPath::ComputeDirect | VoxelPath::ComputeIndirect
    );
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

/// Install once after the host plugins. Asset-only hosts need no GPU.
/// Providers can register layouts before or after this plugin, up to app finish.
pub struct AnimatedPointCloudPlugin;
impl Plugin for AnimatedPointCloudPlugin {
    fn build(&self, app: &mut App) {
        use bevy_animated_pointclouds::{CloudAppExt, SkinnedVoxels};
        app.init_resource::<crate::VoxelRenderPreferences>()
            .init_resource::<status::VoxelRenderStatus>();
        if let Err(error) = app.try_register_cloud_layout::<SkinnedVoxels<17>>() {
            error!("{error}");
            return;
        }
        #[cfg(feature = "static-cloud")]
        if let Err(error) =
            app.try_register_cloud_layout::<bevy_animated_pointclouds::StaticCloud>()
        {
            error!("{error}");
            return;
        }
        if app.get_sub_app(RenderApp).is_some() {
            register(app);
        }
    }

    fn finish(&self, app: &mut App) {
        // Capture layouts registered by later providers before RenderStartup.
        if app.get_sub_app(RenderApp).is_some() {
            let layouts = registry::Registry::load(app);
            submission::install(app, &layouts);
            app.sub_app_mut(RenderApp).insert_resource(layouts);
        }
    }
}

fn register(app: &mut App) {
    let high = app
        .world()
        .get_resource::<crate::VoxelRenderPreferences>()
        .is_some_and(|p| p.compacts_voxels());
    app.add_plugins(SyncComponentPlugin::<BillboardDraw>::default());
    upload::register(app.sub_app_mut(RenderApp));
    if high {
        app.add_plugins(bevy::render::extract_component::ExtractComponentPlugin::<
            indirect::standard::VoxelStandardCamera,
        >::default());
    }
    register_paths(app);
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
        .init_gpu_resource::<glow::Selection>()
        .add_systems(ExtractSchedule, glow::extract)
        .init_gpu_resource::<instances::CloudInstanceTable>()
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
                (instances::prepare, bindings::prepare).in_set(RenderSystems::PrepareBindGroups),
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
