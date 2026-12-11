use bevy::asset::embedded_asset;
use bevy::camera_controller::free_camera::FreeCameraPlugin;
use bevy::prelude::*;

mod assets;
mod components;
mod parsing;
mod resources;
mod systems;

use assets::*;
use bevy::window::WindowResolution;
use systems::*;

fn main() {
    let mut app = App::new();

    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "animatrwr".into(),
                // decorations: false,
                resolution: WindowResolution::new(800, 600),
                ..default()
            }),
            ..default()
        }),
        FreeCameraPlugin,
    ))
    .init_asset::<VoxelModelAsset>()
    .init_asset::<VoxelAnimationAsset>()
    .init_asset_loader::<VoxelModelLoader>()
    .init_asset_loader::<VoxelAnimationLoader>()
    .add_plugins(MaterialPlugin::<SkinnedBillboardMaterial>::default());

    embedded_asset!(app, "assets/agent.model");
    embedded_asset!(app, "assets/walk.animation");
    embedded_asset!(app, "assets/dance2.animation");
    embedded_asset!(app, "assets/dance3.animation");

    app.add_systems(Startup, (setup_scene, setup_assets_and_libraries))
        .add_systems(
            Update,
            (
                spawn_instances_if_ready,
                animate_skeletons,
                update_skinned_materials,
            )
                .chain(),
        )
        .run();
}
