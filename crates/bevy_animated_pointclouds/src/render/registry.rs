//! Keep shader modules alive for the layouts registered by this app.
use bevy::prelude::*;
#[cfg(test)]
pub(super) use bevy_animated_pointclouds::CloudLayout;
pub(super) use bevy_animated_pointclouds::{
    MatrixPose,
    registry::{Descriptor, LayoutId},
};
#[cfg(feature = "static-cloud")]
pub(super) use bevy_animated_pointclouds::{NoPose, StaticCloud};
pub(super) type Vanilla = bevy_animated_pointclouds::SkinnedVoxels<17>;
#[cfg(test)]
pub(super) type Extended = bevy_animated_pointclouds::SkinnedVoxels<32>;
#[derive(Resource, Deref, DerefMut, Default)]
pub(super) struct Registry {
    #[deref]
    layouts: bevy_animated_pointclouds::Registry,
    _libraries: Vec<Handle<Shader>>,
}
pub(super) fn shader_path(relative: &str) -> String {
    format!("embedded://bevy_animated_pointclouds/{relative}")
}
impl Registry {
    pub fn load(app: &App) -> Self {
        let layouts = app
            .world()
            .resource::<bevy_animated_pointclouds::Registry>()
            .clone();
        let server = app.world().resource::<AssetServer>();
        let libraries = layouts
            .entries()
            .filter(|e| e.supports(bevy_animated_pointclouds::Route::Raster))
            .flat_map(|e| [Some(e.project), Some(e.decoder), e.deformation])
            .flatten()
            .map(|path| server.load(shader_path(path)))
            .collect();
        Self {
            layouts,
            _libraries: libraries,
        }
    }
    #[cfg(test)]
    fn builtins() -> Self {
        let mut reg = Self::default();
        reg.register::<Vanilla>().unwrap();
        reg.register::<Extended>().unwrap();
        reg
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::{
        PointPool, Uploads,
        tests::{pending_ranges, point},
    };
    use bevy::asset::Assets;
    use bevy_animated_pointclouds::LayoutError as Error;

    #[test]
    fn two_layouts_share_one_upload_and_check_the_active_rig() {
        let registry = Registry::builtins();
        let small = registry.get::<Vanilla>().unwrap();
        let large = registry.get::<Extended>().unwrap();
        let mut pool = PointPool::default();
        let mut assets = Assets::default();
        let mut tip = point(1);
        tip.bone_index = 16;
        let range = pool.allocate(&[tip, point(0)], &mut assets).unwrap();
        let mut uploads = Uploads::default();
        uploads.collect(&pool);
        let compact = small
            .bind(
                &range,
                MatrixPose {
                    slot: 0,
                    active: 17,
                    bytes: 1088,
                },
            )
            .unwrap();
        let bind = |slot, active, bytes| {
            large.bind(
                &range,
                MatrixPose {
                    slot,
                    active,
                    bytes,
                },
            )
        };
        assert_ne!(compact, bind(1, 18, 4096).unwrap());
        assert_eq!(bind(1, 16, 4096), Err(Error::Binding));
        assert_eq!(bind(1, 33, 4096), Err(Error::Binding));
        assert_eq!(bind(2, 32, 4096), Err(Error::Binding));
        assert_eq!(bind(0, 32, 2049), Err(Error::Binding));
        uploads.collect(&pool);
        assert_eq!(assets.len(), 1);
        assert_eq!(pending_ranges(&uploads), &[range]);
    }
}
