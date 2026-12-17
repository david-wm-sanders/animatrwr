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
2. **Read the data.** [rwr_data](../crates/rwr_data/src/lib.rs) parses XML and validates references independently of renderer limits. Use it when the original records matter. [hollowrwr](../tools/hollowrwr/) can optimise a separate copy offline, leaving the viewer and source model unchanged.
3. **Prepare assets.** [bevy_rwr_assets](../crates/bevy_rwr_assets/src/lib.rs) converts the data into typed models, skeletons and clips for Bevy. This is where renderable point bindings and skeleton limits enter the picture.
4. **Play and draw.** [bevy_voxel_anim](../crates/bevy_voxel_anim/src/lib.rs) accepts asset handles, prepares characters when assets are ready and evaluates their poses. A standalone host can supply its own assets, camera and controls without installing the viewer or discovering RWR.

See [plugin setup](../README.md#plugin-setup) for a working example, [workspace migration](workspace-migration.md) for crate APIs, [viewer development](viewer-development.md) for controls and localisation, and [render architecture](../crates/bevy_voxel_anim/docs/render-architecture.md) for the path from pose to pixels.
