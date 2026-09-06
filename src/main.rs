use bevy::camera_controller::free_camera::FreeCameraPlugin;
// use bevy::gizmos::GizmoPlugin;
use bevy::prelude::*;
use bevy::asset::embedded_asset;
// use bevy::log::info;

mod assets;
mod components;
mod resources;
mod systems;
mod parsing;

use assets::*;
use systems::*;

fn main() {
    let mut app = App::new();

    app.add_plugins((DefaultPlugins, FreeCameraPlugin))
        // .init_asset::<PointCloudBuffer>()
        .init_asset::<VoxelModelAsset>()
        .init_asset::<VoxelAnimationAsset>()
        .init_asset_loader::<VoxelModelLoader>()
        .init_asset_loader::<VoxelAnimationLoader>()
        .add_plugins(MaterialPlugin::<SkinnedBillboardMaterial>::default());

    // Embed the asset files
    embedded_asset!(app, "assets/agent.model");
    embedded_asset!(app, "assets/agent_walk.animation");

    app.add_systems(Startup, (
            setup_scene,
            setup_assets_and_libraries,
            spawn_debug_quad,
            spawn_debug_cube,
        ).chain())
        .add_systems(Update, (
            // debug_asset_loading,
            // log_pipeline_errors,
            // check_shader_loaded,
            animate_skeletons,
            update_skinned_materials,
            spawn_instances_if_ready,
            // test_gizmo,
            debug_point_cloud_with_gizmos,
            // debug_mesh_visibility,
        ).chain())
        .run();
}