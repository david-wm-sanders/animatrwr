//! Offscreen camera for a prepared single photograph.
use super::{PhotoRequest, PreparedPhoto, shutdown::Preparation};
use crate::plugins::viewer::initial_orbit_transform;
use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    pbr::SpecializedMaterialPipelineCache,
    prelude::*,
    render::{
        MainWorld,
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_resource::{PipelineCache, TextureFormat},
        renderer::RenderDevice,
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
        view::{
            RetainedViewEntity,
            screenshot::{Screenshot, ScreenshotCaptured},
        },
    },
};

// Ordinary scene meshes and diagnostic gizmos stay on the default layer (0).
pub(super) const CAPTURE_LAYER: RenderLayers = RenderLayers::layer(1);

#[derive(Resource)]
pub(super) struct PhotoDraws {
    pub entities: [Entity; 2],
    pub mesh: AssetId<Mesh>,
    pub points: AssetId<ShaderBuffer>,
}

#[derive(Resource)]
pub(super) struct CaptureView {
    camera: Entity,
    target: Handle<Image>,
    size: UVec2,
}

/// Validated RGBA8 sRGB readback. Encoding clears the RGB of fully transparent pixels in place.
#[derive(Resource)]
pub struct CapturedPhoto(pub Image);

#[derive(Resource, Default, PartialEq)]
pub(super) enum CaptureStage {
    #[default]
    WaitingForGpu,
    Rendering,
    Ready,
    Pending(Entity),
    Captured,
}

impl CaptureStage {
    fn observe_frame(&mut self, ready: bool) {
        if matches!(self, Self::Pending(_) | Self::Captured) {
            return;
        }
        *self = match (&*self, ready) {
            (_, false) => Self::WaitingForGpu,
            (Self::WaitingForGpu, true) => Self::Rendering,
            _ => Self::Ready,
        };
    }
}

// At extraction the previous render schedule has completed. Require a full
// additional frame with the same target and both draw pipelines available.
pub(super) fn observe_frame(
    mut main: ResMut<MainWorld>,
    images: Res<RenderAssets<GpuImage>>,
    meshes: Res<RenderAssets<RenderMesh>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    materials: Res<SpecializedMaterialPipelineCache>,
    pipelines: Res<PipelineCache>,
) {
    let Some(view) = main.get_resource::<CaptureView>() else {
        return;
    };
    let draws = main.resource::<PhotoDraws>();
    let key = RetainedViewEntity::new(view.camera.into(), None, 0);
    let ready = images.get(&view.target).is_some()
        && meshes.get(draws.mesh).is_some()
        && buffers.get(draws.points).is_some()
        && materials.get(&key).is_some_and(|ids| {
            draws.entities.iter().all(|&entity| {
                ids.get(&bevy::render::sync_world::MainEntity::from(entity))
                    .is_some_and(|&id| pipelines.get_render_pipeline(id).is_some())
            })
        });
    main.resource_mut::<CaptureStage>().observe_frame(ready);
}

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
    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            CAPTURE_LAYER,
            Msaa::Sample4,
            initial_orbit_transform(),
        ))
        .id();
    commands.insert_resource(CaptureView {
        camera,
        target,
        size: UVec2::new(request.width, request.height),
    });
    commands.init_resource::<CaptureStage>();
    preparation.advance("waiting for the offscreen target, voxel geometry and render pipelines");
}

pub(super) fn request_screenshot(
    mut commands: Commands,
    view: Res<CaptureView>,
    mut stage: ResMut<CaptureStage>,
    mut preparation: ResMut<Preparation>,
) {
    if *stage != CaptureStage::Ready || preparation.stopped() {
        return;
    }
    preparation.advance("waiting for the offscreen screenshot readback");
    let entity = commands
        .spawn(Screenshot::image(view.target.clone()))
        .observe(receive_screenshot)
        .id();
    *stage = CaptureStage::Pending(entity);
}

fn receive_screenshot(
    mut event: On<ScreenshotCaptured>,
    mut commands: Commands,
    view: Res<CaptureView>,
    mut stage: ResMut<CaptureStage>,
    mut preparation: ResMut<Preparation>,
) {
    if *stage != CaptureStage::Pending(event.entity) || preparation.stopped() {
        return;
    }
    if let Err(reason) = validate(&event.image, view.size) {
        preparation.fail(format!("Invalid screenshot: {reason}"));
        return;
    }
    commands.insert_resource(CapturedPhoto(std::mem::take(&mut event.image)));
    *stage = CaptureStage::Captured;
}

fn validate(image: &Image, size: UVec2) -> Result<(), &'static str> {
    if image.size() != size || image.texture_descriptor.size.depth_or_array_layers != 1 {
        return Err("unexpected dimensions");
    }
    if image.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
        return Err("expected RGBA8 sRGB");
    }
    let pixels = image.data.as_deref().ok_or("missing pixel data")?;
    if pixels.len() != size.x as usize * size.y as usize * 4 {
        return Err("unexpected RGBA byte count");
    }
    if !pixels.chunks_exact(4).any(|pixel| pixel[3] != 0) {
        return Err("no visible foreground");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Image {
        let mut image = Image::new_target_texture(2, 1, TextureFormat::Rgba8UnormSrgb, None);
        image.data.as_mut().unwrap()[3] = 255;
        image
    }

    fn pending() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Preparation>()
            .insert_resource(CaptureView {
                camera: Entity::PLACEHOLDER,
                target: Handle::default(),
                size: UVec2::new(2, 1),
            })
            .insert_resource(CaptureStage::Ready)
            .add_systems(Update, request_screenshot);
        app.update();
        let CaptureStage::Pending(entity) = *app.world().resource::<CaptureStage>() else {
            panic!("missing screenshot request");
        };
        (app, entity)
    }

    #[test]
    fn only_one_request_and_only_its_first_result_is_accepted() {
        let (mut app, entity) = pending();
        app.world_mut()
            .resource_mut::<CaptureStage>()
            .observe_frame(true);
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<Entity, With<Screenshot>>()
                .single(world)
                .unwrap(),
            entity
        );
        let stale = world.spawn_empty().observe(receive_screenshot).id();
        world.trigger(ScreenshotCaptured {
            entity: stale,
            image: image(),
        });
        world.flush();
        assert!(!world.contains_resource::<CapturedPhoto>());
        world.trigger(ScreenshotCaptured {
            entity,
            image: image(),
        });
        world.trigger(ScreenshotCaptured {
            entity,
            image: Image::default(),
        });
        world.flush();
        assert_eq!(world.resource::<CapturedPhoto>().0.data, image().data);
        assert!(!world.resource::<Preparation>().stopped());
    }

    #[test]
    fn rejects_malformed_or_blank_images() {
        let size = UVec2::new(2, 1);
        let mut bad = image();
        assert!(validate(&bad, UVec2::new(1, 2)).is_err());
        bad.texture_descriptor.format = TextureFormat::Bgra8UnormSrgb;
        assert!(validate(&bad, size).is_err());
        bad = image();
        bad.data = Some(vec![0; 8]);
        assert!(validate(&bad, size).is_err());
        bad.data = Some(vec![255; 7]);
        assert!(validate(&bad, size).is_err());
        bad.data = None;
        let (mut app, entity) = pending();
        let world = app.world_mut();
        world.trigger(ScreenshotCaptured { entity, image: bad });
        world.flush();
        assert!(!world.contains_resource::<CapturedPhoto>());
        assert!(
            world
                .resource_mut::<Preparation>()
                .finish()
                .unwrap_err()
                .contains("missing pixel data")
        );
    }

    #[test]
    fn late_readback_cannot_override_timeout() {
        let (mut app, entity) = pending();
        let world = app.world_mut();
        world.resource_mut::<Preparation>().expire();
        world.trigger(ScreenshotCaptured {
            entity,
            image: image(),
        });
        world.flush();
        assert!(!world.contains_resource::<CapturedPhoto>());
        assert!(
            world
                .resource_mut::<Preparation>()
                .finish()
                .unwrap_err()
                .contains("screenshot readback")
        );
    }

    #[test]
    fn requires_a_complete_frame_after_gpu_readiness() {
        let mut stage = CaptureStage::default();
        for ready in [false, false, true, false, true] {
            stage.observe_frame(ready);
            assert!(stage != CaptureStage::Ready);
        }
        stage.observe_frame(true);
        assert!(stage == CaptureStage::Ready);
    }
}
