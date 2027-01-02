//! Keep the embedded namespace identical for the host and offline resolvers.
use bevy::{prelude::App, render::RenderApp};

pub(super) fn embed(app: &mut App) {
    bevy::asset::embedded_asset!(app, "surface_composite.wesl");
    bevy::asset::embedded_asset!(app, "voxel_visibility.wesl");
    bevy::asset::embedded_asset!(app, "voxel_commands.wesl");
    bevy::asset::embedded_asset!(app, "skin_centres.wesl");
    bevy::asset::embedded_asset!(app, "shaders/raster/camera.wesl");
    bevy::asset::embedded_asset!(app, "shaders/raster/distribute.wesl");
    bevy::asset::embedded_asset!(app, "shaders/raster/contours.wesl");
    bevy::asset::embedded_asset!(app, "shaders/raster/selection.wesl");
    bevy::asset::embedded_asset!(app, "skinned_billboard.wesl");
    bevy::asset::embedded_asset!(app, "shaders/formats/voxel8.wesl");
    bevy::asset::embedded_asset!(app, "shaders/animation/skinning.wesl");
    bevy::asset::embedded_asset!(app, "shaders/raster/compact.wesl");
    bevy::asset::embedded_asset!(app, "shaders/formats/position_colour.wesl");
    bevy::asset::embedded_asset!(app, "shaders/raster/project_static.wesl");
    #[cfg(feature = "visibility-probe")]
    bevy::asset::embedded_asset!(app, "render/diagnostics/probe/owners.wesl");
    if app.get_sub_app(RenderApp).is_some() {
        bevy::shader::load_shader_library!(app, "shaders/common/colour.wesl");
        bevy::shader::load_shader_library!(app, "shaders/raster/footprint.wesl");
        bevy::shader::load_shader_library!(app, "shaders/raster/candidate.wesl");
        bevy::shader::load_shader_library!(app, "shaders/raster/atlas.wesl");
    } else {
        bevy::asset::embedded_asset!(app, "shaders/common/colour.wesl");
        bevy::asset::embedded_asset!(app, "shaders/raster/footprint.wesl");
        bevy::asset::embedded_asset!(app, "shaders/raster/candidate.wesl");
        bevy::asset::embedded_asset!(app, "shaders/raster/atlas.wesl");
    }
}
