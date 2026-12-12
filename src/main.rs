use bevy::asset::embedded_asset;
use bevy::camera_controller::pan_orbit_camera::controller::MinimalPanOrbitCameraPlugin;
use bevy::prelude::*;
use bevy::window::WindowResolution;

use animatrwr::assets::{VoxelAnimationAsset, VoxelModelAsset};
use animatrwr::systems::setup_scene;
use animatrwr::{spawn_voxel_character, VoxelAnimPlugin};

fn main() {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "animatrwr".into(),
                resolution: WindowResolution::new(800, 600),
                ..default()
            }),
            ..default()
        }),
        MinimalPanOrbitCameraPlugin,
        VoxelAnimPlugin,
    ));

    embedded_asset!(app, "assets/agent.model");
    embedded_asset!(app, "assets/soldier_agent_female_xmas.model");
    embedded_asset!(app, "assets/soldier.animations");

    app.add_systems(Startup, (setup_scene, setup_demo_character));
    app.run();
}

fn setup_demo_character(mut commands: Commands, asset_server: Res<AssetServer>) {
    let model: Handle<VoxelModelAsset> =
        asset_server.load("embedded://animatrwr/assets/soldier_agent_female_xmas.model");
    let animations: Handle<VoxelAnimationAsset> =
        asset_server.load("embedded://animatrwr/assets/soldier.animations");
    spawn_voxel_character(
        &mut commands,
        model,
        animations,
        "walking",
        Transform::IDENTITY,
    );
}
