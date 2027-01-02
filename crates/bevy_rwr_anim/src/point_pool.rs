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
#[cfg(test)]
use bevy::{
    prelude::*,
    render::{render_asset::RenderAssets, renderer::RenderQueue, storage::GpuShaderBuffer},
};
pub(crate) use bevy_animated_pointclouds::pool::Lease;
#[cfg(test)]
pub(crate) use bevy_animated_pointclouds::pool::PageUploads;
#[cfg(test)]
pub(crate) use bevy_animated_pointclouds::pool::Pool;
#[cfg(test)]
use bevy_animated_pointclouds::pool::page_limit;
#[cfg(test)]
use bevy_rwr_assets::VoxelPoint;
/// Shared range of packed points.
pub type PointAllocation = Lease<VoxelPoint8>;
#[cfg(test)]
#[derive(Default, Deref, DerefMut)]
pub(crate) struct PointPool(Pool<VoxelPoint8>);
#[cfg(test)]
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
