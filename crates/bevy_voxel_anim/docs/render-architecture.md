# bevy_voxel_anim — Render architecture

[`VoxelAnimPlugin`](../src/lib.rs) installs RWR playback and reuses one [AnimatedPointCloudPlugin](../../bevy_animated_pointclouds/src/render/mod.rs) per app. The renderer owns GPU scheduling, [embedded shaders](../../bevy_animated_pointclouds/src/shader_assets.rs) and status. Register layouts before the app finishes building so the render world receives the complete registry. A windowless PNG export still uses this plugin and a render device. For CPU tools, the [standalone example](../examples/playback.rs) installs `VoxelPlaybackPlugin` with `MinimalPlugins` and `AssetPlugin`. It stops at the evaluated skeleton on the root. The render child, buffers and bounds below belong to the full plugin.

Each voxel is a coloured point attached to a bone. Skinning moves the point's centre with the limb. The camera supplies the right and up axes of the square drawn around that centre. This lets the limb rotate while each square continues to face the camera.

## What is shared?

| Scope | Data |
| --- | --- |
| Model | The [geometry cache](../src/cache.rs) holds immutable packed points in a [pooled buffer](../../bevy_animated_pointclouds/src/pool.rs) and bind-pose bounds for each bone. Characters using the same model reuse both. |
| Character | The root owns playback and the evaluated skeleton. Its render child selects a [pose row](../src/poses.rs). A separate [cloud instance row](../../bevy_animated_pointclouds/src/render/instances.rs) records the world transform, appearance and where to find the pose and points. |
| Render device | Billboard draws use one [shared index buffer](../../bevy_animated_pointclouds/src/render/shared_index_buffer.rs) for the repeating quad pattern. Each draw uses the prefix needed for its point count. |

Two characters can share a model and play different clips at different times. Sharing a buffer saves allocations while separate rows keep their poses independent.

### Which slot identifies a cloud?

The [instance table](../../bevy_animated_pointclouds/src/render/instances.rs) maps a render entity to a recyclable row shared across views. Its 64-byte `GpuCloudInstance` holds the transform, appearance, point offset and pose slot. Classic uses hardware instance indices `2s` and `2s + 1` for row `s`. Masked skinning reads visibility by `CloudInstanceSlot`. The separate `PoseSlot` comes from the render child's `MeshTag` and addresses matrices within its bound pose page. A frozen capture can use slot zero on its own page.

Ultra reads the extracted record and builds [per-view draws](../../bevy_animated_pointclouds/src/render/raster/pass.rs). It sorts by main-world entity before assigning ranks. Neither a camera-local draw index nor a recycled storage slot provides persistent owner identity.

## Why pose evaluation stays serial

Both plugins [evaluate players serially](../src/animation.rs) in `VoxelAnimSet::Animate`. The [parallel evaluator](../src/animation/parallel.rs) is test-only. In the [274-character LAB BENCH comparison](../../../.agent/plans/archive/plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation), sharing work across threads gave no full-frame benefit during playback or pause.

Serial evaluation may cost more for larger crowds. Parallel workers improved frame times in [standalone trials](../../../.agent/plans/archive/plan_00018_voxel_rendering.md#playback-and-renderer-results) at 500–5,000 actors, but that workload included extra matrix conversions. The [deferred crossover study](../../../.agent/plans/plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) proposes testing 512 actors among other counts. Switch only if matched ECS frames show repeatable gains beyond run-to-run variation while preserving pose results, completion order and tail latency.

## Character preparation failures

Keep pending assets eligible for another update. Report terminal failures through `VoxelSpawnFailed.reason` on the root. Follow the [typed error conventions](../../../docs/architecture.md#error-handling) when extending [`VoxelSpawnError`](../src/error.rs). For example, `#[from]` preserves `AllocationError` so a host can distinguish a full pose table from a model too large for a point page.

## From pose to pixels

1. In the main world, [animation](../src/animation.rs) samples and blends particle positions on the CPU, then derives bone matrices. [Bounds](../src/bounds.rs) follow the posed bones and include the billboard extent so Bevy can cull the character per camera.
2. The [renderer](../../bevy_animated_pointclouds/src/render/mod.rs) registers the render systems. [Extraction](../../bevy_animated_pointclouds/src/render/extract.rs) validates each character's buffers and pose slot, keeps its row across views and passes visible draws to the render world.
3. Ultra selects a route before queuing billboards. High waits until it has the indirect draw list and a complete hardware filter. **Compute skinning** calculates point centres. **Compute rasterisation** also determines which point covers each camera sample. A camera can use compute skinning and still draw indexed quads.

```mermaid
flowchart TD
    V[Visible characters and shared GPU pages] --> A{Compute camera requested and eligible?}
    A -->|No| B[Queue indexed billboards]
    B --> H{Hardware Standard ready?}
    H -->|No| O[Bevy opaque pass with Classic billboards]
    H -->|Yes| M[Skip Classic draws and finish other opaque geometry]
    M --> S[Draw main squares into private MSAA attachments]
    A -->|Yes| C[Finish opaque geometry without voxel draws]
    C --> R[Compute voxel surfaces]
    S --> F[Standard contours]
    R --> F
    F --> P[Present colour and depth per sample]
    P --> T[Transmission and transparency]
    O --> T
```

### Billboard route

The [queue](../../bevy_animated_pointclouds/src/render/queue.rs) adds visible characters to each camera's opaque 3D phase. The [pipeline](../../bevy_animated_pointclouds/src/render/pipeline.rs) specialises for the view's bindings, target format and sample count. The Classic [draw command](../../bevy_animated_pointclouds/src/render/draw.rs) uses two instances per character for the surface and its wider, depth-biased outline. The [billboard shader](../../bevy_animated_pointclouds/src/skinned_billboard.wesl) reads the point and corner from the vertex index and the character and layer from the instance index. Both layers write scene depth. See [where skinning runs](#where-skinning-runs) for the direct and indirect options.

## High with hardware coverage

With compacted indirect submission the host can mark its primary camera with `VoxelStandardCamera`. The [hardware pass](../../bevy_animated_pointclouds/src/render/indirect/standard.rs) submits the even instance of each character. The remap tests the body footprint with the 16 px retention rule. Standard generates contours later, so they cannot hide body samples during visibility testing. Hardware writes a 4× MSAA point ID, colour and reverse-Z depth. Each nonzero ID holds a one-based cloud instance slot and the original local point index in two 16-bit fields. Admission checks both ranges before drawing.

The [filter](../../bevy_animated_pointclouds/src/render/indirect/standard/filter.rs) reads each sample against Bevy scene depth and runs the [same contours](../../bevy_animated_pointclouds/src/shaders/raster/contours.wesl) as Ultra. The opaque batch covers the full viewport. Private fades use the same [padded contour bounds](../../bevy_animated_pointclouds/src/render/standard.rs) as Ultra. [Presentation](../../bevy_animated_pointclouds/src/render/standard.rs) writes colour and depth before transmissive geometry. This path requires neither subgroups nor 64-bit atomics.

High and Ultra schedule each 16×16 block’s four Standard contour sample groups next to one another along X for dense views, private fades and captures. If the dispatch would exceed the device’s X limit, the [shared helper](../../bevy_animated_pointclouds/src/render/standard.rs) uses four Z planes instead. Both orders read and write the same sample locations.

High and Ultra default to a quarter of the projected voxel width for Standard exteriors, clamped to 1–4 px. The fractional outer band uses a fixed mask across the four MSAA samples. At 1.25 px with opaque ink and full source coverage, one sample in the second band takes the outline colour and depth. The other three retain the surface behind it. Character fading applies separately during presentation. Interior creases soften as voxels shrink from 4 px to 1 px, reaching 40% of normal contrast.

For [selection glows](../../bevy_animated_pointclouds/src/render/glow.rs), the opaque contour pass tags each winning sample with its selected actor, if any. The tag occupies the two unused high bits of the normalised depth word. [Presentation](../../bevy_animated_pointclouds/src/shaders/raster/camera.wesl) masks them out before writing depth. The [halo pass](../../bevy_animated_pointclouds/src/shaders/raster/selection.wesl) can then cover a farther character without tinting its own body or outline. Bevy’s opaque depth still blocks the halo per sample.

When both glows pass depth at the same sample, **wide C2** uses the nearer actor’s soft silhouette to suppress the rear glow, then favours the nearer colour as the depth gap increases. The second draw emits the combined colour once. Only pairs need the extra half-resolution mask page and read-only scene depth binding. A single selection uses two pages for distance and blur.

High and Ultra choose up to two selected roots per view, including partially faded characters. Its private surface supplies its own silhouette without sharing opaque draw indices. For a mixed pair, save the opaque halo and its sample ownership mask before High reuses the attachments. Draw the glows together after private contour generation and before the private surface blends. This scales the fading character’s premultiplied glow with its opacity and lets its body attenuate the glow behind it once. A fully hidden character occupies no selection slot.

High and Ultra share [`ViewColour`](../../bevy_animated_pointclouds/src/render/standard.rs) to resolve 4× MSAA once at the end of voxel composition for each camera. Intermediate passes store the multisample colour. A private fade resolves last when present. Otherwise the prepared glow resolves, or Standard resolves directly if the glow is absent or still preparing. Keep any reader of single-sample colour after that final writer, including on capture cameras.

Hosts can insert [`VoxelOutlineSettings`](../src/appearance.rs) to style live characters. Thickness scales Classic’s extra offset and Standard’s projected width before applying the Standard pixel limits. Bounds, extraction and snapshots use the same effective Classic dimensions. A character’s non-black tint and alpha take precedence over the default ink colour. Standard and Enhanced use this tint only for the silhouette. Their interior creases blend towards `INTERIOR_CONTOUR_COLOUR` (linear black) in the [shared shader](../../bevy_animated_pointclouds/src/shaders/raster/contours.wesl). Hiding ink suppresses both without switching pipelines.

Check `VoxelRenderStatus::standard(camera)` for completed presentation and the view report for compacted versus unfiltered draws. A pending remap can submit all main points with Standard. A pending filter, unsupported view or oversized binding leaves the whole camera on Classic. Timed High sampling requires complete compaction and Standard.

### Transparent photographs

The CLI prefers High when graphics are automatic. It checks the target and subject before capture. If Standard is unsupported, it reports the reason and pins the direct capture to vertex skinning with Classic ink. A catalogue may replace the camera between subjects. A sequence holds the selected route through its last frame. Explicit profiles remain strict.

[F12](../../../src/plugins/viewer/photo.rs) freezes the evaluated pose, camera and outline settings on an isolated layer. [Photographrwr](../../../src/plugins/photographrwr/capture.rs) shares the offscreen path. High draws the single subject directly into per-camera hardware attachments. Only the live camera consumes the visibility remap and F7 colours. Ultra requests a second compute view within the same aggregate budget. Neither camera applies proximity fading.

[`BillboardCapture::with_glow`](../src/snapshot.rs) freezes the evaluated selection style at keypress. Photographrwr opts into the steady default with `--glow`. Both use one subject, independent of the live selection. The capture field covers the viewport because the original actor and its bounds can disappear during readback. A requested glow requires High or Ultra and disables automatic fallback to Classic.

The capture checks both the subject recorded by `BillboardCapture` and the camera’s completion report through readback. A plain draw cannot acknowledge a requested glow. Ultra requires a composed surface with zero billboard submissions. The glow contributes premultiplied linear colour and opacity outside the silhouette. The linear Standard target resolves to transparent sRGB. PNG encoding removes the combined opacity weighting once.

## Experimental Ultra camera

[animatrwr](../../../src/main.rs) opts the [interactive viewer camera](../../../src/plugins/viewer/camera.rs) or a photograph into this route for Ultra with automatic submission. Timed LAB BENCH also requests this camera. The [benchmark audit](../../../src/plugins/viewer/benchmark/renderer.rs) matches the raster and billboard reports by camera, device generation and frame. A measured Ultra frame requires complete opaque composition and zero billboard draws, including on grid entry. The point pool uploads new ranges after buffer growth and before raster admission.

```powershell
cargo dev -- view soldier_cowboy_pink -a running --graphics ultra
```

### One decision per camera

[Camera admission](../../bevy_animated_pointclouds/src/render/raster.rs) runs every frame before the billboard queue. It requires a perspective `Core3d` camera, RGBA16F colour, sampleable depth, 4× MSAA and a device with subgroup operations and 64-bit shader atomics. Each visible cloud needs opaque source points and valid pages for its registered layout. Instance fades are handled separately. Each cloud keeps its own transform, optional pose slot and outline style.

If any member is unsupported, a pipeline is pending or the view exceeds its budget, the **whole view** stays on the billboard route. On acceptance the queue removes previous billboard entries for that camera. A second camera can still draw the same characters as billboards.

### Compute rasterisation from points to samples

After Bevy draws opaque geometry, the [camera pass](../../bevy_animated_pointclouds/src/render/raster/pass.rs) records nine compute dispatches and a final triangle draw for one animated page pair. The [pipeline definitions](../../bevy_animated_pointclouds/src/render/raster/pipelines.rs) specify the active WESL variants, bindings and dispatch order.

For multiple page pairs or layouts, Ultra groups only skinning and projection by layout, point buffer and optional pose buffer. Each group writes its assigned ranks into one opaque candidate buffer. Static clouds skip skinning. Binning, sample competition and contours run once across the opaque view. Fading clouds retain independent surfaces and can reuse the same screen planes even when their input buffers differ. The static layout requires `static-cloud` and the 32-matrix layout is test-only.

| Step | What the GPU does |
| --- | --- |
| 1. [Snapshot](../../bevy_animated_pointclouds/src/shaders/raster/camera.wesl) | Copy the four opaque scene depths at each viewport pixel. A wall can occlude part of a voxel along an edge. |
| 2. [Skin](../../bevy_animated_pointclouds/src/skin_centres.wesl) and [project](../../bevy_animated_pointclouds/src/shaders/raster/compact.wesl) | Skin up to 2,048 points per job into per-view centres. Project ranges of up to 128 points into screen-facing squares. Keep the source character and colour for each point. |
| 3. [Build tile lists](../../bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) | Assign each projected square to one tier. Count its references, use two [prefix scans](../../bevy_animated_pointclouds/src/shaders/raster/compact.wesl) to find offsets, then fill the lists with point IDs. |
| 4. [Choose winners](../../bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) | Test square coverage at each sample. A 64-bit atomic maximum selects the nearest point (largest reverse-Z depth), then the highest rank on a tie. Reject winners behind opaque scene depth. |
| 5. [Draw Standard contours](../../bevy_animated_pointclouds/src/shaders/raster/contours.wesl) | Read neighbouring winners in a 16×16 pixel block with a four-pixel border. Same-character depth changes can form creases. A nearer character’s exterior ink can cover a rear body or outline if its width reaches the sample. |
| 6. [Present](../../bevy_animated_pointclouds/src/shaders/raster/camera.wesl) | Draw one triangle clipped to the viewport. Discard empty samples and write colour and depth for covered samples with a greater-or-equal depth test. Bevy then draws transmissive and transparent geometry. |

**Regional 64** keeps each point in at most 64 lists. A square touching up to 64 fine tiles gets one ID per 8×8 px tile it touches. Larger squares get one ID per 64×64 px region they touch, up to 64 regions. Anything larger goes once into the global list. Each tile checks its own list, its enclosing region and the global list. Contours also check regions touched by the block’s border before skipping empty space. This works independently for the opaque batch and a fading character.

The [capacity policy](../../bevy_animated_pointclouds/src/render/raster/capacity.rs) follows the render device’s storage-buffer limit per shader stage. Eight bindings support a fixed 64 IDs per point. Nine or more support adaptive allocation, starting at four IDs per point with a 1 MiB floor capped at the fixed size. Each pass has its own pool. Completed demand samples guide growth and delayed shrinking. If the pool fills, the GPU can collapse regional lists or recover directly in the same frame. The CPU never needs to wait for a sample to decide which pixels to draw.

The [dispatch layout](../../bevy_animated_pointclouds/src/render/raster/layout.rs) spreads long lists over multiple workgroup rows when they exceed the device's X limit. Skinning jobs and projection ranges restart at each character. Tile counting and filling share a continuous list of point ranks across characters. Each kernel skips padding in its last row, keeping buffer sizes and rank order independent of dispatch shape.

The CPU orders characters by main-world entity before assigning point ranks. Changing the order in which Bevy reports visible characters therefore leaves depth ties stable. Only the main square enters the tile lists. Standard outlines come from the winning surfaces, so this route needs no second billboard instance.

### Opting in and checking the result

Install `VoxelAnimPlugin` as usual. Rasterisation is built in. The host sets one aggregate allowance in bytes and marks participating cameras.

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

The [storage estimate](../../bevy_animated_pointclouds/src/render/raster/layout.rs) counts shared input pages once and charges each view for its targets and scratch buffers. Compatible frames reuse buffers. During a resize, old and replacement allocations can overlap. [animatrwr](../../../src/plugins/mod.rs) allows 3 GiB across Ultra views, including a live 4K viewer and its frozen F12 camera. The budget limits admission. Buffers are allocated on demand and individual device limits still apply. Leave headroom for the rest of the scene and driver.

Inspect [`VoxelRenderStatus::raster(camera)`](../../bevy_animated_pointclouds/src/render/status.rs) for the previous frame. Check the frame and device generation, then require `matches_request()` for a strict comparison. It confirms the composite recorded every expected character, with nonempty membership, zero billboard submissions and no fallback or issue. Inspect `issue` and `fallback` when it fails. The ordinary `view(camera)` counts billboard work only. Allow a deadline for shader warm-up.

## Shared shader code

The [asset point](../../bevy_rwr_assets/src/lib.rs) stays editable as `VoxelPoint`. [Packing](../src/point_buffer.rs) produces `VoxelPoint8`, named for its eight-byte stride. [The shader record](../../bevy_animated_pointclouds/src/shaders/formats/voxel8.wesl) holds position and bone in the first word and linear RGBA in the second. The [skinning kernel](../../bevy_animated_pointclouds/src/skin_centres.wesl) needs only the first word. In a masked job, `PoseSlot` selects bone matrices and `CharacterSlot` selects a visibility bit.

Import shared functions by package path, for example `import bevy_animated_pointclouds::shaders::animation::skinning::skin_position;`. Keep [skinning](../../bevy_animated_pointclouds/src/shaders/animation/skinning.wesl) and [colour](../../bevy_animated_pointclouds/src/shaders/common/colour.wesl) independent of bindings. Each entry point owns its resource groups, buffer offsets and job layout.

When adding a variant, register new libraries with `load_shader_library!` in [render setup](../../bevy_animated_pointclouds/src/render/mod.rs) for every path that imports them. Embed them for asset-only hosts too. Use `@if` for layout or pipeline differences, set the matching Rust shader definition and validate both configurations. Mirror imports in the [manual shader cache](../src/render/skinning/dispatch/tests.rs) and [standalone resolver](../src/render/skinning/dispatch/tests/standalone.rs) when testing those paths.

## Surface opacity contract

**Resolve self-occlusion independently for each translucent cloud instance at each camera sample.** Preserve each contributing cloud’s nearest surface, including outline-only coverage. Apply opacity once to that winner, then composite the winners in depth order over the opaque scene before MSAA resolve. Two characters sharing the same model still have independent surfaces.

An opaque wall can hide both ghosts. A fading ghost must leave the ghost behind it visible through the fade while hiding its own interior. At full sample coverage, two 50% opaque ghosts over a wall contribute 50% front, 25% rear and 25% wall in linear colour. Exclude fading clouds from opaque depth and High’s shared occluder pass.

**Long-term requirement.** Ordinary alpha transparency must have no fixed maximum layer count per sample. Interleave one winner per cloud with every contributing transparent mesh fragment in stable depth order. A small local sort may handle common cases if deeper stacks have a complete, exact path. If the view exhausts its resources, retry or report failure before presenting a partial result. [Plan 37](../../../.agent/plans/archive/plan_00037_unified_transparency.md#deep-mesh-stacks) investigates how to meet this requirement within a finite memory budget.

The interactive viewer enables `VoxelCameraFade` by default. The marker belongs to each camera, so captures and timed benchmarks remain independent. Vertex direct and GPU-counted indirect use [ordered dithering](../../bevy_animated_pointclouds/src/render/dither.rs). A character’s body and outline share the same 4×4 screen-space mask. Discarded pixels leave the colour and depth behind them intact. Medium direct and CPU-built indirect blend a private surface instead.

Both paths use the same [bind capsule](../src/proximity.rs). When geometry enters the cache, the furthest voxel centre along local +Z determines forward reach from the capsule axis. For each unit of reach between 15 and 20, the hidden distance increases by one and the fully opaque distance by two. This widens the automatic range from 15–30 to at most 20–40. Missing bind joints or a non-unit scale leave the 15–30 baseline in place. Animation and camera rotation never change the thresholds. An explicit `VoxelCameraFadeRange` overrides the automatic choice for every actor in that view, including when set to `default()`.

To allow live toggles inside the fade band, the viewer puts [`PrewarmVoxelCameraFade`](../src/components.rs) on interactive Medium direct, CPU indirect and High cameras with a linear colour target. When fading is off, this queues the private billboard pipelines without requesting any actor surfaces or changing opacity. Compilation is asynchronous. An immediate toggle at startup can still race it.

On a 65-unit grid, a 40-unit outer radius can overlap an ordinary neighbour's 30-unit radius. [Plan 47](../../../.agent/plans/archive/plan_00047_multiple_fading_characters.md) verified simultaneous fades on High and Ultra, including actors with disjoint silhouettes.

With `VoxelCameraFade`, both Standard producers exclude fully hidden characters and render each partially visible character independently. On both paths, each private contour dispatch covers the actor’s padded projection and every glow region that reads its output, rounded out to 16 × 16 workgroups. A solo fade uses the same scissor so it cannot blend stale samples. Uncertain bounds use the whole view. Use viewport-local coordinates for filtering and add the viewport origin for the presentation scissor.

High reuses the hardware attachments after presenting the opaque batch. Ultra [shades](../../bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) the private contour window plus a four-pixel border, rounded out to 8 × 8 tiles. The shader restores the view-local tile origin before looking up fine or regional lists and overflow candidates. Opaque shading still covers the full view.

Ultra [takes a fresh scene depth snapshot](../../bevy_animated_pointclouds/src/render/raster/pass.rs) at the first private pass in each view and frame. Opaque presentation may have changed depth since the opaque pass took its own snapshot. Private surfaces and glows leave depth untouched, so later private actors share that snapshot. They reuse raw winners after filtering and glow have read them. Tile lists, queued inputs and feedback remain separate per pass.

High and Ultra [retain several private surfaces](../../bevy_animated_pointclouds/src/render/raster/fades.rs) when ordering is needed. For those surfaces the contour pass writes all four samples directly into each actor’s rectangle of 8 × 8 tiles. Only the output address changes. Depth and neighbourhood reads stay in view coordinates. Glow reads outside the actor’s page return empty ink. The compositor can read the pages once the last actor has been recorded. Opaque and ordinary solo passes keep their full-view output.

Both paths blend each actor’s nearest surface and ink once in linear colour, with depth testing and no depth writes. Cameras without `MsaaOit` use whole-view fallback for simultaneous partial actors. Unsupported manual effects also trigger fallback. [Plan 39](../../../.agent/plans/archive/plan_00039_compute_camera_fade.md) records the original default. [Plan 41](../../../.agent/plans/plan_00041_smooth_gpu_indirect_and_model_fades.md) explores smooth GPU-built indirect fades and model-specific ranges.

The [billboard implementation](../../bevy_animated_pointclouds/src/render/surface.rs) supports one manual fade per full-viewport 4× MSAA camera on compute/direct. Insert `VoxelSurfaceOpacity::uniform(character, 0.5)` on the camera using the character root entity. For a bottom-up reveal, set its `fade` to `SurfaceFade::Sweep` and drive progress from the host. The [composite](../../bevy_animated_pointclouds/src/surface_composite.wesl) reads the winning point's posed local height for both fill and outline. Removing the component ends the manual effect. `VoxelCameraFade` independently uses [distance to the character’s bind-pose axis](../src/proximity.rs) to fade the body and outline together. Unsupported or pending effects leave the character opaque.

### Multiple fades

The [viewer](../../../src/plugins/viewer/camera.rs) adds `MsaaOit` to eligible High and Ultra cameras at startup, including interactive LAB BENCH. See [Plan 47’s adoption results](../../../.agent/plans/archive/plan_00047_multiple_fading_characters.md#6d--adoption-benchmarks). Use `--no-oit-fades` to compare ordinary overlap fallback. The older `--oit-fades` and `--oit-pair` switches still select the default. Timed benchmarks omit the marker. F12 and Photographrwr use separate cameras. GPU-built indirect retains its existing dither.

The first eligible camera with OIT and proximity enabled starts preparing the standalone pipeline on Bevy’s async compute pool. The worker and render thread share one device-local `OnceLock`. An immediate overlap can initialise it or wait for the worker, so the first frame still uses the ordered path. Single-threaded builds, web and macOS keep on-demand compilation. Prewarming reserves no winner buffers.

1. With no participating meshes, zero or one partial actor uses the existing path. Two or more use one [provider per view](../../bevy_animated_pointclouds/src/render/raster/fades.rs). With [participating meshes](../../bevy_msaa_oit/README.md#what-works), even one partial actor joins the shared order.
2. High reuses hardware attachments. Ultra uses the same screen buffers for one fade or several. Finish each actor’s contours and selected glow, then save the independent winners within its padded 8 × 8 tile rectangle. Each tile costs 2 KiB at four samples of eight bytes. Two glow owners can be selected independently of the number of fading actors.
3. The [resolver](../../bevy_animated_pointclouds/src/render/raster/fades.wgsl) applies opacity once per surface and orders by reverse depth with main-entity rank as the tie-break. Deeper stacks replay in groups of eight. Voxel-only views draw disjoint scissored regions directly. Mixed views merge mesh fragments and voxel winners per sample.
4. Charge old and replacement buffers together until the old allocation retires. High caps the pool at the device storage binding limit and supports one live Standard view. Ultra also checks its aggregate raster budget. If the provider cannot admit the full set, fall back together and retry on the next frame. Check `VoxelRenderStatus` for actual presentation. Mesh pool overflow separately suppresses the participant overlay.

## Where skinning runs

Since 0.5.0 all four billboard paths compile together. Remove `experimental-compute-skinning` and `experimental-multi-draw` from manifests and build commands. Keep explicit startup preferences. Hosts matching `VoxelRenderIssue` can drop the old `NotCompiled` arm.

By default the vertex shader applies the bone matrix to each point. This path skips compute pipelines, posed centre buffers and indirect setup. Compute billboard paths [precompute posed centres](../../bevy_animated_pointclouds/src/render/skinning.rs) for reuse across corners, layers and cameras. This trades extra buffer space for fewer repeated transforms. Both use the same CPU pose.

`ComputeDirect` draws each character separately. `ComputeIndirect` [groups consecutive compatible draws](../../bevy_animated_pointclouds/src/render/indirect.rs) per camera and supplies the command count on the CPU. The driver may emulate multi-draw. Only this path installs CPU grouping, and its optional `VoxelVisibilityProbe` measures visibility without changing the submitted draws.

`VoxelRenderPreferences::compacted()` adds [per-voxel visibility](../../bevy_animated_pointclouds/src/render/indirect/hybrid.rs) to CPU-counted indirect runs. Compute writes a point remap and updates each draw’s index count. The [depth and mask passes](../../bevy_animated_pointclouds/src/render/diagnostics/visibility.rs) test exactly the layers drawn for that view. Standard (including selection glow) tests only the body. Classic tests both body and biased outline. The same layer count drives the visibility dispatch, ordered scan and asynchronous diagnostic checks. A footprint larger than 16 px in either dimension retains it without walking its pixels. Classic draws both instances from the same remap. High with Standard draws only the body and derives contours from its samples.

The host selects the adapter. Compaction supports Vulkan and DX12 with standard 4× MSAA sample locations. The interactive request permits ordinary draws while pipelines prepare or the view is ineligible. It installs [live diagnostics](../../bevy_animated_pointclouds/src/render/diagnostics/live.rs), initially off. For strict comparisons, use `VoxelRenderPreferences::compacted_with_fallback(VoxelFallback::RequireRequested)` and check both `matches_request()` and `compacted == indirect` on each view report. For a High camera, also check `VoxelRenderStatus::standard(camera)`. A compute-indirect draw alone does not prove compaction. Only the [offline research tools](../../../tools/voxel-visibility/README.md) need `visibility-probe`.

The opt-in `VoxelRenderPreferences::gpu_indirect` experiment reserves centres for every eligible character. A [visibility pass](../../bevy_animated_pointclouds/src/render/visibility.rs) combines per-camera masks so skinning can skip hidden characters. Direct cameras such as F12 also contribute their CPU-visible slots to this union.

Each frame the CPU refreshes bounds, resolves cloud instance slots and checks draw order. Unchanged inputs can reuse the previous masks and compacted commands. When work is needed, each input buffer receives at most one write spanning its changed rows. A camera move can therefore reuse the bounds buffer while updating the frustum planes and ordered draw list.

GPU-built draws share [one command encoder](../../bevy_animated_pointclouds/src/render/compute.rs) across visibility, optional skinning and command compaction. At graph startup the plugin queues that encoder in Bevy’s `PendingCommandBuffers` before the camera driver records any dependent draws, even when compaction has no groups. Bevy submits the encoders in insertion order. Direct and CPU-built indirect paths keep their immediate compute submission.

On hardware with native indirect count support, the CPU supplies candidates in opaque phase order. A [compute shader](../../bevy_animated_pointclouds/src/voxel_commands.wesl) compacts them against each camera's mask, preserving order within each compatible run. [Submission](../../bevy_animated_pointclouds/src/render/indirect/gpu.rs) issues one counted multi-draw per run, even when its GPU count is zero. `GpuIndirect` reports the actual API calls and the CPU reference member total. Reading back the GPU count is a separate diagnostic.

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

With fallback allowed, a camera with `NoIndirectDrawing` can still use compute/direct. Missing compute support selects vertex/direct where available. Strict hosts use `VoxelFallback::RequireRequested`, enforce a readiness deadline and check [VoxelRenderStatus](../../bevy_animated_pointclouds/src/render/status.rs) for the previous frame's camera, device generation and submitted draws. An empty, partial or mixed view cannot confirm a path.

The opt-in [visibility probe](../../../tools/voxel-visibility/README.md) compares hardware and compute sample ownership. Only the research example requests synchronous readback.

See the [plugin entry point](../src/lib.rs) for resource setup, the [main-world schedule](../src/schedule.rs) for system ordering and the [workspace overview](../../../docs/architecture.md) for how the viewer and exporter use the plugin.
