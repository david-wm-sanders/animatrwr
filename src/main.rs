use bevy::asset::{
    embedded_asset,
    io::{file::FileAssetReader, AssetSourceBuilder},
};
use bevy::camera_controller::pan_orbit_camera::controller::MinimalPanOrbitCameraPlugin;
use bevy::prelude::*;
use bevy::window::WindowResolution;

use animatrwr::assets::{VoxelAnimationAsset, VoxelModelAsset};
use animatrwr::discovery::{
    discover_vanilla_models, find_rwr_install_path, find_soldier_animations,
};
use animatrwr::systems::setup_scene;
use animatrwr::systems::DiscoveredRwrFiles;
use animatrwr::{spawn_voxel_character, VoxelAnimPlugin};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let override_path = args
        .windows(2)
        .find(|pair| pair[0] == "--rwr-dir")
        .map(|pair| PathBuf::from(&pair[1]));
    let rwr_path = find_rwr_install_path(override_path.as_deref());
    let mut app = App::new();
    if let Some(path) = &rwr_path {
        info!(
            "Configuring external RWR asset source rooted at {}",
            path.display()
        );
        let root = path.clone();
        app.register_asset_source(
            "rwr",
            AssetSourceBuilder::new(move || Box::new(FileAssetReader::new(root.clone()))),
        );
        let models = discover_vanilla_models(path).unwrap_or_else(|error| {
            warn!("Could not scan RWR models: {error}");
            Vec::new()
        });
        let animations = find_soldier_animations(path);
        let relative_models: Vec<PathBuf> = models
            .into_iter()
            .filter_map(|file| file.strip_prefix(path).ok().map(PathBuf::from))
            .collect();
        let relative_animations =
            animations.and_then(|file| file.strip_prefix(path).ok().map(PathBuf::from));
        info!(
            "RWR discovery produced {} model candidates; soldier animations: {}",
            relative_models.len(),
            relative_animations
                .as_ref()
                .map_or("not found".to_owned(), |p| p.display().to_string())
        );
        app.insert_resource(DiscoveredRwrFiles {
            models: relative_models,
            animations: relative_animations,
        });
    } else {
        warn!("RWR installation path could not be resolved; using bundled fallback assets (pass --rwr-dir <path> to set it manually)");
    }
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
    let entity = spawn_voxel_character(
        &mut commands,
        model,
        animations,
        "dancing, flossing",
        Transform::IDENTITY,
    );
    commands
        .entity(entity)
        .insert(animatrwr::systems::DemoCharacter);
}
