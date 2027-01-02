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

#[test]
fn finish_freezes_the_layout_snapshot() {
    use bevy_animated_pointclouds::{CloudPages, LayoutError};
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        AnimatedPointCloudPlugin,
    ));
    app.finish();
    let snapshot = app.world().resource::<Registry>().clone();
    app.try_register_cloud_layout::<SkinnedVoxels<17>>()
        .unwrap();
    assert!(matches!(
        app.try_register_cloud_layout::<SkinnedVoxels<32>>(),
        Err(LayoutError::Finished)
    ));
    assert!(snapshot.get::<SkinnedVoxels<32>>().is_none());
    assert!(
        app.world()
            .resource::<Registry>()
            .get::<SkinnedVoxels<32>>()
            .is_none()
    );
    assert!(
        !app.world()
            .contains_resource::<CloudPages<SkinnedVoxels<32>>>()
    );
}

#[test]
fn extended_points_preserve_signed_coordinates_and_require_raster() {
    use bevy_animated_pointclouds::{LayoutError, PointCloud, PointFormat, Route, VoxelPoint8};
    let point = VoxelPoint8::try_new([-256, 0, 255], 31, [17, 32, 45, 255]).unwrap();
    assert_eq!(point.metadata(), (Vec3::new(-256., 0., 255.), true, 32));
    assert_eq!(point.packed_color.to_le_bytes(), [17, 32, 45, 255]);
    assert!(VoxelPoint8::try_new([-257, 0, 0], 0, [255; 4]).is_none());
    assert!(VoxelPoint8::try_new([0, 256, 0], 0, [255; 4]).is_none());
    assert!(VoxelPoint8::try_new([0; 3], 32, [255; 4]).is_none());
    assert!(PointCloud::<SkinnedVoxels<17>>::try_new(Box::new([point])).is_err());
    assert!(PointCloud::<SkinnedVoxels<32>>::try_new(Box::new([point])).is_ok());
    let mut layouts = Registry::default();
    layouts.register::<SkinnedVoxels<32>>().unwrap();
    for route in [Route::Vertex, Route::Compute] {
        assert!(matches!(
            layouts.for_route::<SkinnedVoxels<32>>(route),
            Err(LayoutError::UnsupportedRoute)
        ));
    }
    assert!(
        layouts
            .for_route::<SkinnedVoxels<32>>(Route::Raster)
            .is_ok()
    );
}
