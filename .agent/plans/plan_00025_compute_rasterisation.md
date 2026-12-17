# animatrwr — Compute rasterisation for animated point clouds

**Status** — Proposed · Stage 1 next within this investigation · Based on `25f6608`

Can we render **10 million animated points at 60 FPS** while keeping the silhouettes, colours, internal outlines and transparent captures of the billboard renderer? Treat this as a research target. Establish how the cost changes with point count, screen coverage, animation and camera count before choosing a production path.

**Priority experiment** — [Fuse skinning and rasterisation](#stage-6--fuse-skinning-and-rasterisation) in one compute shader. Transform a point, project it and compete for visible samples while the posed centre is still local to the invocation. Eliminating the intermediate centre buffer would avoid **16 bytes per allocated point**, about **152.6 MiB at 10 million points**. Measure the net VRAM change including the new visibility buffers.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1 | [Measure visibility and define the workload](#stage-1--measure-visibility-and-define-the-workload) | Pending · A |
| 2 | [Build a minimal compute rasteriser](#stage-2--build-a-minimal-compute-rasteriser) | Pending |
| 3 | [Resolve depth and contention](#stage-3--resolve-depth-and-contention) | Pending |
| 4 | [Match billboard coverage and MSAA](#stage-4--match-billboard-coverage-and-msaa) | Pending |
| 5 | [Restore outlines and surface opacity](#stage-5--restore-outlines-and-surface-opacity) | Pending · B |
| 6 | [Fuse skinning and rasterisation](#stage-6--fuse-skinning-and-rasterisation) | Pending · C |
| 7 | [Cull and cluster points](#stage-7--cull-and-cluster-points) | Conditional |
| 8 | [Scale to millions of points](#stage-8--scale-to-millions-of-points) | Pending · D |
| 9 | [Integrate with Bevy](#stage-9--integrate-with-bevy) | Conditional |
| 10 | [Evaluate a reusable renderer](#stage-10--evaluate-a-reusable-renderer) | Conditional · E |

Pause at each lettered checkpoint. Record the evidence and adjust the remaining experiments together. Keep prototypes under `experiments/` and rebuildable results under `target/compute-rasterisation/<revision>/`. Keep the existing renderer available throughout.

## Relationship to Plan 00018

- [6D and 7A](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) remain the planned indirect drawing work. Reuse their visibility decisions where useful. A compute rasteriser can start with CPU-visible characters and needs no multi-draw support.
- Share one [7C.1 visibility audit](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) with Stage 1. Use [7C.2](plan_00018_voxel_rendering.md#7c2--compare-compute-visibility-paths) for the hybrid alternative that draws surviving billboards. This plan develops the path that colours winning samples directly. Link results across plans instead of repeating runs.
- Keep [6C direct billboards](plan_00018_voxel_rendering.md#6c4d--compare-and-decide) as the production image and timing control. Use [7B.2](plan_00018_voxel_rendering.md#7b2--skin-once-and-reuse-both-layers) to isolate the cost of replacing billboard expansion with compute. The skipped 7B.3 comparison remains skipped.

## Two ways to reach the same image

```mermaid
flowchart TD
    A[Packed points and CPU-evaluated pose tables] --> B[Eligible character slots]
    B --> C[Skin once across views]
    C --> D[Store posed centres]
    D --> E[Project and rasterise per view]
    B --> F[Skin, project and rasterise per view in one shader]
    E --> G[Per-sample depth and winning ID]
    F --> G
    G --> H[Look up colour and apply surface effects]
    H --> I[Composite colour and depth into the camera view]
```

The branches are alternatives. Both retain the [8-byte source record](../../crates/bevy_voxel_anim/src/point_buffer.rs), pooled model data, character transforms and pose slots. The fused path can still require separate passes to clear buffers, resolve ties, shade winners and composite with Bevy.

## Stage 1 — Measure visibility and define the workload

- [ ] Capture the vanilla grid of 266 characters and 562,442 bound points, a partial grid and a close-up character. Fix clip, time, camera, resolution, sample count and device. Include overlapping limbs, identical models in different poses and an empty view.
- [ ] Record final sample ownership with integer IDs in the reference renderer. Distinguish character, local point and main or outline layer. Count fully hidden points separately from clipped points and those covering no samples. Measure footprint sizes, overdraw and changes between frames.
- [ ] Define the scale target before tuning. Start with 1920 × 1080, 4× MSAA, both layers, all character bounds in view, independent playback and no point reduction. Retain 800 × 600 for historical LAB BENCH comparisons. Record actual point coverage in both.

**Checkpoint A** — Review the visible fraction and footprint distribution. Choose representative scenes for a reference image suite. A high hidden fraction alone cannot predict a speedup.

## Stage 2 — Build a minimal compute rasteriser

- [ ] Start offscreen with one camera, one posed character and one sample per pixel. Read [7B.2 centres](../../crates/bevy_voxel_anim/src/render/skinning/dispatch.rs), apply the world and camera transforms and project a single sample per point. Reject invalid, behind-camera and out-of-viewport projections before addressing memory.
- [ ] Write a winning ID and depth, then fetch the source colour in a separate pass. Reserve an empty value. Verify repeated models, multiple point pages, bone colours and independent character transforms on small deterministic fixtures.
- [ ] Compare against a hand-checked single-pixel fixture first. Expand to real footprints in Stage 4 before judging visual quality or production performance.

## Stage 3 — Resolve depth and contention

- [ ] Match reverse-Z and the [current depth comparison](../../crates/bevy_voxel_anim/src/render.rs). Define a deterministic priority for equal depths that follows reference draw order, including the two layers. Test coincident points, near and far planes, background clearing and repeated frames.
- [ ] Start with separate 32-bit atomic depth and winner passes. Allow only candidates matching the final depth to compete for the ID. Test a packed 64-bit depth and priority operation only where the adapter, shader compiler and Bevy device support it. Check bit budgets and any precision loss at scale.
- [ ] Compare sparse points, dense overlap and an extreme single-pixel hotspot. Measure clears, repeated projections, atomic contention and resolve time. Consider tile-local reduction if contention dominates. Verify overflow handling before trusting a result.

## Stage 4 — Match billboard coverage and MSAA

- [ ] Reproduce the [billboard shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) in screen space. Derive bounds from the camera-facing square, projection and viewport. Cover the full footprint, including partially clipped squares and centres just outside the viewport.
- [ ] Compare coverage masks at one and four samples per pixel. Check sample placement and edge rules on each backend. Preserve individual owners until shading and resolve. Inspect slow camera motion for holes, shimmer and unstable ties.
- [ ] Compare direct per-point footprint traversal with tiled processing for large close-ups. Include binning, temporary storage and worst-case overlap in the cost.

## Stage 5 — Restore outlines and surface opacity

- [ ] Match both precomputed widths and the outline's depth adjustment without shrinking its projected square. Keep outline-only contributors. Compare [reference contours](../../docs/outline-baseline/README.md) at wrists, shoulders and overlapping characters. Review screen-space outlines separately if exact coverage proves costly.
- [ ] Follow [7C.3](plan_00018_voxel_rendering.md#7c3--fade-the-winning-surface). Resolve the frontmost surface per character and sample, then apply opacity once. Preserve the background behind a fading character. A single scene-wide winner loses that information. Check an isolated character layer first.
- [ ] Sweep a soft height mask from boots to hat and back. Fade the owning outline too. Compare thin and thick regions at 50%, verify both endpoints and inspect transparent PNGs over light and dark backgrounds.

**Checkpoint B** — Review matched images, differences and moving previews. Agree which deviations are acceptable before optimising. Keep opaque parity and the optional fade effect separate.

## Stage 6 — Fuse skinning and rasterisation

The [current compute shader](../../crates/bevy_voxel_anim/src/skin_centres.wesl) writes a `vec4<f32>` for each posed point. The [scratch allocator](../../crates/bevy_voxel_anim/src/render/skinning.rs) retains capacity after a large frame. The production vertex path already avoids this allocation. Attribute the savings to the comparison with staged compute.

| Posed point instances | Source if all unique at 8 B | Centre payload avoided at 16 B |
| ---: | ---: | ---: |
| 562,442 | 4.29 MiB | 8.58 MiB |
| 1 million | 7.63 MiB | 15.26 MiB |
| 5 million | 38.15 MiB | 76.29 MiB |
| 10 million | 76.29 MiB | 152.59 MiB |
| 100 million | 762.94 MiB | 1,525.88 MiB |

Repeated characters can share source bytes. Each independently posed instance currently needs its own centre range. Screen buffers scale with resolution, samples and concurrent views. For example, one 32-bit depth and one 32-bit ID per sample cost **63.28 MiB** at 1920 × 1080 with 4× MSAA before colour, extra layers and temporary storage.

- [ ] Add a fused variant that unpacks XYZ and bone, reads the pose matrix, skins the centre, applies the character and camera transforms and rasterises both footprints in the same shader. Keep the centre local. Preserve skinning bypass, frozen captures and the CPU rotation methods.
- [ ] Skip centre allocation and offset uploads entirely in the fused variant. Verify this with a fresh process and allocation counters. Check that tile lists or projected-point caches do not silently replace the avoided storage. Track peak and retained bytes separately from device-reported VRAM.
- [ ] Use identical depth, coverage and shading rules for both branches. If depth and ID require two passes, count repeated skinning in both. Compare one moving camera, overlapping cameras, a frozen F12 view, paused playback and moving characters. Staged compute can reuse unchanged centres across views and frames.
- [ ] Compare decoded pixels, per-pass GPU time, frame p95, bandwidth where measurable and total memory. Inspect shader register pressure and spills where tooling permits. Test chunked scratch reuse as a middle ground if neither approach wins consistently.

**Checkpoint C** — Decide whether to retain fused, staged or workload-specific paths. Record gross centre bytes avoided and net memory change at identical resolution and quality.

## Stage 7 — Cull and cluster points

- [ ] Reuse [7A visibility](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts) where available. Test per-bone bounds and spatial clusters with conservative expansion for outlines. Verify extreme poses and newly visible geometry during camera motion.
- [ ] Compare coarse depth rejection and spatial ordering against the same full-detail scene. Include culling overhead when everything is visible. Retain stable source IDs across reordering.
- [ ] Isolate optional distance-based reduction. Report input, tested, rasterised and contributing point counts. Inspect temporal stability and label reduced-detail results separately.

## Stage 8 — Scale to millions of points

- [ ] Increase through 1, 5 and 10 million points. Attempt 25, 50 and 100 million only as resources permit. Check device limits, binding sizes, dispatch dimensions, ID capacity and memory budgets before allocation. Split work into bounded pages and stop cleanly at the first unsupported tier.
- [ ] Separate repeated models with independent clip times, synchronised LAB BENCH playback and unique point data. Test both fixed resolution and fixed projected density. Record character count, pose count, size on screen, coverage and overlap so an empty or subpixel scene cannot appear to meet the target.
- [ ] Follow [LAB BENCH](../skills/benchmark-lab-bench/SKILL.md) for matched release runs. Alternate at least three pairs, report median and p95 frame intervals, CPU pose time, GPU stages, peak memory and variability. Keep readbacks outside timing. Use [headless measurements](plan_00014_headless_benchmarking.md) for performance claims only after calibration.

**Checkpoint D** — Target playing p95 ≤ 16.67 ms at 10 million independently animated point instances under the agreed full-quality conditions. Report the largest verified tier and the limiting stage even if the target is missed. Record GPU-only throughput separately from end-to-end playback.

## Stage 9 — Integrate with Bevy

- [ ] Establish per-view scheduling, colour and depth composition with opaque meshes, foreground occluders, transparent objects, gizmos and UI. Verify resize, viewport offsets, separate cameras and render layers. Keep views isolated and bound resource lifetimes.
- [ ] Verify the viewer, LAB BENCH, [Photographrwr](../skills/photographrwr/SKILL.md), F12, embedded fallback and standalone plugin. Check capture readiness, resource replacement, unsupported adapters and fallback during pipeline compilation.
- [ ] Repeat production comparisons after integration. Run workspace formatting, locked checks, tests and strict Clippy with the prototype enabled and disabled. Leave interactive `cargo dev` review to the user.

## Stage 10 — Evaluate a reusable renderer

- [ ] Identify the smallest reusable contract for point pages, optional poses, character transforms, per-view settings and output textures. Try a static cloud and an independently animated non-RWR fixture without installation discovery or viewer dependencies.
- [ ] Review coordinate limits, bone IDs and [17- and 32-matrix pose tables](plan_00020_extended_voxel_rigs.md). Consider chunk-local origins before widening every point. Document compatibility, portability, maintenance and migration costs.

**Checkpoint E** — Decide whether to keep a research prototype, offer an optional renderer or propose a production migration. Agree on any public API or crate changes separately.

## Research references

- [Rendering Point Clouds with Compute Shaders](https://arxiv.org/abs/1908.02681) and [reference implementation](https://github.com/m-schuetz/compute_rasterizer) — depth arbitration and point splatting.
- [Software Rasterization of 2 Billion Points in Real Time](https://arxiv.org/abs/2204.01287) — batching, visibility and coordinate precision. Recheck assumptions for animated points, variable footprints and outlines.

## Review log

| Checkpoint | Revision, hardware, commands and evidence | Decision and next steps |
| --- | --- | --- |
| A · Visibility and workloads | | |
| B · Coverage and appearance | | |
| C · Fusion and VRAM | | |
| D · Scale and frame time | | |
| E · Integration and reuse | | |
