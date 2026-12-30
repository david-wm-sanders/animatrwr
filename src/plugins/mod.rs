//! Application plugins for interactive viewing and headless capture.
pub mod photographrwr;
mod playback;
mod skeleton;
pub mod viewer;
mod windowless;

use bevy::render::render_resource::{
    TextureFormatFeatureFlags, TextureFormatFeatures, TextureUsages,
};

/// Keep each benchmark or capture update paired with its render frame.
/// Pipelined rendering moves `RenderApp` to another thread at plugin cleanup,
/// preventing direct access to its timestamps and readbacks between updates.
pub fn synchronous_render_plugins() -> bevy::app::PluginGroupBuilder {
    use bevy::prelude::{DefaultPlugins, PluginGroup};

    let plugins = DefaultPlugins.build();
    #[cfg(not(target_arch = "wasm32"))]
    {
        use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
        if plugins.enabled::<PipelinedRenderingPlugin>() {
            return plugins.disable::<PipelinedRenderingPlugin>();
        }
    }
    plugins
}

/// Aggregate Ultra allowance for live views, frozen photographs and overlapping resizes.
pub const ULTRA_RASTER_BUDGET: bevy_voxel_anim::VoxelRasterBudget =
    bevy_voxel_anim::VoxelRasterBudget(3 << 30);

fn supports_linear_colour(features: TextureFormatFeatures) -> bool {
    features
        .allowed_usages
        .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING)
        && features.flags.contains(
            TextureFormatFeatureFlags::BLENDABLE | TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
        )
        && features.flags.sample_count_supported(4)
}

/// Both Standard producers sample scene depth after Bevy's opaque pass.
fn standard_camera() -> bevy::prelude::Camera3d {
    let mut camera = bevy::prelude::Camera3d::default();
    camera.depth_texture_usages =
        (TextureUsages::from(camera.depth_texture_usages) | TextureUsages::TEXTURE_BINDING).into();
    camera
}
