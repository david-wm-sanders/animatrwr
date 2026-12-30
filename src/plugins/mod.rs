//! Application plugins for interactive viewing and headless capture.
pub mod photographrwr;
mod playback;
mod skeleton;
pub mod viewer;
mod windowless;

use bevy::render::render_resource::{
    TextureFormatFeatureFlags, TextureFormatFeatures, TextureUsages,
};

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
