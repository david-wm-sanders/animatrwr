# bevy_animated_pointclouds

A private Bevy renderer for typed static and animated point clouds. The host supplies poses and cameras. For Running With Rifles playback, start with [bevy_rwr_anim](../bevy_rwr_anim/src/lib.rs), which installs this renderer.

## Getting started

The [crate example](src/lib.rs) registers a layout and spawns one point. The [animated example](examples/animated_cloud.rs) renders a robot, moves joint 31 and checks that restoring the pose restores the image. Its [host](examples/common/mod.rs) shows the full offscreen setup, including device preferences, camera flags, readiness and readback.

1. After Bevy’s default plugins, install `AnimatedPointCloudPlugin` once. Register additional layouts with `CloudAppExt::try_register_cloud_layout` before app finish. Identical registrations are safe. Check `Registry::for_route` for layout compatibility.
2. Create a `PointCloud<L>` asset and spawn `PointCloud3d(handle)`. Clone the handle to share geometry. Give each animated instance its own `CloudPose<N>`. The active matrix count must cover every referenced joint. Packed points use coordinates −256 through 255 and joint indices 0 through 31.
3. Inspect `VoxelRenderStatus` for the camera. Registration alone cannot guarantee device support, resource residency or a compiled pipeline. For strict exports require the requested path and expected count before capture.

| Input | Supported use | Example |
| --- | --- | --- |
| `StaticCloud` | Opaque 16-byte position and colour records, no pose. Enable `static-cloud` and add `StaticCloudPlugin`. Low through Ultra. | [Torus](examples/static_cloud.rs) |
| `SkinnedVoxels<32>` | Eight-byte points and 32-matrix rows. Use the Ultra raster camera. Supply opaque source records even when applying a camera fade. | [Robot](examples/common/robot.rs) |
| Static plus animated | One renderer, shared geometry and independent poses. The mixed host installs the OIT plugin and enables it on the camera. | [Crossing](examples/mixed_clouds.rs) |
| `SkinnedVoxels<17>` | Registered by default. The RWR adapter publishes the draws and manages pose slots. A bare 17-matrix asset does not install that adapter. | [RWR integration](../bevy_rwr_anim/src/lib.rs) |

## How a frame reaches the camera

[Geometry](src/geometry.rs) resolves immutable asset revisions to pooled records. A lease keeps its original records alive through replacement. In `PostUpdate`, [pose staging](src/staging.rs) leases slots before writing rows. [Publication](src/render/submission.rs) runs before visibility. Missing or detached geometry withdraws its published draw. `ExternalPose` and `PoseWriter` support bulk staging, but the standalone 32-matrix extractor still requires the pose component.

[Render setup](src/render/mod.rs) shares point pages and index storage. Low skins in the vertex shader. Medium and High compute centres for billboards. High can compact visible points and use Standard contours. Ultra projects into tiled candidates and reserves scratch per view. A second camera can increase scratch while sharing geometry. See the [rendering contracts](../bevy_rwr_anim/docs/render-architecture.md) for depth, contours and fades.

- The example Ultra camera uses HDR, sampleable depth and 4× MSAA. Regional shading needs eight storage buffers per shader stage for fixed allocation and nine for adaptive recovery. Check [device admission](src/render/raster.rs) and [binding layouts](src/render/raster/pipelines.rs) before changing either. A 32-matrix row cannot fall back to a 17-matrix billboard draw.
- Each fading cloud contributes its own surface winner. [Overlap resolution](src/render/raster/fades.rs) uses `bevy_msaa_oit` even without glass. Scene participation is opt-in. Opaque and solo views can omit the scene plugin. General transparent materials and translucent static clouds remain outside the tested contract.
- [Shader embedding](src/shader_assets.rs) supplies the renderer namespace. The [registry](src/registry.rs) checks decoder, record stride, pose and shader against built-in combinations. `decoder-probe` exercises an isolated dispatch. It cannot register arbitrary WESL for a live camera.
