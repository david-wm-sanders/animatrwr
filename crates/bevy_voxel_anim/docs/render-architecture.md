# bevy_voxel_anim — Render architecture

[`VoxelAnimPlugin`](../src/lib.rs) installs playback and rendering together. A windowless PNG export still uses this plugin and a render device. For CPU tools, the [standalone example](../examples/playback.rs) installs `VoxelPlaybackPlugin` with `MinimalPlugins` and `AssetPlugin`. It stops at the evaluated skeleton on the root. The render child, buffers and bounds below belong to the full plugin.

Each voxel is a coloured point attached to a bone. Skinning moves the point's centre with the limb. The camera supplies the right and up axes of the square drawn around that centre. This lets the limb rotate while each square continues to face the camera.

## What is shared?

| Scope | Data |
| --- | --- |
| Model | The [geometry cache](../src/cache.rs) holds immutable packed points in a [pooled buffer](../src/point_pool.rs) and bind-pose bounds for each bone. Characters using the same model reuse both. |
| Character | The root owns playback and the evaluated skeleton. Its render child selects a [pose row](../src/poses.rs). A separate [character row](../src/render/characters.rs) records the world transform, appearance and where to find the pose and points. |
| Render device | One [shared index buffer](../src/render/shared_index_buffer.rs) supplies the repeating quad pattern. Each draw uses the prefix needed for its point count. |

Two characters can share a model and play different clips at different times. Sharing a buffer saves allocations while separate rows keep their poses independent.

## Character preparation failures

Keep pending assets eligible for another update. Report terminal failures through `VoxelSpawnFailed.reason` on the root. Follow the [typed error conventions](../../../docs/architecture.md#error-handling) when extending [`VoxelSpawnError`](../src/error.rs). For example, `#[from]` preserves `AllocationError` so a host can distinguish a full pose table from a model too large for a point page.

## From pose to pixels

1. In the main world, [animation](../src/animation.rs) samples and blends particle positions on the CPU, then derives bone matrices. [Bounds](../src/bounds.rs) follow the posed bones and include the billboard extent so Bevy can cull the character per camera.
2. The [renderer](../src/render.rs) registers the render systems. [Extraction](../src/render/extract.rs) validates each character's buffers and pose slot, keeps its row across views and passes visible draws to the render world.
3. The [queue](../src/render/queue.rs) adds visible characters to each camera's opaque 3D phase. The [pipeline](../src/render/pipeline.rs) specialises for that view's bindings, target format and sample count.
4. The [draw command](../src/render/draw.rs) uses two instances per character for the surface and its wider, depth-biased outline. The [billboard shader](../src/skinned_billboard.wesl) derives the point and corner from the vertex index and the character and layer from the instance index. It transforms the posed centre into world space before expanding the square. Both layers write scene depth in the main pass.

## Shared shader code

The [asset point](../../bevy_rwr_assets/src/lib.rs) stays editable as `VoxelPoint`. [Packing](../src/point_buffer.rs) produces `VoxelPoint8`, named for its eight-byte stride. [The shader record](../src/shaders/formats/voxel8.wesl) holds position and bone in the first word and linear RGBA in the second. The [skinning kernel](../src/skin_centres.wesl) needs only the first word. In a masked job, `PoseSlot` selects bone matrices and `CharacterSlot` selects a visibility bit.

Import shared functions by package path, for example `import bevy_voxel_anim::shaders::animation::skinning::skin_position;`. Keep [skinning](../src/shaders/animation/skinning.wesl) and [colour](../src/shaders/common/colour.wesl) independent of bindings. Each entry point owns its resource groups, buffer offsets and job layout.

When adding a variant, register new libraries with `load_shader_library!` in [render setup](../src/render.rs) for every path that imports them. Embed them for asset-only hosts too. Use `@if` for layout or pipeline differences, set the matching Rust shader definition and validate both configurations. Mirror imports in the [manual shader cache](../src/render/skinning/dispatch/tests.rs) and [standalone resolver](../src/render/skinning/dispatch/tests/standalone.rs) when testing those paths.

## Surface opacity contract

**Resolve self-occlusion independently for each translucent cloud instance at each camera sample.** Preserve each contributing cloud’s nearest surface, including outline-only coverage. Apply opacity once to that winner, then composite the winners in depth order over the opaque scene before MSAA resolve. Two characters sharing the same model still have independent surfaces.

An opaque wall can hide both ghosts. A fading ghost must leave the ghost behind it visible through the fade while hiding its own interior. At full sample coverage, two 50% opaque ghosts over a wall contribute 50% front, 25% rear and 25% wall in linear colour. Exclude fading clouds from opaque depth and High’s shared occluder pass.

**Long-term requirement.** Ordinary alpha transparency must have no fixed maximum layer count per sample. Interleave one winner per cloud with every contributing transparent mesh fragment in stable depth order. A small local sort may handle common cases if deeper stacks have a complete, exact path. If the view exhausts its resources, retry or report failure before presenting a partial result. [Plan 37](../../../.agent/plans/archive/plan_00037_unified_transparency.md#deep-mesh-stacks) investigates how to meet this requirement within a finite memory budget.

The [current implementation](../src/render/surface.rs) supports one fading character per full-viewport 4× MSAA camera on compute/direct. Insert `VoxelSurfaceOpacity::uniform(character, 0.5)` on the camera using the character root entity. For a bottom-up reveal, set its `fade` to `SurfaceFade::Sweep` and drive progress from the host. The [composite](../src/surface_composite.wesl) reads the winning point's posed local height for both fill and outline. Removing the component restores ordinary opaque drawing. Unsupported or pending views remain opaque.

Multiple overlapping fades and High integration remain [planned work](../../../.agent/plans/plan_00018_voxel_rendering.md#architecture-review). [Surface storage](../../../.agent/plans/archive/plan_00035_surface_storage.md) can be shared wherever independent winners are preserved.

## Where skinning runs

Since 0.5.0 all four paths compile together. Remove `experimental-compute-skinning` and `experimental-multi-draw` from manifests and build commands. Keep explicit startup preferences. Hosts matching `VoxelRenderIssue` can drop the old `NotCompiled` arm.

By default the vertex shader applies the bone matrix to each point. This path skips compute pipelines, posed centre buffers and indirect setup. Compute paths [precompute posed centres](../src/render/skinning.rs) for reuse across corners, layers and cameras. This trades extra buffer space for fewer repeated transforms. Both use the same CPU pose.

`ComputeDirect` draws each character separately. `ComputeIndirect` [groups consecutive compatible draws](../src/render/indirect.rs) per camera and supplies the command count on the CPU. The driver may emulate multi-draw. Only this path installs CPU grouping, and its optional `VoxelVisibilityProbe` measures visibility without changing the submitted draws.

`VoxelRenderPreferences::compacted()` adds [per-voxel visibility](../src/render/indirect/hybrid.rs) to CPU-counted indirect runs. Compute writes a point remap and updates each draw’s index count. A point survives if either billboard layer could contribute. Layers larger than 16 px in either dimension keep their point without walking its pixels. Both layers draw from the same remap.

The host selects the adapter. Compaction supports Vulkan and DX12 with standard 4× MSAA sample locations. The interactive request permits ordinary draws while pipelines prepare or the view is ineligible. It installs [live diagnostics](../src/render/diagnostics/live.rs), initially off. For strict comparisons, use `VoxelRenderPreferences::compacted_with_fallback(VoxelFallback::RequireRequested)` and check both `matches_request()` and `compacted == indirect` on each view report. A compute-indirect draw alone does not prove compaction. Only the [offline research tools](../../../tools/voxel-visibility/README.md) need `visibility-probe`.

The opt-in `VoxelRenderPreferences::gpu_indirect` experiment reserves centres for every eligible character. A [visibility pass](../src/render/visibility.rs) combines per-camera masks so skinning can skip hidden characters. Direct cameras such as F12 also contribute their CPU-visible slots to this union.

Each frame the CPU refreshes bounds, resolves character slots and checks draw order. Unchanged inputs can reuse the previous masks and compacted commands. When work is needed, each input buffer receives at most one write spanning its changed rows. A camera move can therefore reuse the bounds buffer while updating the frustum planes and ordered draw list.

GPU-built draws share [one command encoder](../src/render/compute.rs) across visibility, optional skinning and command compaction. At graph startup the plugin queues that encoder in Bevy’s `PendingCommandBuffers` before the camera driver records any dependent draws, even when compaction has no groups. Bevy submits the encoders in insertion order. Direct and CPU-built indirect paths keep their immediate compute submission.

On hardware with native indirect count support, the CPU supplies candidates in opaque phase order. A [compute shader](../src/voxel_commands.wesl) compacts them against each camera's mask, preserving order within each compatible run. [Submission](../src/render/indirect/gpu.rs) issues one counted multi-draw per run, even when its GPU count is zero. `GpuIndirect` reports the actual API calls and the CPU reference member total. Reading back the GPU count is a separate diagnostic.

On the GPU-indirect path, three independent checks decide whether to record work. Visibility compares bounds, ordered camera planes, eligibility and direct-view requirements. Skinning also checks pose writes, buffer and slot ownership, and point allocations. Compaction checks the mask revision and the exact ordered runs and members. Each pass verifies its kernel and output buffers. A stationary paused grid can skip all three while still gathering current draw bindings and issuing the draws.

Set [preferences](../src/strategy.rs) before adding the plugin. For compute with direct draws, substitute `VoxelPath::ComputeDirect`.

```rust
use bevy_voxel_anim::{VoxelAnimPlugin, VoxelFallback, VoxelPath, VoxelRenderPreferences};

app.insert_resource(VoxelRenderPreferences::new(
    VoxelPath::ComputeIndirect,
    VoxelFallback::Allow,
))
.add_plugins(VoxelAnimPlugin);
```

With fallback allowed, a camera with `NoIndirectDrawing` can still use compute/direct. Missing compute support selects vertex/direct where available. Strict hosts use `VoxelFallback::RequireRequested`, enforce a readiness deadline and check [VoxelRenderStatus](../src/render/status.rs) for the previous frame's camera, device generation and submitted draws. An empty, partial or mixed view cannot confirm a path.

### Experimental Standard camera

Enable the crate's `compute-rasterisation` feature to try Standard contours on opaque characters. Install `VoxelAnimPlugin` as usual. The host chooses an aggregate allowance in bytes and marks each participating camera.

```rust
use bevy::camera::Hdr;
use bevy::render::render_resource::TextureUsages;
use bevy_voxel_anim::{VoxelRasterBudget, VoxelRasterCamera};

app.insert_resource(VoxelRasterBudget(allowance_bytes));
// In a startup system, on a perspective camera with its own transform
commands.spawn((
    Camera3d {
        depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING).into(),
        ..default()
    },
    Hdr, Msaa::Sample4, VoxelRasterCamera, camera_transform,
));
```

[Camera admission](../src/render/raster.rs) checks device support, target format, input pages and the [storage estimate](../src/render/raster/layout.rs) before queueing geometry. Only an admitted view skips billboard submission. Its compute passes sample opaque depth and write Standard colour and depth per sample before transmission and transparency. All CPU-visible members must share a point page and a pose page. They keep individual transforms, pose slots and contour styles. The view batches their projection ranges into one opaque depth competition. Sorting by main entity before assigning point ranks makes equal-depth ties independent of visibility iteration order. The contour uses the winning neighbour’s width and ink.

A missing allowance, pending pipeline, unsupported member or active surface fade leaves the **entire view** with the ordinary renderer. Independent translucent surfaces still need their own winners. In animatrwr, the root feature opts interactive Medium direct views into this experiment with a 2 GiB allowance. Timed benchmarks and capture cameras keep their established routes.

Check `VoxelRenderStatus::raster(camera)` for the previous frame. A strict host checks the frame and generation, then requires `matches_request()`. This confirms a recorded composite covering the full nonempty membership with no billboard submissions. The ordinary `view(camera)` report counts only billboard work. Keep an application deadline for warm-up. The allowance covers estimated view allocations and shared inputs, with extra space for replacement. Leave separate headroom for the rest of the scene and driver.

The opt-in [visibility probe](../../../tools/voxel-visibility/README.md) compares hardware and compute sample ownership. Only the research example requests synchronous readback.

See the [plugin entry point](../src/lib.rs) for resource setup, the [main-world schedule](../src/schedule.rs) for system ordering and the [workspace overview](../../../docs/architecture.md) for how the viewer and exporter use the plugin.
