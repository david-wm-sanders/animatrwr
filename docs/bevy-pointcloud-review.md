# Rendering ideas from bevy_pointcloud

**Source review** — [rlamarche/bevy_pointcloud at `15a7580`](https://github.com/rlamarche/bevy_pointcloud/tree/15a75807c78fe955e3cfa8370a212b342dc2eaf7) · [Bevy 0.20](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/Cargo.toml#L112-L130) · animatrwr baseline `e34784b`

The most useful findings for animatrwr are how the plugin batches point cloud chunks and where it schedules graphics work in Bevy. Its renderer draws repeated shapes called *splats* at point positions. The reviewed path uses vertex and fragment shaders. Our proposed compute rasteriser would determine sample ownership itself.

This review draws on source code and examples. We did not run the plugin or compare frame times. The experiments below are independent design options for our renderer. They introduce no dependency or change to the agreed work order.

## Batch across characters

The plugin [builds indexed arguments on the CPU](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/pipeline.rs#L570-L615), [groups them per view](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/render_phase/batching.rs#L69-L245) and [selects a direct or multi-draw command](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/draw.rs#L473-L525). The indirect path takes a CPU-supplied command count. That makes it particularly relevant to [Plan 00018, Stage 6D](../.agent/plans/archive/plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect).

The key difference is what an instance represents.

| Indexed draw field | Upstream chunk | Proposed animatrwr character |
| --- | --- | --- |
| Index count | Indices in one splat shape | Six per voxel |
| Instance count | Points in the chunk | Two layers, main and outline |
| First instance | First point in the allocated range | Twice the character slot |
| First index and base vertex | Offsets into shared mesh storage | Both zero with our shared index buffer |

Upstream includes the [parent cloud in its batch key](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/phase.rs#L129-L153). Using a character ID in our equivalent key would separate the very draws we want to combine. Our [billboard shader](../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) already recovers the character slot and layer from the instance index.

**Experiment** — Group consecutive draws that share the pipeline, index format and bound buffers. Preserve slot IDs even when culling leaves gaps. Compare against direct draws with the same compute-skinned centres. Check that two characters sharing a model can play different poses in one batch. Measure native and emulated multi-draw separately and retain a direct path for [less capable hardware](../.agent/plans/archive/plan_00018_voxel_rendering.md#hardware-coverage-and-fallback).

## Fit voxel composition into Bevy

The plugin [schedules an opaque chunk pass](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/mod.rs#L235-L241) between Bevy’s main opaque and transparent passes. It [loads the view’s depth attachment and respects the camera viewport](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/node.rs#L33-L83). Its [multipass system](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/multipass/mod.rs#L233-L252) also orders additional work within that interval.

That placement suits [Plan 00025, Stage 9](../.agent/plans/archive/plan_00025_compute_rasterisation.md#stage-9--integrate-with-bevy). Reading scene depth **inside compute** remains a separate question. Test whether the view exposes readable depth for each MSAA sample, whether a copy is needed and whether rejecting hidden samples pays for the extra work. Compare a doorway revealing a moving character with an unobstructed LAB BENCH grid.

## Explore coverage, contours and fades independently

| Upstream technique | Experiment for animatrwr | What to watch |
| --- | --- | --- |
| [Adaptive point sizing](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/pointcloud_functions.wesl#L144-L208) | Try a minimum projected width for distant characters before considering point thinning. | Check gaps, silhouette growth and shimmer during slow camera movement. |
| [Weighted splats](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/materials/simple/simple.wesl#L121-L143) | Try a softer edge on an isolated surface and compare with square billboards at 4× MSAA. | Keep edge coverage independent of character opacity. |
| [Eye-Dome Lighting](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/materials/simple/normalize.wesl#L57-L106) | Use nearby depth differences to reveal internal contours. Test silhouette expansion separately. | Depth shading alone cannot extend a silhouette beyond covered pixels. Compare wrists, hat brims and overlapping limbs with the [outline references](outline-baseline/README.md). |
| [Order-independent transparency example](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/examples/transparency.rs#L75-L111) | Resolve the frontmost surface of each fading character first, then blend overlapping characters. | The example disables MSAA. Verify [our overlap cases](../.agent/plans/archive/plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) and transparent captures separately. |

A useful early trial would generate contours from the existing billboard depth. Removing the outline instance would avoid 562,442 quads in the full vanilla grid. Compare the extra screen-space work and image quality before claiming a saving. The current renderer already submits both layers in one draw per character.

## Adapt spatial detail to moving skeletons

Upstream [prioritises octree nodes by projected size](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/visibility/check.rs#L360-L525), checks a [per-view point budget](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/visibility/budget.rs) and lets the shader [query visible detail through a texture](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/src/render/pointcloud_functions.wesl#L467-L520). The texture also supports its [WebGL 2 compatibility goals](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/book/src/intro/web.md).

Each animatrwr voxel follows one bone. For [Stage 7](../.agent/plans/archive/plan_00025_compute_rasterisation.md#stage-7--cull-and-cluster-points), start with existing [animated bounds](../crates/bevy_voxel_anim/src/bounds.rs). If a bone contains enough points to justify subdivision, build immutable clusters in bone space and transform their bounds with the pose. Include outline expansion and keep uncertain groups visible. Measure how many point transforms this avoids against the cost of testing the bounds.

For larger catalogues, the [streaming and memory controls](https://github.com/rlamarche/bevy_pointcloud/blob/15a75807c78fe955e3cfa8370a212b342dc2eaf7/book/src/user_guide/performance.md#levers) suggest a separate experiment. Limit GPU uploads per frame, prioritise the selected character and track time until the entire grid is ready. Keep reduced-detail and partially loaded scenes out of full-detail performance comparisons.
