//! Desktop host. The simulation and its pause contract also run headlessly.

mod input;
mod language;
mod settings;
#[cfg(test)]
mod tests;
mod ui;

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    feathers::{FeathersPlugins, dark_theme::create_dark_theme, theme::UiTheme},
    prelude::*,
};
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use pause_host::{PausePlugin, PauseSet, Playback};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Cube".into(),
                resolution: (800, 600).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((FeathersPlugins, EnhancedInputPlugin, PausePlugin))
        .add_plugins((language::install, input::install, ui::install))
        .insert_resource(settings::Settings::startup())
        .insert_resource(UiTheme(create_dark_theme()))
        .add_systems(Startup, scene.spawn())
        .add_systems(Update, rotate.after(PauseSet::Apply))
        .run();
}

#[derive(Component, Default, Clone)]
struct Rotor;

fn scene() -> impl SceneList {
    bsn_list! {
        Camera3d
        IsDefaultUiCamera
        Tonemapping::None
        DebandDither::Disabled
        Transform::from_xyz(2.0, 1.5, 3.0).looking_at(Vec3::ZERO, Vec3::Y)
        --
        PointLight
        Transform::from_xyz(2.0, 3.0, 4.0)
        --
        Rotor
        Mesh3d(asset_value(Cuboid::new(1.0, 1.0, 1.0)))
        MeshMaterial3d::<StandardMaterial>(asset_value(Color::srgb(0.2, 0.6, 0.9)))
    }
}

fn rotate(
    time: Res<Time>,
    playback: Res<Playback>,
    settings: Res<settings::Settings>,
    mut cubes: Query<&mut Transform, With<Rotor>>,
) {
    let angle = settings.speed().radians(time.delta(), playback.paused());
    if angle != 0.0 {
        for mut transform in &mut cubes {
            transform.rotate_y(angle);
        }
    }
}
