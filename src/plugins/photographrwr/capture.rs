//! Offscreen camera for a prepared single photograph.
use super::{
    shutdown::Preparation,
    sticks::{self, SkeletonDraw},
};
use bevy::{
    camera::{CameraOutputMode, RenderTarget, visibility::RenderLayers},
    pbr::SpecializedMaterialPipelineCache,
    prelude::*,
    render::{
        MainWorld,
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_resource::{BlendState, PipelineCache, TextureFormat},
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_world::RenderEntity,
        texture::GpuImage,
        view::{
            DebandDither, RetainedViewEntity, Tonemapping,
            screenshot::{Screenshot, ScreenshotCaptured},
        },
    },
};
use bevy_voxel_anim::{
    BillboardCapture, VoxelPath, VoxelRenderIssue, VoxelRenderStatus, VoxelStatusPublished,
};

// Ordinary scene meshes and diagnostic gizmos stay on the default layer (0).
pub(in crate::plugins) const CAPTURE_LAYER: RenderLayers = RenderLayers::layer(1);

#[derive(Resource)]
pub(in crate::plugins) struct PhotoDraws {
    pub transform: Transform,
    pub projection: Projection,
    pub size: UVec2,
    pub msaa: Msaa,
    pub billboard: Entity,
    pub frozen_path: Option<VoxelPath>,
    pub points: AssetId<ShaderBuffer>,
}

#[derive(Resource)]
pub(in crate::plugins) struct CaptureView {
    pub camera: Entity,
    overlay: Option<Entity>,
    target: Handle<Image>,
    size: UVec2,
}

/// Validated RGBA8 sRGB readback. Encoding converts to straight alpha in place.
#[derive(Resource)]
pub struct CapturedPhoto(pub Image);

#[derive(Resource, Default, PartialEq)]
pub(in crate::plugins) enum CaptureStage {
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

#[derive(bevy::ecs::system::SystemParam)]
struct CaptureAssets<'w> {
    images: Res<'w, RenderAssets<GpuImage>>,
    meshes: Res<'w, RenderAssets<RenderMesh>>,
    buffers: Res<'w, RenderAssets<GpuShaderBuffer>>,
    materials: Res<'w, SpecializedMaterialPipelineCache>,
    pipelines: Res<'w, PipelineCache>,
}

// A readback can arrive before the next extract observes its draw. Only release
// the pixels once both events have arrived for this particular screenshot.
#[derive(Resource, Default)]
pub(in crate::plugins) struct ReadbackCheck {
    armed: bool,
    verified: bool,
    image: Option<Image>,
}

fn verify_readback(main: &mut MainWorld, ready: bool) {
    let Some(mut check) = main.get_resource_mut::<ReadbackCheck>() else {
        return;
    };
    if check.verified {
        return;
    }
    if !check.armed {
        check.armed = true;
        return;
    }
    if !ready {
        main.resource_mut::<Preparation>()
            .fail("Screenshot frame did not submit the expected voxel path");
        return;
    }
    check.verified = true;
    if let Some(image) = check.image.take() {
        main.insert_resource(CapturedPhoto(image));
        *main.resource_mut::<CaptureStage>() = CaptureStage::Captured;
        main.remove_resource::<ReadbackCheck>();
    }
}

fn matches_path(
    frozen: Option<VoxelPath>,
    active: Option<VoxelPath>,
    requested: VoxelPath,
) -> bool {
    match (frozen, active) {
        (None, _) => active == Some(requested),
        (Some(live), Some(photo)) => {
            (live == VoxelPath::VertexDirect) == (photo == VoxelPath::VertexDirect)
        }
        _ => false,
    }
}

// At extraction the previous render schedule has completed. Require a full
// additional frame with the same target and all visible draws ready.
fn observe_frame(
    mut main: ResMut<MainWorld>,
    mut commands: Commands,
    assets: CaptureAssets,
    captures: Query<&BillboardCapture>,
) {
    let Some(view) = main.get_resource::<CaptureView>() else {
        return;
    };
    let Some(draws) = main.get_resource::<PhotoDraws>() else {
        return;
    };
    if !main.contains_resource::<CaptureStage>() {
        return;
    }
    // Only skeleton overlays use stock material pipelines. The voxel draw
    // acknowledges both instances through BillboardCapture after submission.
    let ready_for = |camera: Entity, entity: Entity| {
        let key = RetainedViewEntity::new(camera.into(), None, 0);
        let main_entity = bevy::render::sync_world::MainEntity::from(entity);
        assets
            .materials
            .get(&key)
            .and_then(|ids| ids.get(&main_entity).copied())
            .is_some_and(|id| assets.pipelines.get_render_pipeline(id).is_some())
    };
    let skeleton = main.get_resource::<SkeletonDraw>();
    // Read the previous frame before deferred commands arm the next one.
    // The camera can survive a catalogue change, so check the current billboard ID.
    let character_ready = skeleton.is_some_and(|s| s.only)
        || main.get::<RenderEntity>(view.camera).is_some_and(|camera| {
            let camera = camera.id();
            commands
                .entity(camera)
                .insert(BillboardCapture::new(draws.billboard));
            assets.buffers.get(draws.points).is_some()
                && captures
                    .get(camera)
                    .is_ok_and(|c| c.submitted(draws.billboard))
        });
    let report = main
        .get_resource::<VoxelRenderStatus>()
        .and_then(|s| s.view(view.camera))
        .copied();
    let only = skeleton.is_some_and(|s| s.only);
    // F12 can arrive before the viewer has published its first report.
    // The experimental viewer deliberately makes this camera direct.
    let frozen_path = draws.frozen_path.or_else(|| {
        main.get::<bevy::render::view::NoIndirectDrawing>(view.camera)?;
        report?.available
    });
    if !only
        && frozen_path.is_none()
        && let Some(r) = report
        && (r.available != Some(r.requested) || r.issue == Some(VoxelRenderIssue::Capacity))
    {
        main.resource_mut::<Preparation>().fail(format!(
            "Cannot photograph using {}: {:?}",
            r.requested, r.issue
        ));
        return;
    }
    let path_ready =
        only || report.is_some_and(|r| matches_path(frozen_path, r.active(), r.requested));
    let ready = path_ready
        && assets.images.get(&view.target).is_some()
        && character_ready
        && skeleton.is_none_or(|s| {
            assets.meshes.get(s.mesh).is_some()
                && ready_for(view.overlay.unwrap_or(view.camera), s.entity)
        });
    main.resource_mut::<CaptureStage>().observe_frame(ready);
    verify_readback(&mut main, ready);
}

pub(in crate::plugins) fn register(app: &mut App) {
    use bevy::render::{ExtractSchedule, RenderApp};
    app.add_systems(
        Update,
        (
            setup.run_if(resource_added::<PhotoDraws>),
            request_screenshot
                .after(setup)
                .run_if(resource_exists::<CaptureStage>),
        ),
    );
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(ExtractSchedule, observe_frame.after(VoxelStatusPublished));
    }
}

fn setup(
    mut commands: Commands,
    draws: Res<PhotoDraws>,
    skeleton: Option<Res<SkeletonDraw>>,
    preferences: Option<Res<bevy_voxel_anim::VoxelRenderPreferences>>,
    mut preparation: ResMut<Preparation>,
    view: Option<Res<CaptureView>>,
    mut images: ResMut<Assets<Image>>,
) {
    if preparation.stopped() {
        return;
    }

    commands.insert_resource(CaptureStage::default());
    preparation.advance("waiting for the offscreen target, visible geometry and render pipelines");
    let pose = (draws.transform, draws.projection.clone());
    if let Some(view) = view {
        if let Some(overlay) = view.overlay {
            commands.entity(overlay).insert(pose.clone());
        }
        commands.entity(view.camera).insert(pose);
        return;
    }
    // The camera holds the strong handle to the single-sample resolve target.
    let target = images.add(Image::new_target_texture(
        draws.size.x,
        draws.size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    // Clear depth for the second pass while preserving the colour attachment.
    // Sticks occlude each other, but the model cannot hide them.
    let mut camera_for = |layer, order, clear_color, output_mode| {
        commands
            .spawn((
                Camera3d::default(),
                Camera {
                    order,
                    clear_color,
                    output_mode,
                    ..default()
                },
                RenderTarget::Image(target.clone().into()),
                layer,
                draws.msaa,
                pose.clone(),
            ))
            .id()
    };
    let only = skeleton.as_ref().is_some_and(|s| s.only);
    let layered = skeleton.is_some() && !only;
    let camera = camera_for(
        if only { sticks::LAYER } else { CAPTURE_LAYER },
        0,
        ClearColorConfig::Custom(Color::NONE),
        if layered {
            CameraOutputMode::Skip
        } else {
            default()
        },
    );
    // The intermediate texture already contains both passes. Bevy defaults
    // to alpha blending for later cameras, which would apply coverage twice.
    let overlay = layered.then(|| {
        camera_for(
            sticks::LAYER,
            1,
            ClearColorConfig::None,
            CameraOutputMode::Write {
                blend_state: Some(BlendState::REPLACE),
                clear_color: ClearColorConfig::Custom(Color::NONE),
            },
        )
    });
    // StandardMaterial normally tone-maps its colours. The billboard shader
    // writes linear bone colours directly, so match it on the skeleton camera.
    if skeleton.is_some() {
        commands
            .entity(overlay.unwrap_or(camera))
            .insert((Tonemapping::None, DebandDither::Disabled));
    }
    // F12 needs per-draw acknowledgement even during the GPU visibility experiment.
    if preferences.is_some_and(|request| request.direct_capture()) {
        commands
            .entity(camera)
            .insert(bevy::render::view::NoIndirectDrawing);
    }
    commands.insert_resource(CaptureView {
        camera,
        overlay,
        target,
        size: draws.size,
    });
}

fn request_screenshot(
    mut commands: Commands,
    status: Option<Res<VoxelRenderStatus>>,
    view: Res<CaptureView>,
    mut stage: ResMut<CaptureStage>,
    mut preparation: ResMut<Preparation>,
) {
    if *stage != CaptureStage::Ready || preparation.stopped() {
        return;
    }
    if let Some(status) = status {
        commands.insert_resource(ReadbackCheck::default());
        if let Some(report) = status.view(view.camera)
            && let Some(path) = report.active()
        {
            debug!("Capture path={path} frame={}", report.frame);
        }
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
    check: Option<ResMut<ReadbackCheck>>,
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
    if let Some(mut check) = check {
        if !check.verified {
            check
                .image
                .get_or_insert_with(|| std::mem::take(&mut event.image));
            return;
        }
        commands.remove_resource::<ReadbackCheck>();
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

    #[test]
    fn f12_and_headless_cameras_ignore_viewer_proximity_and_contour_routes() {
        use bevy_voxel_anim::{
            VoxelCameraFade, VoxelCameraFadeRange, VoxelRasterBudget, VoxelRasterCamera,
            VoxelStandardCamera,
        };

        for frozen_path in [
            Some(VoxelPath::VertexDirect),
            Some(VoxelPath::ComputeDirect),
            Some(VoxelPath::ComputeIndirect),
            None,
        ] {
            let mut app = App::new();
            if frozen_path.is_some() {
                let mut viewer = app.world_mut().spawn((
                    Camera3d::default(),
                    VoxelCameraFade,
                    VoxelCameraFadeRange::default(),
                ));
                if frozen_path == Some(VoxelPath::ComputeDirect) {
                    viewer.insert(VoxelRasterCamera);
                    app.insert_resource(VoxelRasterBudget(2 << 30));
                } else if frozen_path == Some(VoxelPath::ComputeIndirect) {
                    viewer.insert(VoxelStandardCamera);
                }
            }
            app.init_resource::<Preparation>()
                .init_resource::<Assets<Image>>()
                .insert_resource(PhotoDraws {
                    transform: Transform::default(),
                    projection: Projection::default(),
                    size: UVec2::splat(16),
                    msaa: Msaa::Sample4,
                    billboard: Entity::PLACEHOLDER,
                    frozen_path,
                    points: AssetId::default(),
                })
                .add_systems(Update, setup);
            app.update();
            let camera = app.world().resource::<CaptureView>().camera;
            app.update();
            assert_eq!(app.world().resource::<CaptureView>().camera, camera);
            assert!(app.world().get::<VoxelCameraFade>(camera).is_none());
            assert!(app.world().get::<VoxelCameraFadeRange>(camera).is_none());
            assert!(app.world().get::<VoxelRasterCamera>(camera).is_none());
            assert!(app.world().get::<VoxelStandardCamera>(camera).is_none());
        }
    }

    #[test]
    fn strict_capture_requires_the_requested_path_and_f12_can_change_submission() {
        use VoxelPath::{ComputeDirect, ComputeIndirect, VertexDirect};
        assert!(!matches_path(None, Some(ComputeDirect), ComputeIndirect));
        assert!(!matches_path(None, None, VertexDirect));
        assert!(matches_path(
            Some(ComputeIndirect),
            Some(ComputeDirect),
            ComputeIndirect
        ));
        assert!(!matches_path(
            Some(ComputeIndirect),
            Some(VertexDirect),
            ComputeIndirect
        ));
    }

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
                overlay: None,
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
                .to_string()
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
                .to_string()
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
