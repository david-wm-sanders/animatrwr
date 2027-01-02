//! Immutable point ranges. Only consumers own the records and the page handle.
//! The allocator keeps weak references so eviction cannot invalidate a live draw.
#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
use super::AllocationError;
use super::point_buffer::VoxelPoint8;
#[cfg(test)]
use super::point_buffer::pack_allocation;
#[cfg(test)]
use bevy::render::storage::ShaderBuffer;
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderSystems,
        render_asset::{RenderAssets, prepare_assets},
        renderer::RenderQueue,
        storage::GpuShaderBuffer,
    },
};
use bevy_animated_pointclouds::CloudPages;
#[cfg(any(test, feature = "static-cloud"))]
pub(crate) use bevy_animated_pointclouds::pool::Pool;
#[cfg(test)]
use bevy_animated_pointclouds::pool::page_limit;
pub(crate) use bevy_animated_pointclouds::pool::{Lease, PageUploads};
#[cfg(test)]
use bevy_rwr_assets::VoxelPoint;
/// Shared range of packed points.
pub type PointAllocation = Lease<VoxelPoint8>;
#[cfg(test)]
#[derive(Default, Deref, DerefMut)]
pub(crate) struct PointPool(Pool<VoxelPoint8>);
pub(super) type Uploads = PageUploads<VoxelPoint8>;
#[cfg(test)]
impl PointPool {
    pub(super) fn allocate(
        &mut self,
        points: &[VoxelPoint],
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<PointAllocation, AllocationError> {
        self.insert(points.len(), buffers, || pack_allocation(points))
    }
}

fn extract(cache: Extract<Res<CloudPages<crate::RwrLayout>>>, mut uploads: ResMut<Uploads>) {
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
