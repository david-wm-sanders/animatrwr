//! Typed cloud resources shared by all providers in a Bevy app.
use bevy::prelude::*;
/// Install after Bevy's asset plugin. Layout providers can also install it
/// implicitly. The adapter supplies the draw systems during extraction.
pub struct AnimatedPointCloudPlugin;
impl Plugin for AnimatedPointCloudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Registry>()
            .configure_sets(PostUpdate, (CloudSet::Lease, CloudSet::Stage).chain());
        if app.world().contains_resource::<AssetServer>()
            && !app
                .world()
                .contains_resource::<Assets<bevy::render::storage::ShaderBuffer>>()
        {
            app.init_asset::<bevy::render::storage::ShaderBuffer>();
        }
    }
}
#[doc(hidden)]
pub mod pool;
pub use pool::AllocationError;
mod staging;
pub use staging::{CloudSet, PoseWriter};
#[doc(hidden)]
pub mod poses;
pub use poses::{CloudPose, ExternalPose, PoseError};
#[doc(hidden)]
pub mod draw;
pub use draw::{CloudOwner, PointEffect};
mod geometry;
pub use geometry::{CloudPages, PointCloud, PointCloud3d};
mod status;
pub mod strategy;
pub use status::*;
#[doc(hidden)]
pub mod limits;
pub use limits::VoxelStandardCamera;
mod view;
pub use view::*;
mod formats;
pub use formats::*;
pub mod registry;
pub use registry::{Error as LayoutError, Registry, Route};
/// One app-local registry. Repeating an identical provider is harmless.
pub trait CloudAppExt {
    fn try_register_cloud_layout<L: CloudLayout + TypePath>(
        &mut self,
    ) -> Result<&mut Self, LayoutError>;
}
impl CloudAppExt for App {
    fn try_register_cloud_layout<L: CloudLayout + TypePath>(
        &mut self,
    ) -> Result<&mut Self, LayoutError> {
        if !self.is_plugin_added::<AnimatedPointCloudPlugin>() {
            self.add_plugins(AnimatedPointCloudPlugin);
        }
        self.world_mut()
            .resource_mut::<Registry>()
            .register::<L>()?;
        if self.world().contains_resource::<AssetServer>() {
            if !self.world().contains_resource::<Assets<PointCloud<L>>>() {
                self.init_asset::<PointCloud<L>>();
            }
            if !self.world().contains_resource::<CloudPages<L>>() {
                self.init_resource::<CloudPages<L>>().add_systems(
                    PostUpdate,
                    geometry::prepare_handles::<L>.in_set(CloudSet::Lease),
                );
            }
            L::Pose::install(self);
        }
        Ok(self)
    }
}

/// Last prepared shared index allocation, independent of model cache eviction.
#[derive(Resource, Default, Clone, Copy)]
pub struct IndexUsage {
    pub capacity: usize,
    pub bytes: usize,
}
