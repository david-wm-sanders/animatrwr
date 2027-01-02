# animatrwr — Workspace architecture

The application chooses **what to show and when**. The animation plugin turns a model, an animation set and playback state into a posed character. That separation lets the interactive viewer, LAB BENCH and headless exports use the same renderer.

## Where a request goes

[The entry point](../src/main.rs) selects a path after parsing the command line.

| Path | Responsibility |
| --- | --- |
| [Package commands](../src/packages.rs) | List packages or check compatibility without starting a renderer. |
| [Viewer and LAB BENCH](../src/plugins/viewer/) | Manage selection, input, cameras and UI for one character or a grid. Timed runs drive the grid through a repeatable workload. |
| [Photographrwr](../src/plugins/photographrwr/) | Sample requested poses at explicit times and render to an offscreen image. F12 shares the capture and PNG code, taking its pose and camera from the live viewer. |

The interactive viewer can fall back to an embedded character when automatic discovery fails. Explicit package requests, timed benchmarks and headless exports report discovery failures so the user knows which content was tested.

## From packages to characters

1. **Find the files.** [rwr_catalog](../crates/rwr_catalog/src/lib.rs) resolves a model package and its animation library across game, Workshop and custom roots. Standalone discovery works without Bevy. Its optional `bevy` integration registers asset sources before Bevy creates the asset server.
2. **Read the data.** [rwr_data](../crates/rwr_data/src/lib.rs) parses XML and validates references independently of renderer limits. Use it when the original records matter.
3. **Prepare assets.** [bevy_rwr_assets](../crates/bevy_rwr_assets/src/lib.rs) converts the data into typed models, skeletons and clips for Bevy. This is where renderable point bindings and skeleton limits enter the picture.
4. **Play animations.** [bevy_voxel_anim](../crates/bevy_voxel_anim/src/lib.rs) accepts asset handles, prepares characters when assets are ready and evaluates their poses.
5. **Draw clouds.** [bevy_animated_pointclouds](../crates/bevy_animated_pointclouds/src/render/mod.rs) owns GPU scheduling and shaders. A standalone host can supply its own assets, camera and controls without installing the viewer or discovering RWR.

### Why hollowing stays offline

The viewer and LAB BENCH [cache every bound point](../crates/bevy_voxel_anim/src/cache.rs) supplied by the loader. This keeps one geometry entry per model and preserves detail at the cost of storing interior points. Authors can use [hollowrwr](../tools/hollowrwr/README.md) to optimise a separate copy and keep the original for editing.

In the [original visual comparison](../.agent/plans/archive/plan_00003_gpu_point_cloud_optimisation.md#phase-2--hollow-cached-gpu-geometry), removing points covered on six faces changed six of eight views. Requiring all 26 neighbours matched those captures but removed only 1.48% of bound points in that catalogue. Revisit [runtime hollowing](../.agent/plans/archive/plan_00018_voxel_rendering.md#pre-stage-6--retire-runtime-hollowing) if a filter preserves the reference images and produces a repeatable frame-time saving on the same workload.

## Error handling

Prefer the workspace’s `thiserror` dependency for typed errors in the libraries and `animatrwr`. Propagate an existing error with `?` when it already explains the failure. Derive `thiserror::Error` for a new type when callers need to distinguish failures or the current layer can add useful context.

- Use `#[from]` for an unambiguous conversion. Use `#[source]` when adding fields. For example, [`VoxelModelError`](../crates/bevy_rwr_assets/src/model.rs) converts document errors directly and pairs a coordinate error with the original voxel index.
- Keep paths, keys and counts as data. Match variants for recovery and format once for presentation. Keep library diagnostics in English and translate in the viewer. Only [hollowrwr](../tools/hollowrwr/src/main.rs) uses `anyhow` for command-line context.
- Test the variant, its fields and the underlying cause through `Error::source()`. Check that the final diagnostic reports each detail once. See [matching and reporting examples](workspace-migration.md#migrate-to-typed-errors).

See [plugin setup](../README.md#plugin-setup) for a working example, [workspace migration](workspace-migration.md) for crate APIs, [viewer development](viewer-development.md) for controls and localisation, and [render architecture](../crates/bevy_voxel_anim/docs/render-architecture.md) for the path from pose to pixels.
