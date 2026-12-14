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
        view::RetainedViewEntity,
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
struct CaptureView {
    camera: Entity,
    target: AssetId<Image>,
}

#[derive(Resource, Default, PartialEq)]
pub(super) enum CaptureStage {
    #[default]
    WaitingForGpu,
    Rendering,
    Ready,
}

impl CaptureStage {
    fn observe_frame(&mut self, ready: bool) {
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
    let ready = images.get(view.target).is_some()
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
    let target_id = target.id();
    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(target.into()),
            CAPTURE_LAYER,
            Msaa::Sample4,
            initial_orbit_transform(),
        ))
        .id();
    commands.insert_resource(CaptureView {
        camera,
        target: target_id,
    });
    commands.init_resource::<CaptureStage>();
    preparation.advance("waiting for the offscreen target, voxel geometry and render pipelines");
}

#[cfg(test)]
mod tests {
    use super::CaptureStage;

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
