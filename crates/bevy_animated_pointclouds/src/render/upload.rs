use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderSystems,
        render_asset::{RenderAssets, prepare_assets},
        renderer::RenderQueue,
        storage::GpuShaderBuffer,
    },
};
use bevy_animated_pointclouds::pool::PageUploads;
use bevy_animated_pointclouds::{CloudPages, VoxelPoint8};
pub(super) type Uploads = PageUploads<VoxelPoint8>;
fn extract(
    cache: Extract<Res<CloudPages<bevy_animated_pointclouds::SkinnedVoxels<17>>>>,
    mut uploads: ResMut<Uploads>,
) {
    uploads.collect(&cache.pool);
}

fn upload(
    mut uploads: ResMut<Uploads>,
    pages: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
) {
    uploads.write(&pages, &queue);
}

pub(super) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<Uploads>()
        .add_systems(ExtractSchedule, extract)
        // Raster admission checks every range immediately after QueueMeshes.
        // Write new slots after page growth but before that check, including
        // the first frame that switches from a single model to a full grid.
        .add_systems(
            Render,
            upload
                .in_set(RenderSystems::QueueMeshes)
                .after(prepare_assets::<GpuShaderBuffer>),
        );
}
