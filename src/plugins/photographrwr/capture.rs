//! Offscreen camera for a prepared single photograph.
use super::{PhotoRequest, PreparedPhoto, shutdown::Preparation};
use crate::plugins::viewer::initial_orbit_transform;
use bevy::{
    camera::RenderTarget,
    prelude::*,
    render::{render_resource::TextureFormat, renderer::RenderDevice},
};

pub(super) fn setup(
    mut commands: Commands,
    request: Res<PhotoRequest>,
    prepared: Res<PreparedPhoto>,
    mut preparation: ResMut<Preparation>,
    device: Res<RenderDevice>,
    mut images: ResMut<Assets<Image>>,
) {
    if preparation.stopped() || !matches!(*prepared, PreparedPhoto::Character(_)) {
        return;
    }

    let limit = device.limits().max_texture_dimension_2d;
    if request.width.max(request.height) > limit {
        preparation.fail(format!(
            "Requested image {} x {} exceeds the GPU limit of {limit} pixels per side",
            request.width, request.height
        ));
        return;
    }

    // The camera holds the strong handle to the single-sample resolve target.
    let target = images.add(Image::new_target_texture(
        request.width,
        request.height,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(target.into()),
        Msaa::Sample4,
        initial_orbit_transform(),
    ));
}
