//! Exercise the standalone plugin without a render sub-app or the RWR adapter.
use bevy::prelude::*;
use bevy_animated_pointclouds::{
    AnimatedPointCloudPlugin, CloudAppExt, Registry, SkinnedVoxels, VoxelRenderStatus,
};

#[test]
fn providers_share_the_registry_before_and_after_installation() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.try_register_cloud_layout::<SkinnedVoxels<17>>()
        .unwrap();
    app.add_plugins(AnimatedPointCloudPlugin);
    let count = app.world().resource::<Registry>().entries().count();
    app.try_register_cloud_layout::<SkinnedVoxels<32>>()
        .unwrap();
    app.finish();
    app.cleanup();
    app.update();
    assert_eq!(
        app.world().resource::<Registry>().entries().count(),
        count + 1
    );
    assert!(
        app.world()
            .resource::<VoxelRenderStatus>()
            .views()
            .is_empty()
    );
}
