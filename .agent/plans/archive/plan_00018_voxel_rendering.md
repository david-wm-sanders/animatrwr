# animatrwr — Voxel rendering and GPU draw strategies

> **Historical commands.** Use revision `62f9a5c` for `surface_cost`. See [Plan 42’s filter inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Use `8a0f4b2` for `profile_pose_scale` and `preflight_contour_search`. See the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements).

**Status** — Archived 29 December 2026 · [Plan 43](../plan_00043_voxel_renderer_follow_ups.md) carries forward deferred work and Stage 8. Checkboxes below record the original investigation.

Can we render the existing voxel point buffers directly, keep the depth-aware outlines and sustain 60 FPS in a fully visible LAB BENCH grid? Investigate frame time, geometry memory and grid entry cost separately.

**Decision** — Keep the [shared index buffer](#c3--share-one-index-buffer-across-models), D2's shared pose table and [8-byte point records](#52-results) at `1256e24`. Use [`8e98d58`](#pre-64--verify-and-establish-the-pooling-reference) as the full-detail reference for pooling. Keep direct indexed draws. [hollowrwr](plan_00019_hollowrwr.md) lets authors optimise a copy of a model offline. Neither that tool nor further draw experiments block pooling. Stage 4 remains deferred.

**Handover** — [CPU review C](#lab-bench-and-stage-c-recommendation) retained serial ECS playback. [Plan 27](../plan_00027_point_cloud_render_strategies.md#26c--verify-and-review) signed off High with Standard outlines, the F7 fixes and permanent Ultra availability. [Plan 34](../plan_00034_voxel_visibility_optimisation.md) owns visibility trials and [Plan 41](../plan_00041_smooth_gpu_indirect_and_model_fades.md) owns further fade work. See [Plan 43](../plan_00043_voxel_renderer_follow_ups.md#stage-6--verify-and-decide) for the outstanding production review.

**Original research order** — [Plan 33 · Checkpoint E](plan_00033_screen_space_outlines.md#stage-10-results) retained Classic. Use the two-layer baseline and surface requirements in [Plan 25 · Compute rasterisation](plan_00025_compute_rasterisation.md#stage-1--measure-visibility-and-define-the-workload). Keep [interactive opacity](#7c7--preview-surface-opacity-in-the-viewer), [Stage 8 verification](#stage-8--verify-and-decide) and [visibility experiments](../plan_00034_voxel_visibility_optimisation.md#stage-3--match-visibility-to-the-draw) tracked separately.

**Surface opacity** — Compaction keeps possible contributors. [Surface effects](#7c7--preview-surface-opacity-in-the-viewer) need the actual winning voxel per character and sample. Review the two features independently.

**Historical builds** — The viewer, LAB BENCH, Photographrwr and standalone plugin use pooled points, the shared pose table and the shared index buffer by default. Use `cargo dev` with no renderer flags. Revision `569c0b0` preserves both paths for the deferred comparison. The original baseline is `e992a54`. Revision `14580b2` preserves the four earlier experimental configurations.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Profile the current renderer](#stage-1--profile-the-current-renderer) | Complete · D2 selected |
| 2 | [Isolate material and mesh costs](#stage-2--isolate-material-and-mesh-costs) | A + D2 adopted · [Verification](#production-renderer--a--d2) |
| 3 | [Prototype a custom opaque draw](#stage-3--prototype-a-custom-opaque-draw) | Complete · C3 selected at Checkpoint B |
| 4 | [Compare billboard strategies](#stage-4--compare-billboard-strategies) | Deferred · C3 against A + D2 |
| Pre-5 | [Make the shared index buffer permanent](#pre-stage-5--make-the-shared-index-buffer-permanent) | Complete |
| 5 | [Compact point records](#stage-5--compact-point-records) | Complete · [8-byte records adopted](#52-results) |
| Pre-6 | [Retire runtime hollowing](#pre-stage-6--retire-runtime-hollowing) | Complete · Pre-6.1 skipped by request · [Reference](#pre-64--verify-and-establish-the-pooling-reference) |
| 6 | [Pool immutable voxel points](#stage-6--pool-immutable-voxel-points) | Complete · E1 accepted · [Results](#64-results--9181a3a) |
| 6A | [Share material bindings](#stage-6a--share-material-bindings) | [6A.5 · Custom bind groups](#6a5--replace-bevy-materials-with-custom-bind-groups) complete · 6A.6–7 deferred |
| 6B | [Compare draw submission options](#stage-6b--compare-draw-submission-options) | [6B.2 · One draw](#6b2--submit-both-layers-in-one-draw) complete · Remaining 6B.3–4 checks deferred |
| 6C | [Shared character storage table](#stage-6c--shared-character-storage-table) | [Complete](#6c4d--compare-and-decide) · Direct indexed draws with `G = 1, B = 8` |
| 7B | [Compute skinning](#stage-7b--compute-skinning) | [7B.3](#7b3--measure-and-review) complete · Vertex/direct remains the default |
| 6D | [CPU-built multi-draw indirect](#stage-6d--cpu-built-multi-draw-indirect) | [Complete](#6d5--compare-direct-and-indirect-submission) · E5 retained for comparison |
| Runtime selection | [Plan 27 · Billboard paths](../plan_00027_point_cloud_render_strategies.md#stage-2--select-and-verify-billboard-paths) | Complete · Checkpoints A and B approved |
| 7A | [GPU-built indirect commands and counts](#stage-7a--gpu-built-indirect-commands-and-counts) | [7A.1](#7a1--prepare-candidates-and-resolve-visibility) and [7A.2](#7a2--skin-the-visible-union) verified · [7A.3 signed off](#7a3--submit-and-compare-with-e5) |
| 7A.4 | [Reduce GPU submission overhead](#7a4--reduce-gpu-submission-overhead) | [Profile complete](#7a4a--isolate-cpu-costs) → [A verified](#7a4b--a--record-once-and-submit-once) → [B approved](#7a4c--b--let-bevy-submit-the-buffer) → [C retained](#7a4d--c--reuse-unchanged-work) → [D retained](#7a4e--d--reduce-cpu-preparation-and-uploads) → [A+B+C+D signed off](#7a4f--compare-and-decide) |
| 7A.5 | [Make billboard paths permanent](#7a5--make-billboard-paths-permanent) | Complete · Signed off |
| 7C.1–3 | [Voxel visibility and surface opacity](#stage-7c--voxel-visibility-and-surface-opacity) | [7C.3 · Surface opacity](#7c3--fade-the-winning-surface) prototype complete · Initial visual review positive |
| 7C.4 | [Try High in the viewer](#7c4--try-high-in-the-viewer) | 16 px retained after camera sweep |
| 7C.5 | [Inspect live visibility](#7c5--inspect-live-visibility) | [F7 review completed in Plan 27](../plan_00027_point_cloud_render_strategies.md#26c--verify-and-review) |
| 7C.6 | [Reuse or bypass compaction](#7c6--reuse-or-bypass-compaction) | Deferred |
| Pre-7C.7 | [Promote voxel visibility](#pre-7c7--promote-voxel-visibility) | Complete · [Signed off](#c--verify-and-review) |
| Pre-7C.7D | [Investigate DX12 compatibility for High](#pre-7c7d--investigate-dx12-compatibility-for-high) | [Approved](#d3--measure-and-decide) · Vulkan preferred, DX12 available |
| 7C.7 | [Preview surface opacity in the viewer](#7c7--preview-surface-opacity-in-the-viewer) | [7C.7D.6 results](#7c7d6-results) · Accepted as baseline |
| 7C.7F | [Standard outlines for High](#7c7f--standard-outlines-for-high) | Implemented in Plan 27 · [Remaining checks](../plan_00043_voxel_renderer_follow_ups.md#stage-5--check-visibility-and-sample-costs) |
| 8 | [Verify and decide](#stage-8--verify-and-decide) | [Transferred to Plan 43](../plan_00043_voxel_renderer_follow_ups.md#stage-6--verify-and-decide) |
| CPU poses A | [Establish the CPU reference](#establish-the-cpu-reference) | [Measured](#serial-control-results) |
| CPU poses B | [Parallel evaluation across characters](#parallel-evaluation-across-characters) | [Measured](#parallel-evaluation-results) · [Bounds](#bounds-on-the-posing-worker) · [Staging](#parallel-pose-staging) · [Guides](#shared-transport-guides) |
| CPU poses C | [Verify pose parity and frame cost](#verify-pose-parity-and-frame-cost) | [Verified](#playback-and-renderer-results) · [Approved](#lab-bench-and-stage-c-recommendation) |
| CPU follow-up | [Find the ECS crossover](#find-the-ecs-crossover) | Deferred · Explore around 512 actors |
| Future | [Other CPU optimisations](#other-cpu-optimisations) and [GPU pose evaluation](#compare-gpu-pose-evaluation-and-fusion) | Deferred |

## A + D2 production baseline

The [geometry cache](../../../crates/bevy_voxel_anim/src/cache.rs) filters points on a cache miss. In the A + D2 baseline the viewer shared billboard meshes between variants with equal retained point counts. Each variant has its own immutable point buffer. Each character's two [materials](../../../crates/bevy_voxel_anim/src/appearance.rs) read the same row of 17 skin matrices in the [pose table](../../../crates/bevy_voxel_anim/src/poses.rs).

The [vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) fetches the rest centre, colour and bone index from storage. It skins the centre, applies the character transform and expands a camera-facing square. The outline uses a larger square with a reverse-Z depth adjustment that preserves its projected size.

| Per retained voxel | Bytes | Purpose |
| --- | ---: | --- |
| Four packed indices and corners | 16 | Model-local point lookup despite Bevy's base vertex offset |
| Six triangle indices | 12 or 24 | 16-bit through 16,384 voxels per mesh, then 32-bit |
| Storage record | 32 | XYZ, unused fourth position component, RGBA, bone index and padding |
| **Total before mesh sharing** | **60 or 72** | Both draws reuse the geometry |

**Bevy already supports indexed and indirect drawing.** In the pinned Bevy source, `bevy_pbr/src/material.rs` queues opaque batches using the material bind group and mesh buffer allocations. In `bevy_pbr/src/render/mesh.rs`, `DrawMesh::render` can issue `draw_indexed`, `multi_draw_indexed_indirect` or the count variant. The recorded adapter supports GPU preprocessing. Confirm the actual draw path, batch sizes and state changes in a capture. Separate per-character bindings can limit batching even with indirect draws.

## Starting evidence

The [previous Standard runs](plan_00017_forearm_rotation_continuity.md#standard-lab-bench) used Vulkan on an RTX 5070 Ti, 800 × 600, AutoNoVsync, vanilla `running`, Faces hollowing and local transport at 150°–175°. These are historical figures to reproduce before comparing changes.

| Measure | Reference |
| --- | ---: |
| Grid characters / retained voxels | 267 / 522,838 |
| Logical quad vertices / triangles across both draws, fully visible | 4,182,704 / 2,091,352 |
| Cached meshes / point buffers including the initial single character | 191 / 268 |
| Cached geometry payload | 45,291,456 bytes · 43.19 MiB |
| Material modification events per frame, playing / paused | 534 / 0 |
| Playing median / p95 across two runs | 15.82–15.97 ms / 17.13–17.78 ms |
| Paused median / p95 across two runs | 8.68–8.72 ms / 9.37–9.51 ms |

The [benchmark](../../../src/plugins/viewer/benchmark.rs) counts modified material assets. GPU writes, bind group changes and draw calls need separate measurements. The roughly 7 ms gap includes animation evaluation and other work that changes during playback. The goal is a **playing p95 at or below 16.67 ms** with all characters in view. Record useful partial gains even if the target remains out of reach.

## Options

Keep the 32-byte point record, shared pose table and both billboard passes fixed for A + D2 and C3. B, C1 and C2 remain documented for future consideration. Defer implementation and measurement of all three.

### A · Remove placeholder positions

Keep the packed attribute, indices and Bevy material. Test a packed-only vertex layout with the unused position removed from the shader. The [earlier investigation](plan_00002_memory_use.md) retained positions for Bevy's default prepass and shadow paths. Try explicitly disabling both on the experimental material and check standalone consumers before changing that contract.

**Benefit** — Saves 48 bytes per voxel in each unique mesh. Existing animated bounds come from source points.

**Risk** — Still builds meshes and updates both materials. Hosts that use shadows or a prepass may need a compatible alternative.

### B · Instance one indexed quad

Bind one shared index buffer containing `[0, 1, 2, 2, 1, 3]`. Issue `draw_indexed(0..6, 0, 0..point_count)` per character per pass. Derive the corner from `vertex_index` and the model-local point from `instance_index` with both draw offsets set to zero.

**Benefit** — Removes all per-model vertex and index allocations, index-width selection and mesh sharing by count. Each model keeps its original point buffer.

**Risk** — The instance index now identifies a voxel. Supply the character transform and pose slot separately to replace `get_world_from_local(in.instance_index)`. Tiny instances may use GPU execution resources inefficiently. Draw count can stay unchanged.

### C · Generate billboards from built-in indices

#### C3 · Share one index buffer across models

Build the triangle pattern once, adding four to the vertex numbers for each successive voxel. Bind the same index buffer for every model and draw only the prefix needed by that model. No per-model vertex or index buffer is required.

```text
voxel 0     voxel 1     voxel 2
0 1 2       4 5 6       8 9 10
2 1 3       6 5 7       10 9 11
```

For a model with `n` retained points, draw `draw_indexed(0..6*n, 0, 0..1)` with an explicit character binding. The shader receives the **value fetched from the index buffer** plus the base vertex. With a zero base vertex that value is exactly the packed word used by A today.

```wesl
let point_index = in.vertex_index >> 2u;
let corner = in.vertex_index & 3u;
```

**Why start here** — C3 keeps four unique corners per voxel and one instance per character. It avoids C1's tiny instances and C2's duplicate vertices. The shared buffer costs 192 KiB at 16,384 quads with 16-bit indices. Actual vertex reuse and GPU timing need measurement.

**Risks** — The draw must control the index range and base vertex. Bevy can offset vertices in shared mesh allocations. A non-zero base would address the wrong point. A shared buffer also needs a growth policy for larger packages. Test a 32-bit replacement above 16,384 quads, account for peak memory during replacement and keep in-flight draws valid.

#### C1 · Instance a four-vertex triangle strip

Use `TriangleStrip` and `draw(0..4, 0..n)`. The instance index selects a point and the vertex index selects corner 0–3. Each instance starts a new strip, yielding the same triangles and diagonal as B.

**Trade-off** — No vertex or index allocation and four logical vertices per voxel. Like B, this needs a separate character lookup. Measure whether short instances reduce throughput on the target adapter. Do not assume a fixed number of idle GPU lanes per quad.

#### C2 · Generate a continuous triangle list

Use `TriangleList` and `draw(0..6*n, 0..1)`. With first vertex zero, `vertex_index / 6u` selects the point. Use `vertex_index % 6u` to select a corner from `[0, 1, 2, 2, 1, 3]`.

**Trade-off** — No vertex or index allocation and no tiny instances. The vertex shader processes six vertices per voxel, repeating two skinning calculations per pass. Test whether the continuous stream offsets that extra work.

#### What the comparison isolates

| Path | Topology | Instance identifies | Logical corners across both passes | Extra geometry beyond points |
| --- | --- | --- | ---: | --- |
| A + D2 | Indexed list | Character | 4,182,704 | Packed vertices and indices per unique mesh |
| C3 | Indexed list | Character | 4,182,704 | One shared index buffer |
| C1 | Strip | Voxel | 4,182,704 | None |
| C2 | List | Character | 6,274,056 | None |
| B | Indexed list | Voxel | 4,182,704 | One six-index quad, 12 bytes with `u16` |

Counts assume 522,838 visible voxels and two passes. They describe logical vertex work before culling and hardware reuse. All paths produce 2,091,352 triangles. None inherently reduces the number of character draws or point-buffer bindings.

**Character lookup** — The [production shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) passes Bevy's instance index to both `get_world_from_local` and `get_tag`. A custom draw with `0..1` supplies zero for every character. Start C3 with an explicit transform and pose slot per draw. Bevy's helpers would require the correct per-view mesh instance index. A pose slot alone cannot substitute for that index.

### D · Share character pose data

Keep static point buffers separate from a persistent dynamic table. Give each character a stable pose slot containing its matrices and shared settings. Test `MeshTag` with the existing material path first. For custom draws include the world transform and explicit slot selection. Keep outline settings separate and freeze independent pose data for F12.

**Benefit** — Both passes can read one pose. The grid's logical matrix data falls from 580,992 to 290,496 bytes per updated frame before other fields. A contiguous upload could avoid hundreds of material changes.

**Risk** — A shared buffer can still be expensive if recreated or rewritten unnecessarily. Measure actual uploads. Handle slot reuse, despawns, buffer growth, paused frames and simultaneous views. Independent point bindings can still prevent batching.

### E · Share point storage across models

**E1 · Pooled direct draws** — Store each cached model in a contiguous range of a shared GPU point buffer. Characters using that model share the range. Each retains its own transform, pose slot, playback time and display settings. Both passes read the same points. Keep the shared index buffer and one direct indexed draw per visible character pass.

**Benefit** — Fewer GPU point allocations and a common way to address different models. The packed point payload stays the same. Pool capacity, gaps and temporary copies can increase allocated memory. The material still binds pass settings, so count actual binding changes separately.

**Next** — Keep E1 for its shared address space and the option of indirect or multi-draw indirect submission later. [Stage 6A](#stage-6a--share-material-bindings) first moves appearance settings into the dynamic character uniform and shares the remaining Bevy material. It then tests renderer-owned bind groups with the same data and draw calls.

**Later options** — Bevy's current direct `draw_indexed` accepts an instance range for one index range. Multiple independent indexed commands in one multi-draw call use an indirect argument buffer, which the CPU can populate. [Stage 6B](#stage-6b--compare-draw-submission-options) preserves both routes for separate review.

### F · Pre-skin points with compute

Transform each visible character's retained voxel centres once per pose into a temporary GPU buffer. Let both billboard instances expand the same centres using the active camera. [Stage 7B](#stage-7b--compute-skinning) provides posed centres for direct and indirect draws.

**Benefit** — The 266-model full-detail grid could skin 562,442 points once per pose update. The two instances together use 4,499,536 logical corners. Actual shader invocation counts depend on the hardware and draw path.

**Risk** — Extra dispatches, writes, reads and synchronisation may cost more than the saved arithmetic. Budget scratch space per posed character. Culling has little opportunity to help when the whole grid is visible.

### Independent option · Compact the storage record

Stage 5 selects **point packing option D**. Store three signed 9-bit coordinates and a 5-bit bone index in one word. Keep the existing RGBA bytes in a second word. This choice concerns the immutable rest points and is independent of [option D for pose sharing](#d--share-character-pose-data). Skip the 20-byte and 16-byte investigations. Compare the 8-byte prototype directly with the 32-byte shared index buffer baseline.

| Geometry layout | Estimated cache payload |
| --- | ---: |
| Original shared meshes and 32-byte points | 43.19 MiB |
| Production A + D2 · Packed-only meshes and 32-byte points | 26.03 MiB |
| Shared index buffer · 32-byte points and 192 KiB of indices | 16.20 MiB |
| Shared index buffer · 8-byte points and 192 KiB of indices | 4.19 MiB |

Historical mesh figures used 524,847 cached points and 374,952 quads across unique 16-bit meshes. Stage 5 compares both shared index buffer layouts on the same 266-model roster, with 524,846 cached points including the initial 2,009-point single character. Estimates exclude allocator overhead, pose data, indirect commands and compute scratch space. Measure actual timings separately, since a tighter stride may reduce throughput.

## Delivery stages

```mermaid
flowchart TD
    P[Profile the original renderer] --> M[A + D2 · Production baseline]
    M --> C3[Stage 3 · Shared index buffer]
    C3 --> Q{Correct poses, outlines and captures?}
    Q -->|No| R[Diagnose or stop and review]
    Q -->|Yes| K[Checkpoint B · C3 selected as reference]
    K -.-> T[Stage 4 · Deferred comparison with A + D2]
    K --> D[Pre-Stage 5 · Make C3 permanent]
    D --> A[5.1 · Audit voxel data]
    A --> S[5.2 · Adopt 8-byte records]
    S --> R6[Pre-6 · Retire runtime hollowing]
    R6 --> B6[Verify full detail and record baseline]
    B6 --> P6[Stage 6 · Pool points with direct draws]
    S -.-> O[Independent tool · hollowrwr]
    P6 --> H[E1 · Pooled direct draws accepted]
    H --> AP[6A.1–2 · Move ownership and appearance to draws]
    AP --> CP[Pre-6A.3 · Compact the character uniform]
    CP --> AF[64-byte character uniform]
    AF --> MB[6A.3–4 · Share one Bevy material per buffer pair]
    MB --> RB{Quick baseline recorded?}
    RB -->|No| R
    RB -->|Yes| MC[6A.5 · Custom bind groups]
    MC -.-> D6[6A.6–7 · Deferred binding comparison]
    MC --> I[6B.1–2 · One render child and one two-instance draw]
    I -.-> IC[6B.3–4 · Outstanding visual and timing comparisons]
    I --> CT[6C · Shared character table with direct draws]
    CT --> SK[7B · Compute skinning with direct draws]
    SK -->|Keep compute skinning| MDI[6D · CPU indirect reference]
    MDI -->|Reuse argument layout and groups| GPU[7A · GPU culling before skinning and indirect draws]
    GPU --> COST[7A.4 · Measure and reduce submission overhead]
    COST --> PATHS[7A.5 · Remove renderer Cargo features]
    PATHS --> V[Stage 8 · Verify and decide]
    SK -.->|Direct draw reference| V
    PATHS -->|After review| VIS[7C · Voxel visibility and surface opacity]
    VIS -.-> V
    IC -.-> V
```

### Stage 1 — Profile the current renderer

- [x] Follow the [LAB BENCH skill](../../skills/benchmark-lab-bench/SKILL.md). Record revision, adapter, backend, driver, viewport, MSAA, camera, clip, rotation, hollowing and visibility. Run full and partial grids in fresh release processes.
- [x] Measure CPU animation, bounds, material changes, extraction, preparation, queueing and submission. Capture GPU pass times, draw types, instances, binding changes and vertex and fragment work where counters permit.
- [x] Compare playing, paused and a controlled frozen-pose upload test. Vary resolution and temporarily suppress outlines as separate diagnostic controls to identify fill and overdraw costs. Keep both passes enabled for acceptance.
- [x] Save commands, raw timings, traces and fixed-pose reference images under `target/voxel-rendering/<revision>/`. Distinguish instrumented captures from normal timings. Track [grid transition costs](plan_00013_lab_bench_transition_regression.md) separately.

#### Stage 1 evidence · 16 December 2026

Started from a clean `e992a54` on `feature/rendering-improvement-experiments`. Built `cargo build --release --locked --bin animatrwr`. Each Standard sample below used a fresh visible process with `--benchmark --standard --package game/vanilla`, adding `--partial-grid` only for the closer camera. Both passes enabled, sticks off, AutoNoVsync, 800 × 600, 4× MSAA, Vulkan on an RTX 5070 Ti with driver 617.42. The grid played the local `running` clip with Faces and default local transport at 150°–175°.

The [grid camera](../../../src/plugins/viewer/camera.rs) looks at (0, 27.5, 0) with a 45° vertical field of view. The full camera was at (1256.94, 1574.50, 1256.94) and the partial camera at (377.08, 491.60, 377.08). The instrumented runs recorded the physical viewport, projection, transform and visibility.

**267 spawned, 266 visible.** The full grid has 522,838 retained points. Its visible main draws account for 522,837. An independent scan of all 267 XML models reproduced the source and Faces totals. The only one-point model is `soldier_invisible`, with a transparent voxel at (0, 0, 10000). The visibility probe confirmed both children of the one-point model were culled. Keep this distinction when comparing future draw counts.

#### Uninstrumented Standard runs

Values are median / p95 milliseconds over 500 frames per state after 120 warmup frames. Cold entry is a single five-frame interval. Warm entry and exit cover ten five-frame transitions each. Runs are listed in execution order.

| Run | Playing | Paused | Cold entry | Warm entry | Exit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full 1 | 15.010 / 16.486 | 8.058 / 8.618 | 128.858 | 50.144 / 51.195 | 12.616 / 13.137 |
| Partial 1 | 11.713 / 12.828 | 5.733 / 6.287 | 116.011 | 37.800 / 41.011 | 10.967 / 12.546 |
| Partial 2 | 11.715 / 13.926 | 5.743 / 6.361 | 108.113 | 37.331 / 37.824 | 11.121 / 12.247 |
| Full 2 | 15.517 / 19.536 | 12.374 / 15.185 | 128.741 | 79.411 / 83.565 | 21.531 / 25.834 |
| Full 3 | 15.871 / 17.708 | 8.594 / 9.621 | 141.787 | 52.163 / 58.587 | 13.335 / 14.764 |
| Partial 3 | 12.049 / 13.046 | 6.221 / 7.281 | 110.850 | 40.359 / 42.064 | 12.937 / 15.386 |
| Full 4 | 15.767 / 16.612 | 8.495 / 9.267 | 133.161 | 52.390 / 54.062 | 12.991 / 14.611 |

Two of four full runs met the 16.67 ms playing p95 target. Full 2 also had unusually slow paused and transition timings. The cause is unknown. Retain it and alternate fresh baseline and candidate runs in Stage 2. All seven runs reported 267,000 playing and zero paused material modifications. Cache misses stayed at 268, with 191 meshes, 268 buffers and 45,291,456 payload bytes from first to last grid.

#### CPU and frozen-pose controls

Two Quick profiling series used an isolated copy of the application and Bevy renderer. The CPU series measured system bodies and elapsed time between ordered render sets with GPU queries off. The GPU series enabled Bevy's render diagnostics. Each series bracketed the controls with two normal full-grid runs. These are diagnostic timings, separate from Standard.

| Quick control | CPU series playing / paused ms | GPU series playing / paused ms |
| --- | ---: | ---: |
| Full grid, first | 15.94 / 8.42 | 16.44 / 9.04 |
| Force unchanged matrices into both materials | 15.93 / 16.18 | 15.88 / 16.04 |
| Full grid at 1600 × 1200 | 15.89 / 8.70 | 16.39 / 8.90 |
| Full grid with outline entities hidden | 10.31 / 5.17 | 10.48 / 5.44 |
| Partial grid | 11.86 / 6.00 | 12.13 / 6.48 |
| Full grid, last | 15.77 / 8.71 | 15.84 / 8.74 |

**The frozen pose reproduced the playing cost.** Pausing held the clip at time zero. Assigning the same matrices every frame through Bevy's normal material API raised paused modifications from zero to 133,500 over 250 frames. This exercises the full material change path. The GPU opaque pass stayed at 0.338 ms in the forced paused case. Actual transfer sizes remain a Stage 2 measurement.

| CPU scope, median ms | Playing, two runs | Paused, two runs | Paused with forced updates |
| --- | ---: | ---: | ---: |
| Evaluate skeletons | 0.137–0.145 | 0.129–0.130 | 0.133 |
| Animated bounds | 0.038–0.042 | 0.038–0.039 | 0.038 |
| Compare and update materials | 0.058–0.059 | 0.065–0.070 | 0.086 |
| Extract render world | 0.293–0.304 | 0.169–0.174 | 0.296 |
| Prepare billboard material assets | 1.927–2.003 | <0.001 | 1.990 |
| Queue phase | 0.556–0.589 | 0.018 | 0.555 |
| Prepare phase | 5.93–6.05 | 3.69–3.73 | 6.36 |
| ↳ Write phase buffers | 3.17–3.29 | 1.76–1.83 | 3.50 |
| ↳ Prepare bind groups | 2.45–2.51 | 1.63–1.65 | 2.57 |
| Render graph submission | 4.44–4.71 | 2.68–2.69 | 4.37 |

The CPU scopes use the central 220 samples per state. Render sets cover the whole view. Submission includes finishing command buffers and any waits. The main and render worlds can overlap, and the indented scopes are inside Prepare. Do not add these medians or interpret the submission interval as GPU execution time.

#### GPU and draw evidence

The Quick probe used Bevy render diagnostics for pass timestamps and pipeline statistics. It counted opaque `TrackedRenderPass` commands after redundant state changes were filtered. The medians below use frames 51–270 within each playing state, leaving room for warmup and asynchronous results. Counts refer to the main opaque pass including both billboard draws. Frame times elsewhere in the plan use the benchmark's full sample windows.

| Probe | Main / outline visible | Indirect calls | Vertex invocations | Fragment invocations | Opaque GPU ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full 1 | 266 / 266 | 532 | 4,182,696 | 301,435 | 0.339 |
| Full 2 | 266 / 266 | 532 | 4,182,696 | 302,944 | 0.339 |
| Partial | 171 / 171 | 342 | 2,688,368 | 1,273,640 | 0.214 |
| Full at 1600 × 1200 | 266 / 266 | 532 | 4,182,696 | 1,040,261 | 0.322 |
| Full without outline draws | 266 / 0 | 266 | 2,091,348 | 214,526 | 0.169 |

Each full frame set one opaque pipeline, bound groups 0–2 once each and changed material group 3 **532 times**. All 532 calls used `multi_draw_indexed_indirect_count`, each with a maximum of one command. The visible pass count and 2,091,348 clipper invocations match one character instance per visible pass. The probe did not read back indirect arguments. Partial visibility varied with the pose, from 170–172 main and 170–173 outline entities.

Bevy's GPU uniform allocation and bin unpacking spans measured 0.87–0.88 ms and 0.82 ms respectively in the full grid. Both approximately halved with the outline hidden. These timings include work outside the opaque pass. Increasing pixel count fourfold raised fragment invocations substantially without a corresponding frame-time increase. Hiding outlines also removes queue and draw work, so its improvement cannot be attributed solely to fill rate. Both outline materials and their updates remained in the test.

#### Evidence and recommendation

[Local evidence](../../../target/voxel-rendering/e992a54) includes [commands](../../../target/voxel-rendering/e992a54/commands.txt), [all run timings](../../../target/voxel-rendering/e992a54/runs.tsv), [counter summaries](../../../target/voxel-rendering/e992a54/summary.csv), per-run logs, raw probe CSVs and the profiling source. The four inspected Photographrwr references use full-detail vanilla `soldier_agent_female` and `soldier_cowboy_pink`, `running` at 0.35 s, yaw 0° and 45°, pitch 15°, 640 × 640, default framing and local transport. All four have clear margins, opaque pixels and fractional alpha. The directory is ignored and can be regenerated after cleanup using the settings above.

**Checkpoint A · Recommendation for review** — Start with **D**. Move per-frame matrices out of the two material assets and let both passes read a persistent pose slot. Compare against the same frozen-pose control and monitor material preparation, phase buffers, bind groups and submission. The controlled slowdown follows material updates even when the pose stays fixed. The measurements do not predict how much of it D will recover. Try **A** separately for memory and cold entry. If many single-command batches remain expensive, compare shared bindings and a custom draw. Defer compute skinning and fragment changes.

### Stage 2 — Isolate material and mesh costs

- [x] Test D against the unchanged baseline. Count pose updates, actual bytes uploaded, material changes and paused writes. Confirm independent playback, transforms and snapshot poses.
- [x] Test A separately against the same baseline, including plugin hosts with prepass and shadows enabled. Verify animated culling, cache payload and cold entry time.
- [x] Keep isolated results before combining improvements. Decide whether the remaining cost justifies a custom draw.

#### D2 · One shared pose buffer

At `dfb0f22` the prototype used `cargo dev --features shared-poses` and the reference used `cargo dev`. D1 would give every character a buffer. D3 would split the table into fixed-size pages. D2 uses one table per world. Every character retains its own player, clip, clock, blend and rig. Sharing the storage never requires characters to have matching poses.

- [x] Keep the two materials, point buffer, geometry and world transforms. Use one stable slot per live character and its index as the mesh tag for both draws.
- [x] Verify buffer growth, slot reuse, independent animation, debug settings, frozen F12 poses and Photographrwr output.
- [x] Compare matched release runs with synchronised playback and with a deterministic mix of clips, phases and speeds. Repeat the frozen-pose control and measure GPU buffer writes.

#### D2 results · Based on `e992a54`

The [pose table](../../../crates/bevy_voxel_anim/src/poses.rs) holds one 17-matrix row per character. Both draws use the same row via `get_tag(instance_index)`. Point data, geometry and world transforms follow the original paths. F12 copies one row into a separate frozen buffer. The public material gained a storage binding, its uniform lost `bones` and both render children reserve `MeshTag`. The prototype kept the old material layout as its control.

Fresh 800 × 600 vanilla runs used the Stage 1 settings. The Standard values below are the median of three run results per build, alternating order across pairs. The partial view has one pair. Each row uses milliseconds.

| Standard | Playing median / p95 | Paused median / p95 | First entry | Warm entry / exit medians |
| --- | ---: | ---: | ---: | ---: |
| Original | 15.530 / 17.402 | 8.416 / 9.425 | 130.233 | 51.625 / 12.908 |
| D2 | 8.171 / 8.946 | 8.049 / 8.986 | 106.000 | 51.085 / 13.091 |
| Partial original | 11.543 / 13.354 | 5.797 / 6.408 | 113.061 | 37.630 / 11.286 |
| Partial D2 | 5.920 / 6.919 | 5.581 / 6.145 | 91.844 | 36.948 / 11.272 |

Full-grid playing p95 ranged from 17.122 to 18.142 ms originally and 8.620 to 9.481 ms with D2. All three D2 runs met the 16.67 ms goal. Pose-driven material modifications fell from 267,000 to zero over 500 frames. Both builds reported zero while paused. The geometry cache still held 45,291,456 payload bytes, excluding dynamic pose storage.

**Independent animation** — Two instrumented Quick pairs cycled eight looping clips across the grid, staggered the start times and used eleven speeds from 0.75× to 1.25×. The probe confirmed eight clips and 267 distinct clocks during playback. Playing median / p95 went from 14.859 / 17.749 and 15.527 / 19.676 ms to 7.969 / 8.723 and 8.160 / 8.889 ms. A keyboard event aborted one D2 attempt. The replacement ran in a fresh process. The benchmark's regular header still names `running` in the local probes. See the `Actual grid clips` log lines for the measured workload.

**Transport and timing** — The local Quick probe recorded the byte count at Bevy's storage-buffer queue write. All five D2 probes wrote 290,496 bytes once per playing frame over the central 220 samples. No steady-state reallocation occurred. A normal pause produced no pose writes. Forcing identical matrices through the original materials raised paused median frame time to 15.217 ms. Forcing the D2 table to upload every paused frame gave 7.963 ms. The 580,992-byte original figure is the logical matrix payload across both passes. It excludes other uniforms and does not measure driver transfers.

| Quick probe · playing median | Original | D2 |
| --- | ---: | ---: |
| Material asset preparation | 1.874 ms | <0.001 ms |
| Queue phase | 0.524 ms | 0.018 ms |
| Write phase buffers | 3.047 ms | 1.670 ms |
| Prepare bind groups | 2.332 ms | 1.537 ms |
| Submission | 4.242 ms | 2.537 ms |
| Opaque GPU pass · separate timestamp run | 0.333 ms | 0.365 ms |
| Visible main / outline draws | 266 / 266 | 266 / 266 |
| Indirect calls / group 3 changes | 532 / 532 | 532 / 532 |

CPU scopes can overlap. The small increase in opaque GPU time is from one pair. The speedup follows reduced material processing with unchanged draw counts. D2 still uploads every row up to the highest allocated slot if even one pose changes. Vacant slots are reused and the table resets when the last live character despawns. With 267 rows the GPU reserves 512 slots (544 KiB). Check sparse scenes and device binding limits before adopting the approach for much larger populations.

**Verification** — Four Stage 1 Photographrwr images and eight viewer captures matched byte for byte. For the latter, a local copy of `outline_references` fixed each player's clip and time using the mixed workload before taking the grid, overlap, distance and angle views. The [playback tests](../../../crates/bevy_voxel_anim/tests/playback.rs) exercise independent phases on shared geometry, both tags, transforms, growth, recycling the middle slot, resetting the table, bounds, cross-fades, skinning bypass and bone colours. Workspace tests passed in both configurations (217 default, 218 D2), plus ten installed-content and GPU tests on D2, including F12 during continued playback. Formatting and strict workspace Clippy passed for both configurations.

[Local evidence](../../../target/voxel-rendering/e992a54/d2) includes the [run order](../../../target/voxel-rendering/e992a54/d2/commands.txt), [timings](../../../target/voxel-rendering/e992a54/d2/timings.tsv), source for the probes and mixed captures, logs, CSVs and PNG pairs. The profiling changes are confined to this ignored directory. D2 met the frame-time target with Bevy materials. A was then tested independently for geometry savings.

#### A · Compact billboard mesh

- [x] Trace mesh preparation, vertex specialisation, bounds, prepass and shadows.
- [x] Add `compact-mesh` independently of `shared-poses`. Keep the packed word at location 1 and both index widths.
- [x] Check actual vertex data and payload, animated bounds, plugin hosts with prepass and shadows, F12 and reference images.
- [x] Measure all four configurations, including cache reuse, cold entry and partial-grid behaviour.

Bevy 0.20.1 derives vertex count and stride from the mesh attributes. Its mesh pipeline defines `VERTEX_POSITIONS` when positions exist (`bevy_pbr/src/render/mesh.rs:3403`). The prototype followed that definition. The permanent shader accepts only the packed attribute and the instance index. The voxel material skips Bevy's prepass and shadow queues (`prepass/mod.rs:1126` and `render/light.rs:2556`). The regular colour and outline draws still write depth. Both draws use `NoAutoAabb` and [posed bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) derived from source points.

#### A verification · Based on `dfb0f22`

At `14580b2` the prototype used `cargo dev --features compact-mesh` for A alone and `cargo dev --features compact-mesh,shared-poses` for A with D2. The original layout was still available at that revision. See the [migration guide](../../../docs/workspace-migration.md#upgrade-bevy_voxel_anim-to-020) for the permanent layout.

The mesh tests at `14580b2` checked the four packed words for a complete quad, the vertex stride, material pass settings and actual mesh byte counts for 16,384 and 16,385 voxels. The compact layout uses 60 bytes per voxel with 16-bit indices and 72 with 32-bit indices, including 32 bytes of point data. The [bounds tests](../../../crates/bevy_voxel_anim/tests/playback.rs) continue to check the shader inputs across animation, cross-fades and skinning bypass.

Each compact configuration matched all four Photographrwr references and all eight mixed-animation viewer views byte for byte. A second set of eight viewer views enabled depth and normal prepasses, a directional light with shadow maps, a floor and a cuboid using Bevy's standard material. Both compact configurations matched the original host captures byte for byte. The mixed grid had 152 of 534 billboard entities visible in the normal scene and 160 in the host scene across builds. These are Bevy visibility counts across views, including the light. This verifies coexistence with the host's passes. It does not establish that the original placeholder geometry produced useful voxel shadows.

**Cache payload** — The 191 unique meshes represent 374,952 quads. Removing 48 bytes from each saves 17,997,696 bytes (17.16 MiB). The first and last full grid cache reports fall from 45,291,456 to 27,293,760 bytes (43.19 to 26.03 MiB, **39.74%**). A standalone 16-bit mesh with one point buffer saves 44.44%. The catalogue percentage is smaller because multiple point buffers can use one mesh. These are payload counts. GPU allocator overhead, process memory and the dynamic pose buffer are outside this measure.

**Checks** — `cargo fmt --all --check` passed. Locked workspace tests and strict all-target Clippy passed with no features, each experimental feature alone and both together. Tests passed in each configuration (218 original, 218 A, 219 D2 and 219 combined). Both compact builds passed the ten additional ignored application tests for installed assets and GPU capture, including F12.

#### A and D2 · Matched Standard measurements

The two retained uninstrumented release binaries from the D2 comparison served as controls. Built A and A + D2 from the working tree based on `dfb0f22`. Ran all four again in fresh processes using `--benchmark --package game/vanilla --standard`, 800 × 600, AutoNoVsync, 4× MSAA, Faces, local transport 150–175°, no sticks. The adapter was an RTX 5070 Ti, Vulkan, NVIDIA 617.42. Each run sampled 500 playing and 500 paused frames and ten transitions. The table gives medians of the three full-grid results per build in milliseconds. The p95 range spans the three individual playing p95s.

| Build | Playing median / p95 | Playing p95 range | Paused median / p95 | First entry | Warm entry / exit medians |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original | 15.870 / 17.322 | 17.248–17.378 | 8.349 / 9.150 | 131.642 | 51.849 / 12.882 |
| A | 16.004 / 17.576 | 17.203–18.091 | 8.476 / 9.586 | 112.194 | 51.022 / 12.832 |
| D2 | 8.295 / 9.112 | 9.050–9.199 | 8.099 / 8.931 | 105.640 | 52.094 / 13.145 |
| A + D2 | 8.419 / 9.290 | 8.586–13.874 | 7.994 / 8.844 | 89.462 | 51.767 / 12.833 |

Adding A reduced median first entry by 19.448 ms on the original path and 16.178 ms on D2. Warm transitions changed little. There was no repeatable playback speedup from A. The combined build's first run had a slower 13.874 ms playing p95. The cause is unknown and that run remains in the results. All six runs with shared poses met the 16.67 ms target.

One additional Standard run per build used `--partial-grid`. The smaller sample supports a culling check only.

| Partial grid | Playing median / p95 | Paused median / p95 | First entry |
| --- | ---: | ---: | ---: |
| Original | 12.006 / 12.855 | 5.897 / 6.510 | 113.659 |
| A | 12.017 / 13.100 | 6.307 / 7.470 | 93.923 |
| D2 | 5.815 / 6.436 | 5.592 / 6.204 | 93.861 |
| A + D2 | 5.956 / 6.614 | 5.913 / 6.652 | 70.487 |

All 16 runs retained the same cache counts between first and last grid (268 misses, 191 meshes, 268 point buffers and 522,838 retained voxels across 267 characters). See the [run order](../../../target/voxel-rendering/dfb0f22/commands.txt), [individual measurements](../../../target/voxel-rendering/dfb0f22/results.tsv) and [local verification files](../../../target/voxel-rendering/dfb0f22).

#### Production renderer · A + D2

- [x] Make compact billboard geometry and the shared pose table the only rendering path.
- [x] Remove both feature flags, legacy uniforms, placeholder positions and shader branches.
- [x] Update the README and [migration notes](../../../docs/workspace-migration.md#upgrade-bevy_voxel_anim-to-020).
- [x] Verify standalone playback, workspace checks, reference images, F12 and Standard LAB BENCH.
- [x] Bump `bevy_voxel_anim` from 0.1.2 to 0.2.0 for the breaking material and mesh changes. Leave the application and other libraries unchanged.

**Verification on the working tree based on `14580b2`** — Formatting, locked workspace checks, strict all-target Clippy, 219 workspace tests, ten additional installed-content and GPU tests, and plugin rustdoc passed. The standalone `cargo run -p bevy_voxel_anim --example playback --locked` completed 20 steps. F12 preserved the frozen pose during playback. Four Photographrwr images matched the Stage 1 references byte for byte. Eight mixed viewer images and eight prepass and shadow host images matched the combined prototype byte for byte.

Repeated the above Standard settings in fresh processes, alternating the retained A + D2 executable and the new release build without feature flags. Full-grid results are medians of three runs per build. Partial-grid results are one run each. All times are in milliseconds.

| Build and view | Playing median / p95 | Paused median / p95 | First entry | Warm entry / exit medians |
| --- | ---: | ---: | ---: | ---: |
| A + D2 prototype · full | 8.347 / 9.125 | 8.575 / 9.516 | 89.296 | 53.201 / 13.772 |
| 0.2.0 · full | 8.762 / 9.751 | 8.111 / 8.966 | 92.928 | 51.886 / 13.039 |
| A + D2 prototype · partial | 6.090 / 7.116 | 5.816 / 6.601 | 76.832 | 38.482 / 12.005 |
| 0.2.0 · partial | 5.959 / 6.817 | 5.840 / 6.767 | 72.607 | 40.628 / 12.609 |

Full-grid playing p95 ranged from 9.108 to 9.589 ms for the prototype and 9.105 to 9.926 ms for 0.2.0. The latter median was 0.626 ms slower. The ranges overlap and the partial-grid ordering reversed. All runs met the 16.67 ms target, retained 27,293,760 bytes of cached geometry and reported zero playing and paused material writes. See [run order](../../../target/voxel-rendering/14580b2/commands.txt), [individual results](../../../target/voxel-rendering/14580b2/results.tsv) and [local evidence](../../../target/voxel-rendering/14580b2).

**Next experiment** — Prototype C3 only. Keep point-record compression separate until Checkpoint B.

### Stage 3 — Prototype a custom opaque draw

#### 3.1 · Establish the draw and character lookup

- [x] Trace extraction, preparation, queuing and draw commands in Bevy 0.20.1's [custom phase item](https://bevy.org/examples/shaders/custom-phase-item/) and [instancing](https://bevy.org/examples/shaders/custom-shader-instancing/) examples. Use the first example's per-view `NonMesh` queue and the second's view bindings. Leave camera-wide indirect drawing and frustum culling enabled.
- [x] Keep A + D2 as the ordinary build. Select the experimental draw with `--features c3`.
- [x] Identify the current mesh dependencies. [Spawn and F5](../../../crates/bevy_voxel_anim/src/spawn.rs) assign meshes to both passes. [F12](../../../crates/bevy_voxel_anim/src/snapshot.rs) validates the shared mesh and freezes a separate pose at slot zero. [Photographrwr](../../../src/plugins/photographrwr/capture.rs) waits for the GPU mesh and both material pipelines. Skeleton overlays use a separate mesh and still need those checks.
- [x] Reuse `Opaque3d`, the camera, depth target, MSAA, animated bounds and per-view culling. Preserve indirect drawing for unrelated objects.
- [x] Preserve point and pose bindings, skinning, colour, outline and depth logic. Keep per-frame poses out of material assets.

**3.1 · Draw contract** — The [C3 draw](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) uses the existing mesh's index range with a zero base vertex. The shader reads the packed word from `vertex_index`. No vertex buffer is bound. The compact meshes still occupy cache space until 3.2. Group 2 supplies the render child's world transform and pose slot through a dynamic uniform. Group 3 keeps the existing material, point and pose bindings. Both paths share the [billboard shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl).

**Initial check** — Four [Photographrwr images](../../../target/voxel-rendering/300dcb5) matched the A + D2 references byte for byte. Used `cargo build --locked --features c3 --bin animatrwr`, vanilla `soldier_agent_female` and `soldier_cowboy_pink`, `running` at 0.35 s, 640 × 640, pitch 15°, yaw 0° and 45°. Capture checks the queued opaque pipeline for custom draws and still waits for the current mesh and point buffer.

**Mixed scenes** — Eight [viewer captures](../../../target/voxel-rendering/300dcb5/c3-shots) and eight [host captures](../../../target/voxel-rendering/300dcb5/c3-host-shots) matched the production references byte for byte at 800 × 600 with 4× MSAA. Used the [Stage 2 fixture](../../../target/voxel-rendering/dfb0f22/reference.rs) with 267 independently posed characters, overlapping pairs and moving cameras. The host includes standard materials, depth and normal prepasses and a shadow-casting light.

The grid reported 152/534 visible draw children for both paths in the ordinary viewer. With the host light, A + D2 reported 160 and C3 reported 152. Bevy 0.20.1's directional light visibility query selects `Mesh3d` and marks entities visible across views (`bevy_light/src/lib.rs:368,506`). C3 uses a separate visibility class. The extra eight light-visible children have no effect on the camera image. Neither path submits voxel shadow draws.

**Checks on the working tree based on `300dcb5`** — Formatting, strict workspace Clippy for all targets and locked workspace tests passed (219 default, 220 with C3). Five additional Photographrwr GPU tests and the F12 playback test passed with C3. The default headless capture smoke test also passed. At `569c0b0`, `cargo dev` selected A + D2 and `cargo dev --features c3` selected the direct draw. No performance claims at this stage. Include the per-draw uniform upload, even on paused frames, in Stage 4.

#### 3.2 · Implement the C3 buffer and draw

- [x] Remove per-model mesh construction from C3. Carry the retained count through the cache, render children, F5 and F12. Check that the default path still supplies its mesh ID to Photographrwr.
- [x] Build one prefix-addressable index buffer per render device. Start at 16,384 quads with `u16`. Record capacity, bytes, allocations and any growth. Use the same allocation across characters, cameras and both passes.
- [x] Skip empty draws. Check `6 * n`, the largest vertex index and the device's buffer limit before allocation or submission. Bind from index zero and force base vertex zero. Test the first and last quad for 1, 16,383, 16,384 and 16,385 points. Verify 65,535 is usable in the indexed triangle list.
- [x] Grow to `u32` when necessary. Alternate small and large models in one frame and across despawns, F5 switches and catalogue changes. Check stale bindings, in-flight resources and unnecessary rebuilds.

**3.2 · Allocation policy** — The [render device resource](../../../crates/bevy_animated_pointclouds/src/render/shared_index_buffer.rs) allocates on the first non-empty draw. Preparation picks the largest required prefix across visible children before any camera renders. It rounds larger requests up to a power of two within the device and draw limits, retaining capacity until device replacement. Each draw binds the current buffer from byte zero and calls `draw_indexed(0..6*n, 0, 0..1)`. The old handle drops after the replacement is ready so wgpu can finish any in-flight work.

| GPU test on the working tree based on `2de7419` | Format | Capacity in quads | Buffer bytes | Cumulative allocations |
| --- | --- | ---: | ---: | ---: |
| One-point character alongside 16,384 points | `u16` | 16,384 | 196,608 | 1 |
| Replace the second character with 16,385 points | `u32` | 32,768 | 786,432 | 2 |
| Switch to Faces, restore full detail, respawn at 16,384 | `u32` | 32,768 | 786,432 | 2 |

The [windowless GPU test](../../../tests/shared_index_buffer.rs) shows only the final quad of each character. Both complete 24 × 24 coloured squares survived all five captures, including the triangle using index 65,535. Run `cargo test --locked --test shared_index_buffer -- --ignored --nocapture`. The [allocation log](../../../target/voxel-rendering/2de7419/growth-2.log) shows two uploads. The old and new index payloads together total 960 KiB during replacement. This excludes temporary CPU data and driver overhead.

**Catalogue changes** — A [Photographrwr export](../../../target/voxel-rendering/2de7419/sequence.log) visited synthetic models with 1, 16,383, 16,384, 16,385, 1, 16,385 and 16,384 points in that order. Only the last quad was in view. All [seven PNGs](../../../target/voxel-rendering/2de7419/sequence) were byte-identical and showed the complete outlined square. The cache held at most one geometry. The device grew its buffer once, on model four, and reused it for the remaining models.

**Checks on the working tree based on `2de7419`** — Formatting, strict all-target workspace Clippy and locked workspace tests passed in both configurations (219 default, 222 with C3). The default headless capture smoke test and [ten additional C3 checks](../../../target/voxel-rendering/2de7419/installed-c3.log) passed, including F12, Photographrwr, the installed grid and ten package switching cycles. Four 640 × 640 C3 captures of the female agent and pink cowboy running at 0.35 s, yaw 0° and 45°, pitch 15°, matched the reference PNGs byte for byte. Full parity checks remain in 3.3 and timings in Stage 4.

#### 3.3 · Prove visual and playback parity

- [x] Start with one character, then two copies of the same model with different transforms, clocks and pose slots. Despawn one and reuse its slot. Verify both passes on each survivor. Include a non-zero pose slot and a deliberately different character draw order.
- [x] Compare fixed-pose and mixed-animation images with A + D2. Check winding, the shared diagonal, depth bias, bone colours, skinning bypass and per-view culling. Confirm that memory accounting excludes any retired mesh allocations and counts the shared buffer once.
- [x] Establish a GPU readiness signal for [Photographrwr](../../../src/plugins/photographrwr/capture.rs). Preserve [F12 snapshots](../../../crates/bevy_voxel_anim/src/snapshot.rs) while the live character continues playing or despawns.

**Pose lookup** — The [two-camera fixture](../../../target/voxel-rendering/f71b99b/verify_pose_pair.rs) used the bundled 29-point arm twice. The left arm at X = −4 started in slot 0 at 0 s. The right arm at X = 4 used slot 1 at 1 s. Removing the left arm and respawning it at 0.5 s reused slot 0. The right arm stayed pixel-identical throughout. Each active arm showed both solid colour and black outline.

The fixture split the C3 opaque bin into individual draws immediately before submission, then restored the bin. Both [ascending](../../../target/voxel-rendering/f71b99b/c3-pair.log) and [descending](../../../target/voxel-rendering/f71b99b/reverse-pair.log) entity order matched all 16 [A + D2 PNGs](../../../target/voxel-rendering/f71b99b/default-pair) byte for byte. This exercises the render child's dynamic uniform offset independently of the slot, pass and submission order. The two pose clocks were held at fixed samples for comparison.

**Per-view culling** — The [opaque phase trace](../../../target/voxel-rendering/f71b99b/views.log) showed four draws in the wide camera and only the selected arm's two passes in the narrow camera. Moving the narrow camera left and back changed those IDs correctly. All eight narrow images matched the corresponding half of the wide image pixel for pixel, including the empty view, [bone colours](../../../target/voxel-rendering/f71b99b/c3-pair/bone-0.png) and [skinning bypass](../../../target/voxel-rendering/f71b99b/c3-pair/bypass-0.png). The filled squares and 3.2 boundary test showed both triangles with no diagonal gap.

**Mixed scenes · working tree based on `f71b99b`** — Rebuilt the [viewer fixture](../../../target/voxel-rendering/f71b99b/reference.rs) in both configurations. All eight [C3 viewer PNGs](../../../target/voxel-rendering/f71b99b/final-shots) and eight [C3 host PNGs](../../../target/voxel-rendering/f71b99b/final-host-shots) matched their respective [viewer](../../../target/voxel-rendering/f71b99b/default-shots) and [host](../../../target/voxel-rendering/f71b99b/default-host-shots) references byte for byte. These cover 267 independently posed players, a partial grid, both overlap orders and five camera angles or distances at 800 × 600 with 4× MSAA. The host still reports the eight extra light-visible A + D2 children described in 3.1.

| Cache after grid entry | Variants | Retained points | Billboard meshes built | Shared index bytes | Geometry payload |
| --- | ---: | ---: | ---: | ---: | ---: |
| [A + D2](../../../target/voxel-rendering/f71b99b/default-check.log) | 268 | 524,847 | 191 | 0 | 27,293,760 B |
| [C3](../../../target/voxel-rendering/f71b99b/final-check.log) | 268 | 524,847 | 0 | 196,608 | 16,991,712 B |

C3 accounts for exactly `524,847 × 32 + 16,384 × 6 × 2` bytes across both passes. This is cached geometry only. Pose and character uniforms, staging allocations and driver overhead are separate.

**Capture readiness** — A queued C3 pass can still skip drawing if a binding is unavailable. [BillboardCapture](../../../crates/bevy_voxel_anim/src/snapshot.rs) records each requested entity on the capture camera only after [draw_indexed](../../../crates/bevy_animated_pointclouds/src/render/mod.rs). Extraction checks that both passes ran in the same frame for the current pair and resets the record for the next frame. The extra ready frame and asynchronous readback still apply. This confirms command recording. GPU completion is established by readback. Ordinary mesh and skeleton draws retain their mesh and material pipeline checks.

**Photographrwr** — With `game/vanilla` and local `running`, the four 640 × 640 stills from 3.1 matched again. All 17 frames of [the C3 sequence](../../../target/voxel-rendering/f71b99b/c3-moving) were distinct and byte-identical to their [A + D2 counterparts](../../../target/voxel-rendering/f71b99b/default-moving). Used `soldier_agent_female`, 384 × 384, yaw 45°, pitch 15° and 30 FPS. The [seven-model export](../../../target/voxel-rendering/f71b99b/catalog.log) matched the 3.2 images across camera reuse and index growth.

**F12** — The [extended test](../../../src/plugins/viewer/photo.rs) took three 320 × 240 shots of the embedded character at the same pose. The reference had UI and sticks enabled. The live player resumed during the second capture and despawned during the third. Within each build all three transparent PNGs matched byte for byte and the frozen draws and camera were released.

**Automated checks** — On the working tree based on `f71b99b`, locked workspace tests passed for [A + D2](../../../target/voxel-rendering/f71b99b/workspace-default.log) (220) and [C3](../../../target/voxel-rendering/f71b99b/workspace-c3.log) (223). Formatting and strict all-target workspace Clippy passed. Both builds passed five additional Photographrwr GPU tests and F12. C3 also passed the index growth test. These checks used Vulkan on the RTX 5070 Ti, driver 617.42. No GPU validation errors were observed.

**Stage 3 exit** — All three checks passed on the tested adapter. The host visibility counter difference persists without a corresponding pixel difference. Both paths omit voxel shadow and prepass draws.

**Checkpoint B · Decision recorded** — Adopt C3 as the reference renderer and proceed directly to making it permanent. Carry forward the [Stage 3 results](#stage-3--prototype-a-custom-opaque-draw) through `569c0b0`. Rerun only affected checks if a renderer change or regression calls those results into question.

### Stage 4 — Compare billboard strategies

**Deferred** — This comparison can be revisited independently of Stage 5. Build both configurations from `569c0b0` to isolate the draw strategy. Report whether C3 meets the 16.67 ms full-grid playing p95 target alongside the measured differences in cold entry and playback.

- [ ] Use the measured cached geometry totals of 26.03 MiB for A + D2 and 16.20 MiB for C3. Account separately for character records, staging buffers and any other retained allocations.
- [ ] Match the benchmark workloads across both builds. Keep point order, 32-byte records, pose upload policy, transforms, cameras, MSAA and passes identical. Include all 267 models, repeated models with independent playback, the mixed workload and partial-grid culling.
- [ ] Measure actual vertex invocations, opaque GPU time, CPU preparation and submission, draw and bind group counts, allocations, cold entry, warm transitions and playing and paused median and p95. Separate diagnostic probes from normal timings. Compare fresh release processes in alternating order and record variation.

### Pre-Stage 5 — Make the shared index buffer permanent

- [x] Make the shared indexed draw the standard path for the viewer, LAB BENCH, Photographrwr and standalone plugin users. Remove the experimental `c3` feature gates from the application and plugin.
- [x] Retire the compact billboard mesh path and its shader branch. Audit public mesh helpers, cache statistics and snapshot APIs before removing or migrating them. Preserve ordinary meshes used by skeleton overlays and host scenes.
- [x] Keep the 32-byte point layout, D2 pose slots, both billboard passes, per-view culling, index growth and capture readiness unchanged. Update the migration guide, build instructions and tests for the permanent path.
- [x] Verify the ordinary build with formatting, locked workspace checks, tests and strict Clippy. Confirm `cargo dev` uses the shared buffer without renderer flags. Record the resulting revision as the Stage 5 reference.

**Acceptance** — The standard build draws voxel characters from one shared index buffer per render device and creates no per-model billboard meshes. Point packing remains a separate change.

**Renderer reference** — `c9ea40c` on `main`, the squash merge of `0bfba6d`, introduced the permanent renderer. For Stage 5 use `c7132db` with the [revised roster](#vanilla-placeholder-decision) with [32-byte point records](../../../crates/bevy_voxel_anim/src/point_buffer.rs). The [migration guide](../../../docs/workspace-migration.md#shared-index-buffer) covers the retired mesh APIs and cache counters.

**Verification** — [Local logs](../../../target/voxel-rendering/d4b49fc) cover the following checks.

- Formatting, locked all-target workspace and standalone plugin checks, strict workspace Clippy, documentation and 220 workspace tests passed.
- The installed catalogue and grid test passed with 267 candidates. The GPU growth test verified the change from 16,384 quads with 16-bit indices (192 KiB) to 32,768 with 32-bit indices (768 KiB), including hollowing and respawn.
- The F12 regression and five Photographrwr tests passed. A headless `cargo dev --locked -- --render` of `soldier_agent_female` running at 0.35 s, yaw 45° and pitch 15°, allocated one 192 KiB buffer. The [640 × 640 PNG](../../../target/voxel-rendering/d4b49fc/agent-final.png) matched the [Stage 3 reference](../../../target/voxel-rendering/f71b99b/c3-soldier_agent_female-45.png) byte for byte.

### Stage 5 — Compact point records

**Coordinate contract** — Every rest-space voxel coordinate supplied to `bevy_voxel_anim` must be a signed integer in `-256..256` (−256 through +255 inclusive). Nine bits provide 512 values. Including +256 would require 513. This is an intentional breaking API change for callers constructing models directly. Keep skeleton particles, animation samples, skinning and world transforms in floating point.

#### 5.1 — Audit voxel data

- [x] Scan vanilla, the embedded model and available game, Workshop and custom packages. Record the roots, package and model counts, skipped files and reasons. Distinguish raw [XML voxels](../../../crates/rwr_data/src/xml.rs) from points retained by the [Bevy model loader](../../../crates/bevy_rwr_assets/src/model.rs) before hollowing.
- [x] Report per-axis minima and maxima, counts outside `-256..256`, bone index ranges and alpha usage. List affected packages, models, voxel indices and example values. Identify whether any currently renderable model would be rejected.
- [x] Audit direct [`VoxelPoint`](../../../crates/bevy_rwr_assets/src/lib.rs) construction in the workspace, including tests and examples. Identify fractional positions and out-of-range integers separately. XML coordinates already use `i32`.

**Acceptance** — Record coverage and compatibility findings before changing the API. Review any affected content explicitly. Never silently clamp, round, wrap, recenter or drop offending points.

##### Audit results · `6894fa1` · 16 December 2026

**One model would fail the new contract.** Vanilla's `models/soldier_invisible.xml` has exactly one voxel. Source index 0 is at **(0, 0, 10000)**, bound to bone 16 with alpha 0. The loader retains it. Both hollowing filters preserve a single point. It is the only out-of-range coordinate and the only non-opaque voxel across all scanned model files.

Built the workspace libraries with `cargo build --workspace --lib --locked`. A [local audit tool](../../../target/voxel-rendering/6894fa1/audit/audit.rs) used `PackageIndex::scan_models`, `ModelXml` and `parse_voxel_model`. It checked every retained position, alpha, bone and point count against first bindings in source order before hollowing. All candidates parsed. The ranges below apply to both raw and retained points.

| Source | Packages | Models | Raw voxels | Retained | X | Y | Z |
| --- | ---: | ---: | ---: | ---: | --- | --- | --- |
| Vanilla | 1 | 267 | 562,448 | 562,443 | −30…34 | 0…69 | −29…10,000 |
| Other game packages | 23 | 371 | 760,970 | 760,970 | −32…30 | 0…63 | −11…8 |
| Workshop | 2 | 184 | 738,914 | 738,914 | −58…82 | −2…111 | −44…20 |
| **Installed** | **26** | **822** | **2,062,332** | **2,062,327** | **−58…82** | **−2…111** | **−44…10,000** |
| Local authoring experiments | 9 | 1 | 2,071 | 2,071 | −24…32 | 0…55 | −14…14 |
| Embedded Christmas agent | — | 1 | 2,009 | 2,009 | −24…34 | 0…57 | −4…4 |
| Additional `agent.model` and example `arm.model` | — | 2 | 2,038 | 2,038 | −24…34 | 0…57 | −4…4 |

- **Coverage** — Under `C:\Program Files (x86)\Steam\steamapps\`, scanned `common\RunningWithRifles\media\packages` and `workshop\content\270150`. Workshop item `2263465540` supplied all 184 characters. Item `784538402` supplied none. The eight local `packages/` roots under `experiments/animation-authoring/` supplied one model, `ranch/models/cowboy_lasso.xml`. No external custom roots were specified.
- **Discovery** — Of 1,678 installed XML files, 846 lacked skeleton sticks and 10 had other roots. Discovery also skipped 1,167 meshes and four other files. Local roots added ten XML files, nine with other roots. There were no unreadable XML files. Counts cover character candidates, excluding static scenery and animation libraries.
- **Bindings and ranges** — Raw binding indices and retained bones spanned 0–16. Five unbound vanilla voxels were omitted. No first bindings exceeded the bone limit. First assignments won over 142 duplicate references (two vanilla, 140 Workshop). Across all 826 model files, **2,068,444 of 2,068,445 retained points** fit. Excluding the single exception, Z spans −44…23. No X or Y value failed.
- **Compatibility** — `--check-all-packages` accepted all 267 vanilla, 217 WW2 Base and 184 Running from Exterminatus characters. Seventeen packages had no characters. The six requiring a library passed `--check-package` with explicit pairings. Used `game/ww2_base` for `ww2_undead` and `game/vanilla` for the other five. All 822 installed candidates therefore have a working pairing today.

**Direct callers** — The loader is the only production constructor in the workspace. Its public [`VoxelModelAsset::from_model`](../../../crates/bevy_rwr_assets/src/model.rs#L35) currently returns `Self` and will need a fallible conversion. The [point buffer](../../../crates/bevy_voxel_anim/src/point_buffer.rs#L59) and [shared index buffer](../../../tests/shared_index_buffer.rs#L23) fixtures already fit. No example constructs fractional voxels directly.

| Test location | Values outside the proposed contract | Proposed migration |
| --- | --- | --- |
| [Bounds](../../../crates/bevy_voxel_anim/src/bounds.rs#L198) | Fractional Z of 2.5 | Use an integer rest point and retain fractional motion through transforms. |
| [Hollowing](https://github.com/david-wm-sanders/animatrwr/blob/1256e24db9d460bbb852648b869e316109cb42b6/crates/bevy_voxel_anim/src/point_cloud.rs#L172) | Fractional X of 0.5, non-finite NaN and +∞, out-of-range integers 1,000,000 and 16,777,216 | Move rejection coverage to the input boundary. Retain a sparse but valid grid test for the allocation guard. |

[Local evidence](../../../target/voxel-rendering/6894fa1/audit) includes [roots](../../../target/voxel-rendering/6894fa1/audit/roots.txt), [scan counts](../../../target/voxel-rendering/6894fa1/audit/packages.tsv), [model counts](../../../target/voxel-rendering/6894fa1/audit/models.tsv), [extrema](../../../target/voxel-rendering/6894fa1/audit/stats.tsv), [bone and alpha counts](../../../target/voxel-rendering/6894fa1/audit/hist.tsv), [exceptions](../../../target/voxel-rendering/6894fa1/audit/outside.tsv), [batch checks](../../../target/voxel-rendering/6894fa1/audit/catalogue.txt) and [explicit pairings](../../../target/voxel-rendering/6894fa1/audit/pairs.txt).

##### Vanilla placeholder decision

Exclude `game/vanilla/models/soldier_invisible.xml` during [discovery](../../../crates/rwr_catalog/src/discovery.rs). Match the package and direct filename case-insensitively. Count the file in the XML total and report it as a skipped placeholder on stderr. This keeps package checks and catalogue exports free of a predictable load failure. Same-named files in other packages and nested folders remain eligible. Preserve the original file and direct XML parsing.

**Verification on the working tree based on `6894fa1`** — [Package checks](../../../target/voxel-rendering/6894fa1/discovery/catalogue.log) accepted all 266 vanilla candidates with zero rejections. Both installed grid tests passed. The [vanilla cache](../../../target/voxel-rendering/6894fa1/discovery/installed.log) held 524,846 GPU points including the initial single character, or 16,795,072 bytes of point data before the device allocates its shared indices. A [direct Photographrwr request](../../../target/voxel-rendering/6894fa1/discovery/invisible.log) for the placeholder exited 1 with no matching model and wrote no PNG. Formatting, standalone catalogue tests, 222 workspace tests and strict Clippy passed.

#### 5.2 — Prototype 8-byte records

| Word | Bits | Meaning |
| --- | --- | --- |
| 0 | 0–8, 9–17, 18–26 | X, Y, Z respectively, each encoded as `coordinate + 256` |
| 0 | 27–31 | Zero-based bone index, currently 0–16 |
| 1 | 0–31 | Existing packed linear RGBA, red in the low byte, alpha in the high byte |

- [x] Enforce the coordinate contract at the public API boundary. Define a checked position type with private storage and fallible construction from signed integers in `bevy_rwr_assets`, which owns `VoxelPoint`. Require it in `VoxelPoint.position` and expose it to `bevy_voxel_anim` callers. A public, unchecked `IVec3` field would still allow invalid values.
- [x] Validate retained XML coordinates before any float conversion. Return a model load error identifying the voxel, axis, value and allowed range. Preserve unrestricted source coordinates in `rwr_data`. Migrate direct callers, [hollowing](https://github.com/david-wm-sanders/animatrwr/blob/1256e24db9d460bbb852648b869e316109cb42b6/crates/bevy_voxel_anim/src/point_cloud.rs), [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs), fixtures and public examples. Document the breaking change and a checked construction example in the [migration guide](../../../docs/workspace-migration.md).
- [x] Pack two `u32` words in [point_buffer.rs](../../../crates/bevy_voxel_anim/src/point_buffer.rs). Validate bone indices against the supported skeleton and ensure `MAX_BONES` fits five bits. Use one record format for all supported models, with no wider fallback.
- [x] Decode each coordinate in the [vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) by masking nine bits and subtracting 256 after conversion to signed or floating point. Reconstruct the rest centre before skinning. Preserve point order, the shared index buffer, pose slots, both passes and all four colour channels.
- [x] Test every coordinate value on each axis, mixed signs, rejection of −257 and +256, bone indices 0 and 16, invalid bone indices, non-opaque alpha, channel order and consecutive 8-byte records. Verify cache accounting includes the shared index allocation once.
- [x] Compare matched Photographrwr captures and LAB BENCH workloads against the 32-byte build with the [same 266-model roster](#vanilla-placeholder-decision). Check silhouettes, outlines, bone colours and alpha. Record actual bytes, upload costs and frame times separately. Keep the Stage 4 draw comparison deferred.

**Acceptance** — Supported positions round-trip exactly. Invalid inputs fail before upload. For the same 524,846 cached points, expect a 75% reduction in point storage and approximately 4.19 MiB of total geometry including the shared index buffer. Explain any visual differences or performance regressions before adoption.

##### 5.2 results

**Accepted** — Keep the 8-byte layout at `1256e24` for its smaller cache and faster cold grid entry. Playback showed no consistent speed change. The [migration guide](../../../docs/workspace-migration.md#checked-voxel-positions) covers the breaking API changes. The 32-byte reference remains available at `c7132db`.

**Geometry** — Each build cached 267 point buffers across 266 grid characters and the initial single view. All twelve runs reported 522,837 grid points from 562,442 source voxels and 2,670 cache hits at the last grid. No extra buffers were built after the first entry. Material writes stayed at zero during playing and paused samples.

| Payload | 32 bytes | 8 bytes |
| --- | ---: | ---: |
| Cached point records (524,846) | 16,795,072 B | 4,198,768 B |
| Shared index buffer | 196,608 B | 196,608 B |
| Total geometry | 16,991,680 B · 16.20 MiB | 4,395,376 B · 4.19 MiB |

Point storage fell 75% and total geometry fell 74.1%. These figures exclude host assets, pose data and driver overhead.

**Initial upload** — A [local probe](../../../target/voxel-rendering/c7132db/upload.rs) reproduced Bevy's mapped-at-creation storage allocation, copy and unmap with prefilled bytes at the actual 266 Faces buffer sizes. It alternated order, discarded four warm-up pairs and measured [20 pairs](../../../target/voxel-rendering/c7132db/upload.csv) in the test profile. Median host time fell from 1.750 to 0.826 ms. Including queue submission and a device wait, medians were 2.305 and 1.180 ms. This isolates initial buffer preparation from XML loading, point packing and drawing. It cannot isolate GPU transfer time or explain the entire cold-entry difference.

**LAB BENCH** — Built both executables with `cargo build --release --locked --bin animatrwr`. Ran each with `--benchmark --standard` in fresh processes, three pairs with the reference first, then three with the prototype first. NVIDIA RTX 5070 Ti, Vulkan, driver 617.42, 800 × 600, AutoNoVsync, full grid, vanilla `running`, local transport 150°–175°, Faces, sticks off. Both builds used the same 120-frame warm-up, 500 frames per state and ten grid cycles. Values are medians of the six [per-run summaries](../../../target/voxel-rendering/c7132db/summary.csv) in milliseconds.

| Scenario | 32-byte median / p95 | 8-byte median / p95 |
| --- | ---: | ---: |
| Playing | 1.967 / 2.904 | 2.009 / 2.925 |
| Paused | 1.877 / 2.808 | 1.931 / 2.818 |
| First entry, five frames (one per run) | 39.735 / — | 31.705 / — |
| Warm entry, five frames | 14.864 / 16.345 | 14.658 / 15.270 |
| Exit, five frames | 8.922 / 10.336 | 8.889 / 10.155 |

Cold entry improved in all six pairs (37.559–41.981 ms versus 29.215–36.904 ms). Playing medians ranged from 1.883–2.155 ms and 1.900–2.214 ms respectively. Each build won three pairs. The small increase in aggregate playing median is within that variation. The slowest packed run also had the slowest paused p95 (3.560 ms) and remains in the comparison.

**Correctness** — Five [matched 640 × 640 captures](../../../target/voxel-rendering/c7132db/packed-requests.txt) matched [byte for byte](../../../target/voxel-rendering/c7132db/compared.txt), including opaque black outlines, transparent backgrounds and partial alpha. Cases covered the running agent with and without sticks and markers, running panda, pink cowboy and Workshop `tau_crisisr02`. The [GPU regression](../../../tests/shared_index_buffer.rs) verified two bone palette colours, 16-bit to 32-bit index growth, hollowing, respawn and cache byte totals.

The loader accepted [all locally paired models](../../../target/voxel-rendering/c7132db/packages.log) and [six explicit pairings](../../../target/voxel-rendering/c7132db/pairs.txt), totalling 821 installed characters. A [synthetic invalid model](../../../target/voxel-rendering/c7132db/bad-position.log) failed with voxel 0, X = 256 and the allowed range. The [verification logs](../../../target/voxel-rendering/c7132db) cover formatting, locked all-target checks, workspace tests, strict Clippy, documentation, installed grids, F12 and five Photographrwr GPU tests.

### Pre-Stage 6 — Retire runtime hollowing

**Why now?** The [original investigation](plan_00003_gpu_point_cloud_optimisation.md) found visible differences with six-face filtering in six of eight views. The conservative 26-neighbour filter matched those views but removed only 1.48% of points. Earlier timings did not establish a clear playback gain. No timing difference will be attributed to this change without a matched comparison.

On the Stage 5.2 roster, Faces omits 39,605 points, saving 316,840 bytes (309 KiB) of grid point data. Returning to full detail increases submitted points by 7.58%. The cache increase is smaller because the initial full-detail character can reuse its grid entry.

| Same 266 vanilla models | Stage 5.2 · Faces grid | Full detail · Expected |
| --- | ---: | ---: |
| Grid points | 522,837 | 562,442 |
| Cached entries including the initial agent | 267 | 266 |
| Cached points | 524,846 | 562,442 |
| Point payload at 8 bytes each | 4,198,768 B | 4,499,536 B |
| Geometry including 196,608 B of shared indices | 4.19 MiB | 4.48 MiB |

**Full detail** means all bound points supplied by the existing model loader. Preserve validation, binding precedence, the renderer's skeleton limit and the vanilla placeholder exclusion. Keep raw XML data available for future editing. No Cargo feature should silently hollow a model during parsing, discovery, loading or rendering.

#### Pre-6.1 — Measure before removal

**Skipped by request.** No matched builds, timing runs or reference captures for this step. The historical filter and tests remain in Git at `1256e24`.

- [ ] Save matched release builds of `1256e24` with the viewer plugin's grid default set to `Faces` and `Disabled` respectively. Record the one-setting change. Timed runs suppress F5. Keep the same 266-model roster, clip, camera and renderer.
- [ ] Follow the [Stage 8 protocol](#stage-8--verify-and-decide) for full and partial grids. Compare playback, pause, cold entry, warm transitions, cache entries and bytes. Record any repeatable cost against the 16.67 ms playing p95 target.
- [ ] Save representative full-detail grid, F12 and Photographrwr references. Use the disabled build for visual parity after removal. Preserve the original filter and tests for [hollowrwr](plan_00019_hollowrwr.md) via Git at `1256e24:crates/bevy_voxel_anim/src/point_cloud.rs`.

#### Pre-6.2 — Simplify the renderer and cache

- [x] Remove `VoxelHollowing`, `CharacterHollowing`, `surface_points`, filtered spawn APIs, exports and in-place geometry switching from `bevy_voxel_anim`. Pack the model's ordered points directly. Keep the current per-model GPU buffers until Stage 6.
- [x] Key [cached geometry](../../../crates/bevy_voxel_anim/src/cache.rs) by `AssetId<VoxelModelAsset>` alone. Preserve validation, animated bounds, independent pose slots, both passes, asset invalidation and the lifetime of geometry held by existing characters or captures.
- [x] Replace variant tests with checks for repeated model instances, single/grid reuse, reload, eviction, respawn and index growth. Document breaking API changes in the [migration guide](../../../docs/workspace-migration.md).

**Pre-6.2 results** · `140e9d4`

- The installed vanilla test loaded 266 models and 562,442 bound points. The first grid visit populated 266 cache entries with 4,499,536 bytes of point records. Returning to single view, selecting adjacent models and revisiting the grid caused no further builds. This headless catalogue test excludes the device index allocation.
- Repeated model instances counted once per character on the HUD and once per asset in the cache. Reloading a model updated future spawns while both existing passes retained the old geometry. A frozen snapshot kept the original buffer alive after eviction and despawn, then released it on drop.
- Workspace formatting, all-target checks, strict Clippy and `cargo test --workspace --locked` passed (243 passed, 14 ignored). Four additional ignored tests passed separately. `installed_catalog_and_grid` and `installed_package_viewer_and_grid` covered vanilla, winter, WW2 and the Workshop package. The headless F12 capture and `shared_index_buffer` GPU tests checked capture cleanup and growth from 16,384 to 16,385 points, then a return to smaller draws.
- Removed the dependent viewer controls and simplified the HUD in the same change. The existing benchmark format reports `hollowing=Disabled` until Pre-6.3. No timing runs were made.

#### Pre-6.3 — Remove viewer controls and simplify reporting

- [x] Remove the viewer plugin setting, mode defaults, catalogue propagation, F5 binding, Special button, icon, help and notifications. Keep F5 unassigned. Update controls documentation and affected tests. Brought forward into Pre-6.2 because the viewer depended on the removed plugin API.
- [x] Retire unused hollowing and filtered-count translations and update the localisation contract tests.
- [x] Display one voxel count in the viewer. Continue counting every spawned grid character, including off-screen and repeated models. Distinguish scene totals from unique cached points and actual GPU allocations.
- [x] Replace `VoxelCounts` with a single `VoxelCount` per character and expose `VoxelGeometryCache::point_count()` for cached points. Remove `reduction_percent()` and document the API change.
- [x] Drop hollowing, removed-point and reduction fields from benchmark output. Check report consumers, fixtures, README and benchmark guidance. Record the workload change so historical Faces runs remain identifiable.

**Pre-6.3 results** · `8e98d58`

- Each root carries `VoxelCount(pub usize)` from its prepared geometry. The HUD keeps the existing `Voxels: X gpu` wording. Both locales now use one message. The [migration guide](../../../docs/workspace-migration.md) covers the breaking API changes.
- The `geometry_cache` report distinguishes `scene_points` from `cached_points`. A regression test checks two instances of one model. The CSV timing columns are unchanged. No tracked report parser or existing fixture depended on the removed fields. The [README](../../../README.md#benchmark-lab-bench) and [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md) distinguish historical Faces runs (522,837 grid points) from full detail (562,442) on the same 266-model roster.
- Formatting, workspace all-target checks, strict Clippy and `cargo test --workspace --locked` passed (244 passed, 14 ignored). Four ignored checks passed separately. The installed vanilla grid retained 562,442 points in 4,499,536 bytes of point records. The shared index buffer GPU test and Photographrwr windowless capture and catalogue failure recovery tests passed. Timed runs remain in Pre-6.4.

#### Pre-6.4 — Verify and establish the pooling reference

- [x] Check full-detail rendering using existing references where available. Verify the expected counts above, visual parity, stable cache reuse across repeated grid transitions, package switching, F12, Photographrwr and standalone plugin use.
- [x] Establish fresh full-detail timings and run workspace checks. Record the revision, commands and results for the pooling comparison. No matched timing baseline was collected for hollowing removal.

**Acceptance** — Every loaded model has one current cache entry when rendered. Single view and grid reuse that entry. Previously captured full-detail references match, and no runtime or loader option changes point membership through hollowing. Review unexpected costs before pooling. The offline tool can follow independently.

##### Pre-6.4 results · `8e98d58`

**Reference build** — `cargo build --release --locked --bin animatrwr` on `main` with no source changes. The [executable hash](../../../target/voxel-rendering/8e98d58/binary.txt), commands, captures and logs are local under [`target/voxel-rendering/8e98d58/`](../../../target/voxel-rendering/8e98d58). Preserve them for the Stage 6 comparison. Rebuild this revision if the local files are unavailable.

**Correctness**

- All five [640 × 640 requests](../../../target/voxel-rendering/8e98d58/requests.txt) matched the Stage 5.2 full-detail PNGs byte for byte. [Pixel checks](../../../target/voxel-rendering/8e98d58/images.txt) confirmed transparent backgrounds, partial alpha and opaque black outlines. The running agent, sticks and markers, panda, pink cowboy and Workshop model retained their silhouettes.
- The [17-frame sequence](../../../target/voxel-rendering/8e98d58/moving) matched [Stage 3](../../../target/voxel-rendering/f71b99b/c3-moving) byte for byte, with 17 distinct poses. Reproduce with `--render --model soldier_agent_female --animation running --width 384 --height 384 --yaw 45 --pitch 15 --sequence --fps 30 --output <fresh-directory>`.
- Built `cargo build --locked --example outline_references` and ran the executable twice in separate working directories. All [eight viewer images](../../../target/voxel-rendering/8e98d58/target/outline-references) matched the [repeat](../../../target/voxel-rendering/8e98d58/repeat/target/outline-references) byte for byte. Both overlap orders showed distinct contours. The [original two-camera images](../../../docs/outline-baseline/README.md) differ in all eight views, including the arm pose in the close-up. They predate the current rotation method, outline pipeline and 266-model roster. These differences cannot be attributed to hollowing removal. Use the new captures for pooling.
- [Workspace checks](../../../target/voxel-rendering/8e98d58/checks.txt) passed, including formatting, locked all-target checks, strict Clippy and 244 tests (14 ignored). [Standalone playback and plugin checks](../../../target/voxel-rendering/8e98d58/standalone.log) passed all 39 tests. Ten ignored tests passed separately, covering [vanilla](../../../target/voxel-rendering/8e98d58/catalogue.log), [other rosters](../../../target/voxel-rendering/8e98d58/packages.log), [ten package-switch cycles](../../../target/voxel-rendering/8e98d58/switches.log), [shared index growth](../../../target/voxel-rendering/8e98d58/indices.log), [F12](../../../target/voxel-rendering/8e98d58/f12.log) and [five Photographrwr cases](../../../target/voxel-rendering/8e98d58/photos.log). F12 matched three frozen shots across playback and despawn. No GPU validation errors were observed. The photo suite logged its deliberate missing-file case and repeat global logger registration in the shared test process.

**Cache** — All six runs reported the same four checkpoints. The initial agent supplied the first grid hit. No new point buffers were built after the first grid entry. Both playing and paused samples recorded zero material writes.

| Checkpoint | Scene points | Cached points | Entries / buffers built | Cumulative hits | Geometry bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Single | 2,009 | 2,009 | 1 / 1 | 0 | 212,680 |
| First grid | 562,442 | 562,442 | 266 / 266 | 1 | 4,696,144 |
| Last single | 2,009 | 562,442 | 266 / 266 | 2,405 | 4,696,144 |
| Last grid | 562,442 | 562,442 | 266 / 266 | 2,671 | 4,696,144 |

The warm cache contains **4,499,536 B** of point records and a **196,608 B** shared index buffer (16,384 quads), totalling **4.48 MiB**. This is logical geometry payload. Stage 6.1 will measure physical allocations and upload traffic separately.

**LAB BENCH** — Alternated `--benchmark --standard` and `--benchmark --standard --partial-grid` three times in fresh windowed processes. RTX 5070 Ti, Vulkan 617.42, 800 × 600, AutoNoVsync, 266 vanilla models, local `running`, local transport 150°–175°, sticks off. Each run warmed up for 120 frames, sampled 500 updates per state and completed ten grid cycles. Values below are medians of the three [per-run medians and p95s](../../../target/voxel-rendering/8e98d58/summary.csv), in milliseconds. Transitions total five frames. Cold entry has one observation per run.

| Scenario | Full median / p95 | Partial median / p95 |
| --- | ---: | ---: |
| Playing | 1.840 / 2.343 | 1.743 / 2.181 |
| Paused | 1.807 / 2.289 | 1.668 / 2.090 |
| Cold entry | 24.669 / — | 24.031 / — |
| Warm entry | 13.675 / 14.239 | 13.035 / 13.861 |
| Exit | 8.322 / 8.960 | 7.731 / 8.537 |

Playing p95 ranged from 2.255–2.501 ms full and 2.153–2.206 ms partial, below the 16.67 ms target in every run. Cold entry ranged from 24.253–25.815 ms full and 23.872–25.989 ms partial. The second partial run had the highest warm-entry p95 (18.852 ms over five frames). Its cache counters were unchanged. Retain that sample and check transition variability during pooling.

The [runner](../../../target/voxel-rendering/8e98d58/bench.ps1) polled the process lifetime peak working set every 100 ms until exit. [Observed peaks](../../../target/voxel-rendering/8e98d58/process.csv) ranged from 374.34–375.77 MiB full and 374.82–375.29 MiB partial. A final peak after the last poll could be missed. This is process memory, separate from geometry payload. No matched pre-removal run exists, so these measurements establish the pooling baseline only.

### Stage 6 — Pool immutable voxel points

**Goal** — Replace one GPU point buffer per cached model with shared storage. Keep the renderer usable as a finished direct-draw implementation. No draw-count reduction, indirect feature or evidence of a CPU submission bottleneck is required to proceed.

#### 6.1 — Establish the baseline and ownership

- [x] Use the [verified Pre-6 build](#pre-64--verify-and-establish-the-pooling-reference) for both timing and image comparisons. Confirm the same 266 vanilla models and 562,442 full-detail points (4,499,536 bytes). Account for the shared index buffer separately.
- [x] Trace [cache ownership](../../../crates/bevy_voxel_anim/src/cache.rs), [point packing](../../../crates/bevy_voxel_anim/src/point_buffer.rs), [material bindings](../../../crates/bevy_voxel_anim/src/appearance.rs) and [draw preparation](../../../crates/bevy_animated_pointclouds/src/render/mod.rs). Identify every holder of a point buffer, including live characters and capture snapshots. Document public API impacts.
- [x] Measure live GPU point buffers, allocated bytes, upload bytes, bind changes and direct draws per view. Separate cold entry, steady playback, pause and warm re-entry. Stage 1 measured a different renderer. Keep instrumentation outside timed comparisons.

**Ownership at `8e98d58`** — Only this plan changed between the [reference](#pre-64--verify-and-establish-the-pooling-reference) and `06c8544`. Rechecked the retained binary hash and all six Standard logs. The timing and image reference remains `8e98d58`. Its 4,499,536 B of points and 196,608 B of indices serve different purposes.

- The model owns ordered source points. On a miss the cache validates bindings, builds bounds and packs two words per point. The cache keeps a strong `ShaderBuffer` handle keyed by model asset ID. Bevy extracts the packed bytes and creates the GPU buffer. The source model handle belongs to live characters and the catalogue.
- Each live draw holds a material handle. Main and outline materials share points, with independent uniforms and a separate pose table. On reload the cache drops its entry, while the old materials can outlive it. [Snapshots](../../../crates/bevy_voxel_anim/src/snapshot.rs) clone both materials. Frozen F12 draws replace only the pose buffer. Photographrwr checks point availability by asset ID, then waits for both draw acknowledgements.
- Bevy prepares material bind group 3. Group 2 supplies the dynamic character offset. The draw uses the shared index prefix at base vertex zero. On pooling, a page ID alone cannot identify a model. Material clones and captures must pin the allocation, and readiness must distinguish a resident page from a valid range. Document the public `SkinnedBillboardMaterial::points` and `VoxelSnapshot::points()` semantics. Keep `VoxelCount`, `BillboardDraw::point_count` and the logical cache totals independent of reserved capacity.

**6.1 diagnostics** — Instrumented an isolated [copy of `06c8544`](../../../target/voxel-rendering/06c8544/probe/crates/bevy_voxel_anim/src/render.rs). Ran `--benchmark` with [full](../../../target/voxel-rendering/06c8544/full.csv) and [partial](../../../target/voxel-rendering/06c8544/partial.csv) views in separate Quick processes. Discard the instrumented timings. Counted labelled `GpuShaderBuffer` objects and their buffer sizes after preparation. Each new immutable buffer initialises exactly its byte length once via mapped creation. Upload figures measure that initial data, excluding poses, driver allocations and shared indices.

| Per camera update | Live point buffers | Point bytes uploaded | Full draws | Partial draws | Full / partial point-buffer selections |
| --- | ---: | ---: | ---: | ---: | ---: |
| Initial agent | 1 | 16,072 | 2 | 2 | 1 / 1 |
| First grid frame | 266 | 4,483,464 | 532 | 346 | 266 / 173 |
| Playing, 250 frames | 266 | 0 | 532 | 342–346 | 266 / 171–173 |
| Paused, 250 frames | 266 | 0 | 532 | 345 | 266 / 173 |
| Warm single | 266 | 0 | 2 | 2 | 1 / 1 |
| Warm grid, three entries | 266 | 0 | 532 | 345 | 433–499 / 288–337 |

Both views retained **4,499,536 B** of point storage after first entry. Counted successful `draw_indexed` submissions and changes in group 3 bind group ID, group 2 dynamic offset and point buffer in draw order, including the first selection per view. Each draw changed both group 3 and the dynamic offset. The point buffer can stay the same across adjacent main and outline draws. Draw ordering changed on re-entry. The partial camera culls passes independently. Pooling alone need not reduce material binds or draw count.

#### 6.2 — Allocate and upload immutable ranges

- [x] Give each cached model a stable allocation handle. Resolve it to a buffer page, point offset and point count. Count offsets in 8-byte records. Share one allocation across characters and both passes, preserving model-local order.
- [x] Start with one shared storage buffer. Define growth and reuse of freed ranges, respect device buffer and binding limits, and allow additional pages when needed. Test empty ranges, exact fits, oversize requests, checked arithmetic and fragmentation. Avoid a fixed allocation sized for the entire catalogue at single-view startup.
- [x] Upload newly packed ranges once. Preserve live data through growth and refresh affected bindings before drawing. Avoid rebuilding or uploading unchanged geometry on pose updates and cache hits. Record any growth copies and transient memory separately.
- [x] Keep old allocations alive while render children, in-flight frames or captures still reference them. Exercise eviction, source reload, package changes and device recreation. Ensure a stale handle cannot silently select a recycled range.

**6.2 implementation** — [PointAllocation](../../../crates/bevy_voxel_anim/src/point_pool.rs) identifies one immutable range. Characters, both materials, pending uploads and frozen snapshots hold strong references. The allocator tracks weak references. Once the last owner releases a range, a new allocation can reuse its space with a fresh identity. Earlier submitted GPU work precedes replacement writes on the same queue. See the [API migration notes](../../../docs/workspace-migration.md).

- First allocation reserves exactly its size. Search all existing pages for a contiguous hole, then grow a tail by 25% or enough to fit the request, subject to the smaller of the device buffer and storage binding limits. Otherwise add a page. Adjacent holes merge naturally. Live ranges retain their offsets.
- Bevy prepares uninitialised storage pages with `copy_on_resize` and marks replacement buffers for binding refresh. A per-device upload cursor collects new allocations. Repeated extraction at the same revision skips the scan. Pending writes wait for sufficient capacity. The recovery copy costs **4,499,536 B of packed CPU data** for the vanilla grid, plus metadata. Evicted ranges still held by captures add to that total. Cache payload counters continue to count logical records and the shared index buffer once.
- The [GPU readback test](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs) grew a 16 B page to 32 B. The resize copied 16 B on the GPU, with 48 B of old and new page storage during the change, excluding staging and driver overhead. Only the new 16 B range required a host write. Checked the replacement notification, deferred write, unchanged extraction, hole reuse and byte-identical reconstruction on a second device. This exercises resource recreation without inducing a driver fault.

**Catalogue capacity** — The [renderless grid tests](../../../src/plugins/viewer/tests.rs) checked contiguous ranges in both grid visits, with the same capacity on re-entry. These are page descriptors in the main world. Doubling reserved 8,228,864 B for vanilla. Growing by 25% reduced that to 5,313,120 B, leaving 813,584 B spare. Smaller steps may require more resize copies when loading models across separate frames. Measure that trade-off on the live renderer in 6.4.

| Package | Ranges on one page | Logical point bytes | Reserved bytes |
| --- | ---: | ---: | ---: |
| Vanilla | 266 | 4,499,536 | 5,313,120 |
| Winter | 23 | 378,856 | 444,456 |
| WW2 base | 217 | 3,373,512 | 3,768,968 |
| Workshop · Running from Exterminatus | 184 | 5,911,312 | 7,243,376 |

**Checks based on `06c8544`** — Workspace formatting, locked all-target check, strict Clippy and 247 workspace tests passed. Separately ran the ignored GPU pool test, three installed catalogue and switching tests, F12, shared index growth and five Photographrwr tests. The five debug renderer PNGs matched the saved Pre-6 reference SHA-256 hashes. See [local logs and captures](../../../target/voxel-rendering/06c8544) under `verified-*`. These checks cover the current zero-offset draw path. Repeat with live shared pages after 6.3.

**Boundary at `fe524dd`** — Stage 6.2 kept live draws on exact-sized pages at offset zero while testing non-zero ranges in isolation. Stage 6.3 removed that temporary constraint.

#### 6.3 — Draw from the pool

- [x] Bind the page and pass the range offset alongside the existing character data. Start with the current dynamic character uniform. Preserve per-view CPU culling, independent pose slots, per-pass settings and capture acknowledgements.
- [x] In the [vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl), read `voxel_points[point_offset + (vertex_index >> 2u)]`. Keep `vertex_index & 3u` for the corner, base vertex zero and the shared index prefix for exactly `point_count` quads. Validate the range before submission.
- [x] Retain one `draw_indexed(0..point_count * 6, 0, 0..1)` per visible pass. Test adjacent allocations with distinct colours, equal-sized models, repeated models at different animation times and a non-zero offset after growth. Verify main and outline always select the same range.

**6.3 implementation based on `fe524dd`** — Live draws, F12 and Photographrwr now use pooled pages with the device limits from 6.2. [Extraction](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) resolves each visible pass's material once and retains its allocation in the render world. Group 2 carries the world transform, pose slot and point offset. Group 3 binds the page. Main and outline keep their own display settings. The per-view queue and shared index prefix are unchanged.

- A hidden pass, missing material or tag, or inconsistent count clears the extracted range. Submission requires a completed range upload, sufficient page capacity and a valid index prefix. Capture acknowledgement follows the indexed draw. Snapshot validation also checks that both passes agree on one allocation.
- The [headless GPU test](../../../tests/shared_index_buffer.rs) placed adjacent, equal-sized green and white models on one page. Two white instances shared an allocation at 0 and 1 seconds of `swing`. Verified their distinct positions and black outlines, plus the final visible point of a larger model at a non-zero offset. Replaced red with blue and back across 16,384 → 16,385 → 16,384 points. The first two ranges survived page growth and the transition from 16-bit to 32-bit indices. The final capture checked bind pose and bone colours.
- [GPU readback](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs) also checked that an existing page cannot make a new or recycled range ready before its write. The previous range remained available during growth.

**Checks** — Workspace formatting, locked all-target check, strict Clippy and 247 workspace tests passed. Separately ran the ignored GPU pool readback, shared index and pooled draw regression, F12 and five Photographrwr tests. [Local logs](../../../target/voxel-rendering/fe524dd) include the RTX 5070 Ti Vulkan run. Full-grid measurements and reference image comparisons remain in 6.4.

#### 6.4 — Verify pooling independently

- [x] Compare the five Stage 5.2 PNG cases against the Pre-6 reference. Exercise F12 across model changes, Photographrwr, multiple views, package switching, despawn and respawn, embedded assets and standalone plugin use. Check for missing draws, stale points, changed outlines and GPU validation errors.
- [x] Compare matched full and partial LAB BENCH runs using the [Stage 8 protocol](#stage-8--verify-and-decide). Report live ranges and pages, used and reserved bytes, peak growth overhead, upload traffic, binding changes, draw counts and timings. Repeat transitions to verify reuse. Keep logical cache payload distinct from GPU capacity.
- [x] Run workspace checks and document ownership, cache statistics and any migration steps. Record results and the revision in the review log.

**Acceptance** — The vanilla grid uses fewer physical point buffers than cached models. All points and both passes match the full-detail reference. Unchanged frames require no point uploads. Repeated transitions reuse storage safely. Explain any increase in reserved memory, frame time or transition cost.

##### 6.4 results · `9181a3a`

**Comparison** — Reused the [verified `8e98d58` executable](#pre-64-results--8e98d58) and built `9181a3a` with `cargo build --release --locked --bin animatrwr` on a clean tree. [Binary hashes](../../../target/voxel-rendering/9181a3a/hash.txt) and raw evidence are local under [`target/voxel-rendering/9181a3a/`](../../../target/voxel-rendering/9181a3a). Test and documentation changes followed the build.

**Image and lifecycle checks**

- Replayed the [five original requests](../../../target/voxel-rendering/8e98d58/requests.txt). The running agent, panda, pink cowboy, sticks and joint markers, and Workshop character matched their 640 × 640 reference PNGs byte for byte. [Pixel counts and SHA-256 hashes](../../../target/voxel-rendering/9181a3a/images.txt) confirm unchanged transparency, edge coverage and black outlines.
- Added an [installed F12 regression](../../../src/plugins/viewer/photo.rs). Captured `soldier_agent_female` and `soldier_am` twice each at the start of `still`. During each second capture the live viewer switched models while the offscreen camera retained the frozen draws. Images matched within each pair and differed between models. The embedded character also matched across three captures with playback, overlays and despawn. Both tests verified camera cleanup.
- The shared index test covered different poses and outlines during page growth, despawn and respawn. Device recreation, installed vanilla, Winter, WW2, Workshop, ten package-switch cycles and all five Photographrwr tests passed. No GPU validation failures. Logs include the deliberate missing-file test and repeated logger registration when running multiple Bevy apps in one test process.

**Storage and draws** — A separate [instrumented copy](../../../target/voxel-rendering/9181a3a/probe/crates/bevy_voxel_anim/src/render.rs) ran Quick [full](../../../target/voxel-rendering/9181a3a/full.csv) and [partial](../../../target/voxel-rendering/9181a3a/partial.csv) views. Excluded these timings. Counted live ranges, prepared GPU pages, queue writes and successful submissions. Compared with [6.1](#61--establish-the-baseline-and-ownership).

| Checkpoint | Live ranges / pages | Used / reserved point bytes | Host writes / bytes | Full / partial draws |
| --- | ---: | ---: | ---: | ---: |
| First agent | 1 / 1 | 16,072 / 16,072 | 1 / 16,072 | 2 / 2 |
| First grid frame | 266 / 1 | 4,499,536 / 5,313,120 | 265 / 4,483,464 | 532 / 344 |
| Playing after first frame | 266 / 1 | 4,499,536 / 5,313,120 | 0 / 0 | 532 / 342–346 |
| Paused and three warm entries | 266 / 1 | 4,499,536 / 5,313,120 | 0 / 0 | 532 / 345 |
| Warm single | 266 / 1 | 4,499,536 / 5,313,120 | 0 / 0 | 2 / 2 |

- Physical point buffers fell from **266 to one**. Each full grid frame drew 1,124,884 quads across both passes, matching 562,442 scene points. Each view selected one point page throughout, down from 266 selections during full playback. Every draw still changed the group 3 material binding and group 2 dynamic offset. Per-view culling remained active.
- One resize copied the initial 16,072 B on the GPU. Old and new pages together accounted for **5,329,192 B** during growth, excluding staging and driver memory. The retained page has 813,584 B spare. Add the shared index buffer once (196,608 B) for **5,509,728 B reserved** versus **4,696,144 B logical payload**. Packed records retained on the CPU for device recovery add 4,499,536 B plus metadata.
- Across all 24 timed runs, the grid started with 1 hit and 266 misses and finished with 2,671 hits and 266 misses. All 266 entries stayed cached. The legacy `buffers_built=266` counter counts these allocations. Neither playback state recorded material writes.

**Standard timings** — Ran `--benchmark --standard` with and without `--partial-grid` in fresh windowed processes. RTX 5070 Ti, Vulkan 617.42, 800 × 600, AutoNoVsync, sticks off, vanilla and its local `running` clip, local transport 150°–175°. Each run warmed each playback state for 120 frames, sampled 500 updates per state and completed ten grid cycles. Alternated builds and views in [three pairs](../../../target/voxel-rendering/9181a3a/compare.ps1), then [reversed build order](../../../target/voxel-rendering/9181a3a/reverse.ps1) for three more pairs because timings varied. All runs included.

Values are medians of six per-run medians / p95s in ms per build and view. Transitions total five frames. Cold entry has one sample per run. [Results and ranges](../../../target/voxel-rendering/9181a3a/results.csv) include paired differences. The median of paired differences can differ from the difference between medians.

| Scenario | Full baseline | Full pooled | Partial baseline | Partial pooled |
| --- | ---: | ---: | ---: | ---: |
| Playing | 2.143 / 2.650 | 2.143 / 2.723 | 2.022 / 2.519 | 1.992 / 2.482 |
| Paused | 1.933 / 2.324 | 2.203 / 2.987 | 1.774 / 2.192 | 1.965 / 2.528 |
| Cold entry | 30.031 / — | 31.332 / — | 29.990 / — | 30.602 / — |
| Warm entry | 15.228 / 18.384 | 16.263 / 17.672 | 14.220 / 15.195 | 15.681 / 17.116 |
| Exit | 8.557 / 9.995 | 9.081 / 11.169 | 8.629 / 9.753 | 8.815 / 11.099 |

- **Playback** — Full-grid medians ranged from 1.819–2.455 ms before and 1.813–2.623 ms after pooling. The first series favoured the baseline (2.224 vs 2.502 ms). The second favoured pooling (2.083 vs 1.819 ms). No repeatable playback gain. The worst pooled playing p95 was 3.496 ms.
- **Pause and transitions** — Full paused p95 rose in five of six pairs (median paired increase 0.214 ms). Partial cold entry increased in all six pairs (median +0.952 ms). Cold entry now includes a resize copy and 265 queue writes. The timings do not isolate their cost. Warm entry was faster in five pairs per view despite higher aggregate medians. No new uploads or page growth explain the warm variation. Watch paused tails and measure cold upload batching separately if needed.
- **Process memory** — Median observed peak working set rose from 374.99 to 379.34 MiB full and from 374.83 to 378.39 MiB partial. The first pooled full run peaked at 409.37 MiB. Retained recovery records are consistent with the typical increase. The outlier remains unexplained. Polling lifetime peaks every 100 ms can miss a final rise before process exit. GPU payload is accounted for separately.

**Verification** — [Commands and exit codes](../../../target/voxel-rendering/9181a3a/checks.txt) cover formatting, locked all-target checking, strict Clippy, 247 workspace tests (16 ignored) and 42 standalone tests. Ran 12 ignored GPU and installed-content checks separately. All passed. Updated the [cache counter guide](../../../README.md#benchmark-lab-bench), [ownership and migration notes](../../../docs/workspace-migration.md) and both workflow skills. Production code stayed at `9181a3a`.

**Pooling accepted** — Keep E1 as the reference for the binding comparison. Its shared point storage keeps indirect and multi-draw indirect submission viable. Accept the CPU recovery copy and GPU headroom. Track partial cold entry and paused p95 in the next comparison.

### Stage 6A — Share material bindings

**Decision** — Implement **B · Shared Bevy material** first. Measure and preserve it, then implement **C · Custom bind groups** on top of the same per-draw data. Here B and C refer to the two binding approaches. The earlier geometry options retain their original names and [Stage 4](#stage-4--compare-billboard-strategies) stays deferred.

**Question** — What does managing group 3 ourselves add beyond sharing one Bevy material per buffer pair? Use B (`981866d`) as the baseline for C. Compare B and C under matched conditions in 6A.6, with E1 as the earlier pooled reference.

#### What stays fixed for the binding comparison

- Keep the 8-byte point format, pooled page growth, pose evaluation and independent clocks, two render children per character, animated bounds, per-view CPU culling, opaque phase, draw order policy and depth-aware outlines. Keep one direct indexed draw per visible pass with base vertex zero. Defer storage tables for character data, instancing, indirect commands and compute work.
- Groups 0 and 1 remain Bevy's view bindings. Group 2 stays a dynamic uniform selected per render child. Group 3 binds one point page and one pose buffer. An F12 snapshot normally pairs a live point page with its own frozen pose buffer at slot zero. Additional pages, concurrent captures and device replacement must work.
- Count **material assets**, **GPU bind groups created**, **binding selections**, **buffer writes** and **draws** separately. E1 already has zero steady-state material modifications. Reusing a group can avoid a GPU state change even when the draw command still looks it up.

| Fully visible vanilla grid · one view, one compatible buffer pair | E1 measured | B target | C target |
| --- | ---: | ---: | ---: |
| Live voxel material assets for grid characters | 532 | 1 | 0 |
| Distinct group 3 selections in draw order, including the first | 532 | 1 | 1 |
| Group 2 dynamic offset selections | 532 | 532 | 532 |
| Direct indexed draws | 532 | 532 | 532 |

These targets assume consecutive compatible draws. Record interleaving with other pipelines, view changes and transitions between buffer pairs. Do not reorder passes to force a lower count.

#### 6A.1 — Separate draw ownership from materials

- [x] Pin `9181a3a` as the E1 renderer with the [6.4 tests and evidence](#64-results--9181a3a) in `60dee4f`. Verify the [retained binary hash](../../../target/voxel-rendering/9181a3a/hash.txt) and save commands, captures, counters and binaries under `target/voxel-rendering/<revision>/`. Reuse the same cameras, catalogue and settings for B and C.
- [x] In [spawn](../../../crates/bevy_voxel_anim/src/spawn.rs), give each render child a strong `PointAllocation` and the appropriate pose buffer handle. Keep `MeshTag` as the independent pose slot. Preserve `BillboardDraw::point_count` and root `VoxelCount`. Both passes must agree on allocation identity, count, pose buffer and slot, including equal-sized neighbours on the same page.
- [x] Make [extraction](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) and [snapshots](../../../crates/bevy_voxel_anim/src/snapshot.rs) read those references directly. The render world pins the range until its draw is done. A page handle alone cannot prevent slot reuse. Keep the existing material path operational during the move and assert that its handles match the child.
- [x] Exercise eviction, model reload, pose slot reuse, package switches and frozen captures while changing the live model. Reject mismatched pairs. Check that a pending upload, missing page or stale range cannot draw or acknowledge a photograph.

**Exit** — Geometry and pose ownership survives replacing a material. The last owner releasing a range makes it reusable.

##### 6A.1 results · Based on `20f44ab`

**Reference** — Verified the [E1 release binary](../../../target/voxel-rendering/20f44ab/reference.txt) against the retained SHA-256 for `9181a3a`. Keep its [6.4 measurements](#64-results--9181a3a) for the B and C comparisons.

**Ownership** — Each live or frozen child owns a `BillboardBuffers` component. Extraction clones the exact allocation and pose handle into the render world. Both passes must agree on the allocation, draw count, pose buffer and `MeshTag`. Snapshot capture copies the selected pose into an independent buffer at row zero. A material still supplies appearance and both storage bindings. Its `points` field is now a page handle, so keeping an old material cannot reserve a retired range. See the [migration guide](../../../docs/workspace-migration.md).

**Checks** — Replacement materials preserved draw ownership. Substituting an equal-sized neighbour on the same page or a different pose slot invalidated the pair. The [GPU test](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs) checked missing pages, pending writes, slot reuse and device recreation. The [draw command](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) checks readiness before issuing the draw and records capture submission only afterwards. [Installed tests](../../../target/voxel-rendering/20f44ab/installed.log) covered package switches and one page each for 266, 23, 217 and 184 models. Both [F12 checks](../../../target/voxel-rendering/20f44ab/f12.log) passed, including model changes during capture.

**Image comparison** — Replayed the [five 640 × 640 requests](../../../target/voxel-rendering/20f44ab/requests.txt) with the [debug binary](../../../target/voxel-rendering/20f44ab/hash.txt). All [PNG hashes](../../../target/voxel-rendering/20f44ab/images.txt) matched E1 for the agent, panda, pink cowboy, stick overlay and Workshop model.

**Verification** — [Commands and exit codes](../../../target/voxel-rendering/20f44ab/checks.txt) cover formatting, locked workspace checks, strict Clippy, 44 standalone tests and 249 workspace tests (16 ignored). Ran 12 of the ignored GPU and installed-content checks separately. All passed. [Plugin documentation](../../../target/voxel-rendering/20f44ab/docs.log) built successfully.

#### 6A.2 — Move appearance into the character uniform

- [x] Give each child its own appearance component. Start by reusing the fields and defaults of [`SkinnedUniforms`](../../../crates/bevy_voxel_anim/src/appearance.rs). Preserve the public settings API where practical. Define one source for the main or outline role and derive its shader flag consistently.
- [x] Resolve bone colours and per-pass overrides before extraction. Keep skinning bypass in pose evaluation. Update [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs), snapshot extent and camera fitting to read the same effective sizes and depth bias. Freeze those values for F12 so later viewer changes cannot alter a pending image.
- [x] Update Rust `Character` and [WESL](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) together. Add the settings to group 2, remove the old settings uniform from group 3, and keep point and pose lookups unchanged. Keep individual buffer-only materials until 6A.3 to isolate layout errors.

Group 2 uses the same flat field order in Rust and WESL.

```rust
#[derive(Component, Clone, ShaderType)]
struct Character {
    world_from_local: Mat4,
    outline_color: Vec4,
    pose_slot: u32,
    point_offset: u32,
    point_size: f32,
    outline_offset: f32,
    outline_depth_offset: f32,
    outline_mode: u32,
    bone_color_mode: u32,
}
```

- [x] Check the expected 80 → 112 byte shader layout with `ShaderType`, encoded bytes and a GPU fixture. Record the adapter's minimum dynamic uniform offset alignment, actual stride, allocated capacity and bytes uploaded per frame. A 256-byte alignment could leave the stride unchanged. Check the actual writes separately.
- [x] Put two instances of the same model in one view with different clocks, outline colours, sizes and colour modes. Change one while the other remains paused. Inspect both passes, outlines at the frustum edge, and a frozen capture with the live settings subsequently changed. Adapt the [Photographrwr edge test](../../../src/main.rs) to edit the child settings.

**Exit** — Independent appearance, framing and culling work without a per-material settings buffer.

##### 6A.2 results · Based on `f6edb41`

**Appearance** — Each live or frozen render child owns its [`SkinnedUniforms`](../../../crates/bevy_voxel_anim/src/appearance.rs). `outline_mode` selects the pass for bounds, snapshots and shader input. Live children use the global palette setting unless a `BoneColorOverride` is present. F12 copies the effective settings. Group 3 still has one material per child, with points and poses at bindings 1 and 2. Renumber those bindings together with sharing in 6A.3.

**Group 2** — The [GPU writer fixture](../../../crates/bevy_voxel_anim/src/render/uniform_tests.rs) used Bevy's `DynamicUniformBuffer::get_writer` for both layouts. The [RTX 5070 Ti log](../../../target/voxel-rendering/f6edb41/stride.log) shows 64-byte adapter and device alignment. Both the 80-byte and 112-byte records had a 128-byte stride. Bevy 0.20.1's `prepare_uniform_components` calls the writer every frame. The writer requests the entire allocated buffer in `write_buffer_with`. Queue sizes below follow that request and the measured buffer capacity. Driver traffic was not measured.

| Fixture frame | Draws | E1 record bytes × draws | New record bytes × draws | Capacity and requested write, either layout |
| --- | ---: | ---: | ---: | ---: |
| Single | 2 | 160 B | 224 B | 256 B |
| Full grid | 532 | 42,560 B | 59,584 B | 68,096 B |
| Same grid, unchanged | 532 | 42,560 B | 59,584 B | 68,096 B |
| Back to single | 2 | 160 B | 224 B | 68,096 B |

The extra fields fit existing padding on this adapter. The writer retains its largest allocation across the transition. Account for retained capacity when comparing B and C.

**Visual checks** — The [shared index GPU test](../../../tests/shared_index_buffer.rs) checked two instances of the same model at different animation times. It moved the lower instance to another key and changed its size and palette while the upper instance stayed paused. A third instance had its centre outside the frustum. Four columns of cyan outline remained visible. The [F12 checks](../../../target/voxel-rendering/f6edb41/f12.log) changed live settings and playback during capture, then removed live draws during a later capture. The saved images matched the paused control. Replayed the [five reference requests](../../../target/voxel-rendering/f6edb41/requests.txt) with the [debug build](../../../target/voxel-rendering/f6edb41/hash.txt). Each [640 × 640 PNG](../../../target/voxel-rendering/f6edb41/images.txt) matched E1 byte for byte.

**Verification** — [Workspace checks](../../../target/voxel-rendering/f6edb41/verification.txt) and [final fixture checks](../../../target/voxel-rendering/f6edb41/final-checks.txt) passed. Formatting, locked all-target checks, strict Clippy and plugin documentation passed. The workspace suite passed 250 tests with 17 ignored. Ran 13 of those separately, including the writer, index growth, F12, Photographrwr and installed-content checks. The standalone plugin passed 45 tests. Updated the [migration guide](../../../docs/workspace-migration.md).

#### Pre-6A.3 — Compact the character uniform

Start from `7e90dab`. Make the following changes in order, updating [Rust extraction](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) and [WESL](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) together at each step. Keep the public child settings, full `Mat4`, separate materials and existing group 3 bindings through this stage. Check the layout and images after each change so a regression can be traced to one decision.

1. [x] **Precompute billboard width.** Call [`SkinnedUniforms::billboard_width()`](../../../crates/bevy_voxel_anim/src/appearance.rs) once per extracted draw. Send one `billboard_width: f32` in place of `point_size` and `outline_offset`. The main pass uses the point size and the outline adds twice the offset. Use this same calculation for bounds, frozen snapshots and camera fitting. Keep the separate depth bias in full precision.
2. [x] **Pack the pose slot and flags.** Store the zero-based slot in bits 0–15 of `packed_pose_and_flags: u32`, outline in bit 16 and bone colours in bit 17. Zero bits 18–31. Use named masks in Rust and WESL. Keep `MeshTag` as the independent row identifier and `point_offset` as a full `u32`. Both passes share the same slot. Frozen captures use row zero in their own buffer.
   - [x] Enforce the 65,536-row ceiling in the [pose allocator](../../../crates/bevy_voxel_anim/src/poses.rs), respecting any lower device limit. Reuse free rows before reporting exhaustion through [`VoxelSpawnFailed`](../../../crates/bevy_voxel_anim/src/spawn.rs). Check externally supplied tags before packing. Reject overflow without truncation, wrapping or aliasing. Test slots 0 and 65,535 with all four flag combinations, rejection of 65,536 and successful reuse after release.
3. [x] **Pack outline colour.** Share the [voxel colour encoder](../../../crates/bevy_voxel_anim/src/point_buffer.rs). Clamp linear RGBA channels to 0–1, round to bytes and pack red into the low byte and alpha into the high byte. Decode both colours consistently in the shader. Keep the CPU-facing colour as `Vec4`. Document quantisation and clamping for custom colours. Test opaque black, saturated colours, partial alpha and non-byte-aligned inputs against the expected RGBA8 result.

| Group 2 layout | Field bytes | Shader size | Expected stride at 64-byte alignment |
| --- | ---: | ---: | ---: |
| 6A.2 reference | 108 | 112 | 128 |
| Precomputed width | 104 | 112 | 128 |
| Plus packed slot and flags | 96 | 96 | 128 |
| Plus packed outline colour | 84 | 96 | 128 |

- [x] Verify the final field order in both languages. The matrix starts at byte 0, followed by `packed_outline_color` at 64, `packed_pose_and_flags` at 68, `point_offset` at 72, `billboard_width` at 76 and `outline_depth_offset` at 80. Extend the [uniform tests](../../../crates/bevy_voxel_anim/src/render/uniform_tests.rs) to check encoded bytes, shader size, stride, capacity and queue writes across grid entry and exit.
- [x] Repeat the two-instance GPU fixture, frustum-edge and framing checks, F12 and the five E1 captures. Require exact parity for the default palette. Record custom-colour differences separately. Retain the verified revision as the control for material sharing.

**Exit** — Both passes render correctly with the compact record. Expect the same dynamic stride on the tested adapter. Continue with the [64-byte character uniform](#64-byte-character-uniform).

##### Pre-6A.3 results · Based on `e26a644`

**Matched renders** — Replayed the [five E1 requests](../../../target/voxel-rendering/e26a644/colour/requests.txt) after each step. The agent, panda, cowboy, skeleton overlay and Workshop PNGs matched E1 byte for byte after [width](../../../target/voxel-rendering/e26a644/width/images.txt), [pose and flags](../../../target/voxel-rendering/e26a644/flags/images.txt) and [outline colour](../../../target/voxel-rendering/e26a644/colour/images.txt) packing. The final [debug binary hash](../../../target/voxel-rendering/e26a644/colour/hash.txt) identifies the visual control.

**Layout** — [Encoded bytes](../../../crates/bevy_voxel_anim/src/render/uniform_tests.rs) confirmed offsets 0, 64, 68, 72, 76 and 80. The shader record fell from 112 to 96 bytes. The [GPU writer fixture](../../../target/voxel-rendering/e26a644/stride.log) found the same 128-byte stride at 64-byte alignment for both records on the RTX 5070 Ti. Each requested 256 bytes for a fresh pair, then 68,096 bytes for 532 draws, an unchanged grid and the return to one character. The writer retains its capacity. These are queue requests, with no timing or driver traffic claim.

**Limits and colours** — [Slot tests](../../../target/voxel-rendering/e26a644/flags/tests.log) covered all 65,536 allocations, exhaustion, tag overflow, flag combinations, a three-row binding limit, reuse and reset. The [GPU fixture](../../../target/voxel-rendering/e26a644/indices.log) checked separate poses, colours, widths and a four-pixel outline at the frustum edge. The custom linear outline `(0.0019, 0.25, 0.5, 0.75)` encodes to RGBA8 `[0, 64, 128, 191]`. Its red channel rounds to zero. The sRGB target matched `[0, 137, 188, 191]` within one byte per channel. See the [migration notes](../../../docs/workspace-migration.md) for custom colours and pose limits.

**Verification** — [Commands and exit codes](../../../target/voxel-rendering/e26a644/checks.txt) cover formatting, locked all-target checks, strict Clippy, plugin documentation, 49 standalone tests and 254 workspace tests. Ran 13 of the 17 ignored workspace tests separately, including the GPU writer, index growth, both F12 checks, Photographrwr and installed-content checks. All passed. Material assets remain separate until 6A.3.

#### 64-byte character uniform

Complete this follow-up before sharing materials. Use the same five Photographrwr comparisons at each step.

- [x] Store three full-precision affine rows including translation. Check identity, rotation, negative and non-uniform scale, shear and translation against the full matrix.
- [x] Pack the effective billboard width and outline depth bias as two IEEE binary16 values. Use [`unpack2x16float`](https://www.w3.org/TR/WGSL/#unpack2x16float) for full-precision shader arithmetic. Keep CPU bounds and framing consistent with the decoded values.
- [x] Check rounding, invalid values, edge coverage, depth ordering, capture and actual dynamic stride. Record any image differences and keep alignment-dependent byte savings separate from timing results.

##### Results based on `8a5c623`

**Transform** — [All five affine captures](../../../target/voxel-rendering/8a5c623/affine/images.txt) matched E1 byte for byte. Bevy’s transposed affine representation supplies three full-precision rows. The shader multiplies the skinned homogeneous position by these rows to preserve translation without storing the constant fourth row.

**Dimensions** — [Direct binary16 encoding](../../../target/voxel-rendering/8a5c623/half/images.txt) rounded the default outline width from 1.9 to 1.900390625. The [RGBA comparison](../../../target/voxel-rendering/8a5c623/half/difference.txt) found 47 changed pixels on the agent, 52 on the panda, 70 on the cowboy, 239 on the skeleton overlay and 48 on the Workshop model at 640 × 640. Store width in tenths instead. The low half holds 15 or 19 for the default passes, and the high half holds depth bias in world units. The [migration notes](../../../docs/workspace-migration.md#character-uniform) cover rounding, saturation and invalid settings.

**Visual result** — With width in tenths, [all five final PNGs](../../../target/voxel-rendering/8a5c623/tenths/images.txt) matched E1 byte for byte. Keep the [render commands](../../../target/voxel-rendering/8a5c623/tenths/requests.txt) and [debug binary hash](../../../target/voxel-rendering/8a5c623/tenths/hash.txt) for comparison.

**Layout** — The [offset tests](../../../crates/bevy_voxel_anim/src/render/uniform_tests.rs) cover affine rows starting at byte 0, outline colour at 48, pose and flags at 52, point offset at 56 and dimensions at 60. [Bevy’s GPU writer](../../../target/voxel-rendering/8a5c623/stride.log) on the RTX 5070 Ti reported 64-byte alignment.

| Character layout | Shader bytes | Stride | Fresh pair | 532 draws |
| --- | ---: | ---: | ---: | ---: |
| Full matrix and full-precision dimensions | 96 | 128 | 256 B | 68,096 B |
| Affine and half-precision dimensions | 64 | 64 | 128 B | 34,048 B |

The writer retained the grid capacity for the unchanged grid and on return to one character. Queue requests halved for this uniform buffer. Larger alignment requirements can erase that saving. Driver traffic and frame times remain unmeasured.

**Verification** — [Checks and exit codes](../../../target/voxel-rendering/8a5c623/checks.txt) cover formatting, locked all-target checks, strict Clippy, plugin documentation, 52 standalone tests and 257 workspace tests. Fixed a documentation warning and a stale lint expectation, then reran strict Clippy successfully. Of 17 ignored workspace tests, 13 passed separately, covering the uniform writer, pooled storage, the GPU drawing and frustum-edge fixture, F12, Photographrwr and installed content. Leave material sharing for 6A.3.

#### 6A.3 — Share the Bevy material

- [x] Reduce `SkinnedBillboardMaterial` to two read-only `Handle<ShaderBuffer>` fields. Use group 3 binding 0 for points and binding 1 for poses. Keep `MaterialPlugin`, `MeshMaterial3d` and `SetMaterialBindGroup<3>` for B. Both live and frozen spawns acquire a material through the same helper.
- [x] Cache by the pair of logical asset IDs **(point page, pose buffer)**. Offsets, model IDs, pose slots, colour settings and pass roles belong to the draws. Reuse the same material for both passes and all compatible characters. Scope the cache to the app and release unused entries so it cannot keep old pages or frozen poses alive.
- [x] Let Bevy refresh material bindings when a backing GPU buffer changes under the same asset ID. Test point page growth and pose table growth independently. Force a second point page with a small test limit. Verify that a frozen pose on the same page gets a separate material and that repeated captures return to the original live count.
- [x] Update tests that currently expect distinct material assets. Assert shared handles for compatible draws and independent appearance, transforms and playback. Check the render-world material binding against the child's current page and pose buffer after replacement.

**Exit** — The vanilla grid uses one live voxel material for one compatible pair. A single character can change its appearance without modifying that material or another character.

##### 6A.3 results · Based on `96752b5`

**Grid** — [Installed catalogue checks](../../../target/voxel-rendering/96752b5/installed.log) found a single material ID across all 532 vanilla draw children (266 models). The same check passed on both grid entries for winter (23 models), WW2 (217) and the Workshop catalogue (184). Each draw’s point page and pose buffer matched its material. The [small-page fixture](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs) used a two-point limit to force a second material, verified reuse at different offsets and isolated a new pose buffer on the original page.

**Ownership** — [Live spawns](../../../crates/bevy_voxel_anim/src/spawn.rs) and [frozen snapshots](../../../crates/bevy_voxel_anim/src/snapshot.rs) call [`BillboardBuffers::acquire_material`](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) once per pair of draws. The app’s `Assets<SkinnedBillboardMaterial>` collection acts as the cache. A linear search compares both buffer IDs only at spawn. Normally there is one live pair and one extra pair per concurrent photograph. Bevy upgrades the matching indexed asset ID to a strong handle. The cache holds no extra handles. If the number of distinct pages or simultaneous captures grows substantially, revisit lookup cost.

**Bindings** — Group 3 now binds the point page at 0 and the pose buffer at 1. The 64-byte group 2 record, direct draw path and appearance components are unchanged. The [GPU fixture](../../../tests/shared_index_buffer.rs) tracked the material ID, GPU buffer IDs and prepared bind group ID. The material survived independent replacements of the page and pose table, with a fresh bind group for each. Pixel checks covered the new point range, a ninth character beyond the original eight-row capacity, different poses, colour overrides, custom widths and frustum-edge outlines.

**Capture** — [F12 tests](../../../target/voxel-rendering/96752b5/f12.log) verified that the frozen pair shared one material with the same point page and a distinct pose buffer before switching live models. The four installed captures each returned to one material. The [five Photographrwr reference images](../../../target/voxel-rendering/96752b5/shared/images.txt) matched E1 byte for byte. [Commands](../../../target/voxel-rendering/96752b5/shared/requests.txt) and [debug binary hash](../../../target/voxel-rendering/96752b5/shared/hash.txt) are retained locally.

**Verification** — [Commands and exit codes](../../../target/voxel-rendering/96752b5/checks.txt) cover formatting, all-target checks, strict Clippy, plugin documentation, 53 standalone tests and 258 workspace tests. Ran 12 of the 17 ignored tests separately, including installed packages, rendering, capture and buffer growth. All passed. The material count measures sharing across live children. Group 3 selections remain for 6A.6.

#### 6A.4 — Record a Quick baseline

- [x] Run one full-grid vanilla Quick benchmark on B (`981866d`) with `cargo run --release --locked -- --benchmark --package game/vanilla`.
- [x] Save the release binary and record playing and paused median and p95 frame times. Flag any obvious regression before 6A.5.

**[Quick results](../../../target/voxel-rendering/981866d/quick.csv)** — One run, 250 samples per state. Median / p95 frame times were **1.997 / 2.521 ms playing** and **1.930 / 2.409 ms paused**. Zero material writes in both states. Cache misses held at 266 across three cycles. No obvious regression against the [earlier Standard results](#64-results--9181a3a). Reserve matched comparisons for 6A.6.

**[Run conditions](../../../target/voxel-rendering/981866d/quick.log)** — RTX 5070 Ti, Vulkan 617.42, 800 × 600, AutoNoVsync, 266 vanilla models, 562,442 points, local `running`, local transport 150°–175°, sticks off. [Release binary](../../../target/voxel-rendering/981866d/animatrwr-release.exe) and [verified SHA-256](../../../target/voxel-rendering/981866d/hash.txt) retained locally.

#### 6A.5 — Replace Bevy materials with custom bind groups

- [x] Carry forward the B child components, `Character` layout, WESL bindings, shared points, pose table and indexed draw command. Keep Bevy's `ShaderBuffer` assets, GPU preparation, resize copies and recovery path. Leave ordinary Bevy meshes, skeleton overlays, UI and view bindings alone.
- [x] In [the voxel renderer](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), define group 3 explicitly with the same two read-only vertex storage bindings as B. Initialise its layout and cache per render device. Extract both buffer references alongside the range, pose slot and character data.
- [x] Prepare groups in `RenderSystems::PrepareBindGroups` after GPU asset preparation and point and pose uploads. Resolve the actual `GpuShaderBuffer` values each frame. Cache by the pair of GPU `BufferId` values for this layout. Use a frame-local lookup or component so draws reuse the prepared group. Avoid creating groups inside the draw command.
- [x] Replace `SetMaterialBindGroup<3>` with a voxel render command. Require a current group, a ready point range, a valid pose row, a character uniform and an index prefix. Clear stale state on missing or replaced buffers. Skip incomplete draws and record `BillboardCapture` only after a successful submission. Retain per-view visibility and distinct entity acknowledgements.
- [x] Invalidate affected groups on point or pose growth even if asset IDs remain unchanged. Refresh after device recreation. Retire groups whose resources are no longer in use without rebuilding paused or temporarily culled scenes every frame. Verify old GPU buffers and frozen pose tables can be released.
- [x] Remove the voxel-specific `MaterialPlugin`, material cache, asset and component dependencies once both spawn paths use the new command. Audit [plugin exports and scheduling](../../../crates/bevy_voxel_anim/src/lib.rs), [viewer capture](../../../src/plugins/viewer/photo.rs), [headless preparation](../../../src/plugins/photographrwr/runtime.rs), [capture readiness](../../../src/plugins/photographrwr/capture.rs), tests and examples. Keep the pose upload ordering contract. Retain any stock material checks needed for skeleton overlays.
- [x] Update [LAB BENCH](../../../src/plugins/viewer/benchmark.rs) so the removed material event type is no longer required. Preserve timing CSV and cache counter meanings. Document how C reports the absence of voxel material assets. Measure component changes, group preparations and uploads independently.

**Exit** — The voxel path uses zero Bevy material assets. All compatible draws share a prepared group. Growth, resource loss or capture cleanup cannot leave a stale group available for submission.

##### 6A.5 results · Based on `5738eae`

The [group 3 cache](../../../crates/bevy_animated_pointclouds/src/render/bindings.rs) prepares one group per visible GPU point page and pose table pair. Both render children still use the same 64-byte character layout and submit separately. Live and frozen draws use `BillboardBuffers` directly. The [migration guide](../../../docs/workspace-migration.md#custom-voxel-bind-groups) covers the removed material API and unchanged `UploadMaterials` scheduling label.

| Check | Evidence |
| --- | --- |
| Sharing and retirement | On each of [two fresh devices](../../../target/voxel-rendering/5738eae/groups2.log), four requests across two pages and a frozen pose produced three groups. Dropping the spill page and capture left one. Culling and restoring the live pair reused its group. Removing either GPU buffer or all requests cleared the group. This exercised fresh device setup without forcing a live driver failure. |
| Growth and uploads | The [indexed draw test](../../../tests/shared_index_buffer.rs) checked pixels and group identity across independent point and pose buffer replacements under stable asset IDs. The [pool test](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs) read back page contents after growth, recycling and recovery. |
| Capture | [Five PNGs](../../../target/voxel-rendering/5738eae/custom/images.txt) matched E1 byte for byte. Both F12 tests passed. Four repeated captures each added one temporary group and released it after readback. Frozen draws retain one 1,088-byte CPU pose row for validation and device recovery until cleanup. |
| Diagnostics | [Playback tests](../../../crates/bevy_voxel_anim/tests/playback.rs) separated changes to both appearance components from pose buffer events. A palette toggle changed both components and zero buffers. A pose change modified one buffer and neither component. LAB BENCH reports `voxel_bindings mode=custom material_assets=0` in place of material events. Timing CSV and cache counters are unchanged. Measure per-frame GPU upload bytes and binding changes separately in 6A.6. |

**[Verification](../../../target/voxel-rendering/5738eae/checks.txt)** — Final formatting, all-target workspace check, strict Clippy and plugin documentation passed. All 256 workspace and 51 standalone plugin tests passed. Of 18 ignored workspace tests, 13 ran separately and passed, covering GPU resources, installed packages and capture. The log retains earlier development failures and successful reruns. No matched performance comparison yet.

#### 6A.6 — Measure C against B and E1

**Deferred with 6A.7** — Proceed directly to [6B.1](#6b1--combine-main-and-outline-data). If revisited, use the original two-child C revision `b9eacfe` against B and E1. Keep the effect of changing draw count separate from binding ownership.

- [ ] Repeat the [comparison protocol](#binding-comparison-protocol) with B and C. Compare C to E1 under matching conditions. Keep the B and C appearance layout, draw count and workload identical. Attribute differences to measured preparation, extraction or submission costs only where the evidence supports it.
- [ ] Stress simultaneous viewer and capture cameras, alternating pages, frozen and live poses, growth under stable asset IDs, repeated captures, device recreation and missing resources. Record groups built and retired and any excess memory retained after returning to one character. Compare the complexity of cleanup and public API changes with B.

**Exit** — Report what custom binding ownership adds beyond sharing a Bevy material. Preserve C as a separate reproducible revision for review.

#### 6A.7 — Choose the direct renderer

- [ ] Summarise E1, B and C in one table. Include visual parity, resource ownership, measured changes, uncertainty, migration cost and suitability for later indexed or indirect submission. Keep B available if C adds maintenance costs without a useful benefit. Retain E1 as the fallback if either approach breaks the required behaviour.
- [ ] Record the choice in the review log. For the chosen approach, update the [README](../../../README.md), [migration guide](../../../docs/workspace-migration.md) and test instructions. Include how to customise one character, read bounds and poses, and freeze a capture. Remove superseded paths only after review.

**Scope** — This decision covers binding ownership only. C is the working baseline for Stage 6B. Its performance relative to B remains unmeasured under matched conditions.

#### Binding comparison protocol

Use this checklist in 6A.6 for the matched comparison.

| Check | Evidence required for each build |
| --- | --- |
| Output | Compare the [five E1 PNGs](#64-results--9181a3a), a moving sequence and fixed-pose outlines using the [Photographrwr workflow](../../skills/photographrwr/SKILL.md). Require pixel parity under matched conditions. Investigate any difference. |
| Independent draws | Repeat the [shared index GPU test](../../../tests/shared_index_buffer.rs), mixed clips and phases, different settings on the same model, adjacent equal-sized allocations, multiple pages, growth across the 16,384-quad boundary and repeated despawn and respawn. |
| Capture and lifecycle | Run both F12 tests, installed package switches, headless catalogue reuse, embedded fallback and standalone plugin checks. Verify frozen images remain unchanged while live poses, settings or models change. Check for missing draws, validation errors and retained resources. |
| Binding diagnostics | In separate untimed runs, count live materials, unique buffer pairs, group creation and retirement, group 3 identity changes in draw order, group 2 offset changes, per-view draw counts and point, pose and character upload bytes. Include first entry, playing, paused, warm re-entry and capture. Distinguish command invocations from effective changes. |
| Timings and memory | Use the [LAB BENCH workflow](../../skills/benchmark-lab-bench/SKILL.md) and [Stage 8 protocol](#stage-8--verify-and-decide). Alternate at least three matched Standard pairs per view and comparison. Retain the 266-model, 562,442-point vanilla workload. Report median, p95, paired changes, variation, peak working set and reserved GPU bytes. Recheck paused p95 and partial cold entry. Repeat in reverse order if conditions drift. |
| Build quality | Run `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked`, `cargo test -p bevy_voxel_anim --locked` and `cargo clippy --workspace --all-targets --locked -- -D warnings`. Record ignored GPU and installation tests separately. |

### Stage 6B — Compare draw submission options

**Next experiment** — Keep the character root and give it one render child. Submit the main voxels and depth-aware outline together in Bevy's existing opaque pass. Use the first instance for the main image and the second for the outline. Keep C's custom bind groups, shared index buffer, pooled points and independent pose slots.

| Fully visible vanilla grid · one view | C at `b9eacfe` | Target |
| --- | ---: | ---: |
| Render children and queued voxel items | 532 | 266 |
| Dynamic character uniforms | 532 | 266 |
| Indexed draw calls | 532 | 266 |
| Instances per call | 1 | 2 |
| Billboard quads across both layers | 1,124,884 | 1,124,884 |

The expected saving is CPU work in extraction, culling, queueing and submission. Both instances still skin and expand every visible point. Measure the GPU cost separately, especially where a larger combined bound admits extra work at the edge of a view.

#### 6B.1 — Combine main and outline data

- [x] Preserve a release build and reference captures from `b9eacfe`. Record the existing draw counts and effective uniform stride. Use this revision for all comparisons below.
- [x] Define one [appearance component](../../../crates/bevy_voxel_anim/src/appearance.rs) for both layers. Preserve independently configurable widths, outline colour, depth bias and bone colour overrides. Inventory callers that select children by `outline_mode` or expect two entity IDs.
- [x] Prototype a 64-byte [character uniform](../../../crates/bevy_animated_pointclouds/src/render/mod.rs). Keep the 48-byte affine transform, RGBA8 colour and 32-bit point offset. Pack both widths in tenths as two binary16 values. Try the remaining word as 16 pose bits, one palette bit and 15 bits for the non-negative binary16 depth bias. Canonicalise signed zero and strip the sign only after validation. Derive the layer from the instance index.
- [x] Test Rust and WESL decoding against the current rounding, invalid inputs, zero and maximum bias, default widths 1.5 and 1.9, custom widths and pose slot 65,535. Check actual dynamic alignment. If packing compromises correctness, measure a wider record before deciding.

**6B.1 baseline** — Only the plan changed between `b9eacfe` and `bf026b4`. Saved the [release binary hash](../../../target/voxel-rendering/b9eacfe/baseline/hash.txt), [five matching reference PNGs](../../../target/voxel-rendering/b9eacfe/baseline/images.txt) and [stride test](../../../target/voxel-rendering/b9eacfe/baseline/stride.log). The RTX 5070 Ti used 64-byte records at 64-byte offsets. The current two draws per fully visible character imply 532 calls and 34,048 uniform bytes for the vanilla grid. Confirm live draw counts in 6B.4.

**Combined appearance** — [`Character`](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) now carries both layers in each 64-byte group 2 record. The main child supplies its own width and palette. The outline child supplies its independently computed width, colour and depth bias. Both draws select the layer with `instance_index` using ranges `0..1` and `1..2`. This isolates the [new packing](../../../docs/workspace-migration.md#character-uniform) from any reduction in draw count. A malformed dimension invalidates the linked pair.

**Callers for 6B.2** — Replace the two [spawned children](../../../crates/bevy_voxel_anim/src/spawn.rs), per-child [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs), `OtherPass` lookup and temporary `BillboardLayer` selector together. Migrate [snapshot and capture tracking](../../../crates/bevy_voxel_anim/src/snapshot.rs), [Photographrwr preparation](../../../src/plugins/photographrwr/runtime.rs), [submission checks](../../../src/plugins/photographrwr/capture.rs) and [F12](../../../src/plugins/viewer/photo.rs) from two IDs to one. Review [playback](../../../crates/bevy_voxel_anim/tests/playback.rs), [viewer counts](../../../src/plugins/viewer/tests.rs), [edge settings](../../../src/main.rs) and [GPU fixtures](../../../tests/shared_index_buffer.rs) when replacing the public per-child settings.

**6B.1 verification** — The [updated stride test](../../../target/voxel-rendering/b9eacfe/stride1.log) confirmed 64 bytes. [Rust tests](../../../crates/bevy_voxel_anim/src/render/uniform_tests.rs) checked the exact byte layout, independent rounded widths, pose slots 0 and 65,535, overflow, palette selection, signed zero, saturation and all 31,744 non-negative finite binary16 bias encodings. All [five release PNGs](../../../target/voxel-rendering/b9eacfe/release/images.txt) matched the saved baseline byte for byte. [Checks](../../../target/voxel-rendering/b9eacfe/checks.txt) passed for formatting, workspace all-target checks, strict Clippy, 257 workspace tests and 52 standalone plugin tests. Nine of 18 ignored tests passed separately, including GPU stride, shared indices, F12 and Photographrwr.

#### 6B.2 — Submit both layers in one draw

- [x] Update [live spawns](../../../crates/bevy_voxel_anim/src/spawn.rs) and [frozen snapshots](../../../crates/bevy_voxel_anim/src/snapshot.rs) together. Share one transform, point allocation, pose slot and appearance record. Remove peer links and extract and queue one opaque item per visible character per view.
- [x] Compute one conservative [animated bound](../../../crates/bevy_voxel_anim/src/bounds.rs) and camera fit using the larger rounded width and existing depth allowance. Cover custom settings where the main billboard is larger.
- [x] In [DrawCharacter](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), validate the group, point range, pose, uniform and index prefix once. Bind groups 2 and 3 once and issue `pass.draw_indexed(0..count, 0, 0..2)`. Keep the six-index prefix per voxel and base vertex zero.
- [x] Read `@builtin(instance_index)` in the [vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl). Instance 0 uses main width and voxel or bone colour. Instance 1 uses outline width, colour and the existing reverse-Z adjustment. Keep model-local point and corner lookup unchanged.
- [x] Change `BillboardCapture`, F12 and Photographrwr to track the intended single entity per view. Acknowledge only after submitting both instances in one call. Test wrong views, stale entities, missing resources and frozen pose cleanup. Keep skeleton overlay readiness independent.

**6B.2 implementation · Based on `474660b`** — Live and frozen characters each use one billboard entity, one `SkinnedUniforms` and one 64-byte record. The shader already selected the two layers by instance index in 6B.1. The [draw command](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) now issues `0..2` together. Culling and camera fitting use the larger decoded width. Framing retains the outline depth allowance. [API migration](../../../docs/workspace-migration.md#character-uniform) removes `outline_mode` and replaces the paired capture IDs with one entity per view.

**Uniform capacity** — The [GPU writer test](../../../target/voxel-rendering/474660b/stride2.log) used 17,024 bytes at 266 records on the RTX 5070 Ti, down from 34,048 at 532 records. Capacity remained at 17,024 bytes on return to one record. This test exercises Bevy's buffer writer. Measure live draw counts and timing in 6B.4.

**[6B.2 verification](../../../target/voxel-rendering/474660b/checks.txt)** — Formatting, all-target workspace check, strict Clippy, plugin docs, 255 workspace tests and 50 standalone tests passed. The log includes the initial Clippy finding in an F12 test and the successful reruns. Ran 13 of 18 ignored tests separately, including GPU bindings, uniform stride, indexed draws, installed grids, F12 and Photographrwr. All passed. The full visual comparison against `b9eacfe` remains for 6B.3.

#### 6B.3 — Verify visual parity and visibility

**Deferred** — The user confirmed `cargo dev` on `e336454`. Keep the following checks available for the `b9eacfe` comparison. Use `e336454` for all 6C controls.

- [ ] Match the five reference PNGs, moving sequence and [outline references](../../../docs/outline-baseline/README.md) against `b9eacfe`. Inspect internal contours, overlapping characters, equal-depth ties, zero bias, MSAA and transparent edges. Investigate any pixel changes from drawing both layers consecutively.
- [ ] Check partial views where only an outline intersects the frustum. Exercise mixed models, independent animation clocks, colour overrides, page and pose growth, the 16,384-quad boundary, repeated F12 during playback and simultaneous live and capture cameras.
- [ ] Update standalone plugin tests, examples and migration notes for one child and the capture API. Run the [build quality checks](#binding-comparison-protocol) and review `cargo dev` before timing. If ordering causes a regression, isolate it with two draws from one entity before considering a fallback.

#### 6B.4 — Measure and review

- [ ] Compare C and the prototype using the [matched runs](#binding-comparison-protocol) on full and partial grids. Count render children, queued items, draw calls, instances, group selections, actual uniform bytes and extra edge work in untimed runs. Keep model and voxel totals unchanged.
- [ ] Compare extraction, culling, queue and submission time, GPU time where available, playing and paused median and p95, and grid transitions. Record variability and any changes to the standalone API.

**Review** — Confirm 266 indexed draws with two instances each in the full grid, with matching images and reliable captures. Decide together whether the measured benefit and simpler ownership justify adoption. Keep `b9eacfe` available if the experiment regresses rendering or performance.

#### Batching across characters

6B.2 combines two layers of **one** character. Batching across characters lets several characters share a submission while keeping different models, transforms, clips, playback times and colours. [6C](#stage-6c--shared-character-storage-table) prepares the data. Keep 7B compute skinning in both E5 and E6. Use E5 as the submission reference for E6. Keep E2–E4 and E7 as alternatives.

| Option | Approach | Trade-off |
| --- | --- | --- |
| E2 · Same-model instancing | Draw compatible characters sharing a model with two instances per character, one per layer. | Useful for repeated characters with independent poses. Little grouping in a catalogue of unique models. |
| E3 · Group by point count | Instance different models using the same index prefix and individual point offsets. | Exact counts limit grouping. Wider buckets require padding and safe tail handling. |
| E4 · Fixed-size block instancing | Each instance pair maps to a character and a block of points. Start with 64 quads per block. | Can combine heterogeneous models per compatible page and pass. Adds a lookup and unused vertices in the final block. |
| [E5 · CPU-built multi-draw indirect](#stage-6d--cpu-built-multi-draw-indirect) | Write one indexed argument record per character or instanced group. Submit compatible commands together. | Exact point counts. Requires shared bindings and a reliable character index. Backend emulation may erase the CPU gain. |
| [E6 · GPU-built indirect counts](#stage-7a--gpu-built-indirect-commands-and-counts) | Generate visible commands and counts in compute. | Extra dispatch and compaction work when most characters are visible. |
| E7 · Render bundles | Replay recorded direct draws for stable scenes. | Buffer replacement, visibility changes and Bevy render state complicate reuse. |

If revisiting E4, compare padding and metadata at 32, 64, 128 and 256 points per block. Clip unused tail quads before any out-of-range fetch. Include a repeated model and a mixed roster with independent clips and phases.

### Stage 6C — Shared character storage table

**Question** — Can we remove the per-draw dynamic offset and avoid uploading unchanged characters while preserving the current image and one direct draw per visible character?

Keep the 64-byte [`Character` layout](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), shared index buffer, two instances, CPU visibility, existing [group 3 bindings](../../../crates/bevy_animated_pointclouds/src/render/bindings.rs) and [pose uploads](../../../crates/bevy_voxel_anim/src/poses.rs). Replace the group 2 dynamic uniform with a storage array. Bind the whole array without a dynamic offset. Consecutive compatible draws can reuse the same binding.

#### Buffer access and ownership

**The character table is read-only in every shader.** The CPU owns the records. Start with `BufferUsages::STORAGE | BufferUsages::COPY_DST` and upload through the render queue. Add `COPY_SRC` only if resizing by GPU copy or reading back for diagnostics. Shader access and copy permissions are separate. See [WGSL resource bindings](https://www.w3.org/TR/WGSL/#resource-layout-compatibility) and [wgpu buffer usages](https://docs.rs/wgpu/latest/wgpu/struct.BufferUsages.html#associatedconstant.COPY_DST).

| Buffer | Writer | Reader |
| --- | --- | --- |
| Character records | CPU uploads changed rows | Vertex shader and, if needed later, compute shaders |
| Point pages and pose tables | Existing upload paths | Vertex shader or skinning compute shader |
| E5 indirect arguments | CPU uploads commands | Indexed indirect draw |
| E6 indirect arguments and counts | Compute shader per view and compatible group | Indexed indirect draw with count |
| Posed voxel centres | Skinning compute shader | Both billboard instances |

```mermaid
flowchart LR
    A[Transform, appearance or allocation changed] --> B[Upload changed character rows]
    B --> C[Group 2 · Read-only character table]
    P[Animation advances] --> T[Group 3 · Pose table]
    V[CPU visibility per view] --> D[Direct draw · Two instances]
    D --> I[Instance index selects character and layer]
    I --> S[Vertex shader]
    C --> S
    T --> S
    G[Group 3 · Point page] --> S
    S --> O[Main and outline]
```

#### 6C.1 — Establish the table and slot lifetime

- [x] Preserve a release build and matched captures from `e336454`. Record the current group 2 layout, extraction and upload path, visible draws and buffer capacity. Keep the comparison on the same adapter and settings.
- [x] Define a render-world slot per live or frozen billboard entity. Keep character slots independent of pose rows. Multiple frozen photographs can each use pose row zero in different buffers. The same character seen by two cameras should reuse its row.
- [x] Verify Rust and [WESL](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) storage layout, 64-byte array stride, vertex storage binding limits and checked instance arithmetic. Keep point counts and page identity in draw metadata. The record already contains the point offset and pose slot.
- [x] Protect slots from stale entity generations and queued work. Handle first insertion, temporary culling, capture cleanup, despawn, slot reuse, growth and device recovery. Rebuild the group when its backing buffer changes. Start with full uploads to isolate the binding change.

**Uniform baseline · `e336454`** — Saved the release executable, commands, hashes and five 640 × 640 PNGs under `target/voxel-rendering/e336454/baseline/`. Only the plan changed by `481ca22`. The agent, panda, pink cowboy, sticks and Workshop captures match the earlier references byte for byte. Extraction copies validated visible characters into render components. Bevy's `UniformComponentPlugin` uploads them each frame. Group 2 binding 0 is a vertex uniform with a per-draw dynamic offset.

A separate instrumented build from `git archive e336454` counted successful indexed submissions and actual uniform allocations. Quick, 800 × 600, running, AutoNoVsync, RTX 5070 Ti Vulkan. Logs are in `target/voxel-rendering/e336454/{full,partial}.log`. Use these runs for counts only.

| View | Draws per settled frame | Group 2 capacity | After exit |
| --- | ---: | ---: | ---: |
| Initial single | 1 | 64 B | — |
| Full grid | 266 | 17,024 B | 17,024 B |
| Partial grid | 171–173 | 11,072 B | 11,072 B |

**Table and layout** — [CharacterTable](../../../crates/bevy_animated_pointclouds/src/render/instances.rs) keys rows by the complete render entity, including generation. Extraction requests each valid row before checking visibility. Cameras share the same row, and separate captures keep independent rows even when each pose buffer uses row zero. Draw metadata retains the point count and page identity.

The two-record storage test checks Rust bytes against `encase` and the field order and types in WESL. Three affine vectors and four packed words occupy 64 bytes per row. The read-only vertex binding has no dynamic offset. Capacity respects the device buffer and binding sizes, addressable memory and the exclusive end of `2*s..2*s+2`. The vertex stage needs two storage bindings for points and poses, one for characters and a fourth when Bevy stores visibility ranges in a storage buffer.

**Lifecycle** — Debug builds prepare the storage table alongside the uniform renderer. Release builds skip the extra table and uploads. Both still draw from uniforms until 6C.2. Each frame reconciles the extracted set before reusing vacant rows, clears interior holes and trims trailing rows. Full writes follow previous queue submissions. GPU capacity grows geometrically within device limits. A replacement buffer gets a new bind group. Empty tables drop the binding and retain buffer capacity. Bevy recreates the resource on render startup.

Tests cover duplicate requests, distinct captures, culling, invalid input, removal, generation reuse and exhaustion. GPU readback checked full records, binding reuse, growth and the previous allocation on two independently initialised devices. F12 capture and cleanup passed. Device recreation was tested without forcing a driver loss.

**Verification** — Formatting, workspace all-target checks, strict Clippy, workspace tests and standalone plugin tests and docs passed. The additional GPU checks covered character storage, uniform stride, point pool growth, group 3 bindings, shared indices, two F12 cases and five Photographrwr cases. See `target/voxel-rendering/e336454/checks.txt` and the final run logs ending in `2.log`. The uniform test also confirmed a 17,024-byte write after returning to one character. No timing comparison yet.

#### 6C.2 — Select the character with the instance index

```wgsl
@group(2) @binding(0)
var<storage, read> characters: array<Character>;

// Inside the vertex entry point
let character = characters[in.instance_index >> 1u];
let is_outline = (in.instance_index & 1u) != 0u;
```

- [x] Rename the `@builtin(instance_index)` input from `layer` to `instance_index` to reflect both roles. Keep the existing `vertex_index` calculation and zero base vertex for the shared index prefix.
- [x] For slot `s`, draw `2*s..2*s+2` with the existing `6 * point_count` indices. Slot 3 uses instances 6 and 7 even when it is the first visible character. Keep one submission and capture acknowledgement per visible character per view.
- [x] Test non-consecutive slots, swapped draw order, mixed point pages, independent clocks, mirrored transforms, bone colours, F12 and Photographrwr. Reject stale or uninitialised rows before drawing. Compare against the uniform control before changing upload frequency.

**Draw selection · based on `97901f2`** — Both builds now use the shared table for group 2. The render command resolves the full render entity against the uploaded rows, checks the pose slot and point allocation, then submits the indexed pair and acknowledges capture once. A missing entity, invalid range or pending table skips the draw. The table supplies the CPU pose slot check too, so the dynamic uniform plugin, offsets and duplicate extracted character component are gone. Full uploads continue each frame.

**Comparison · corrected in 6C.3d** — The original `97901f2/table/` executable reused the earlier uniform probe through Cargo’s shared build cache. Use the rebuilt `64e82d3` full-upload control under `target/voxel-rendering/d4446f9/control-images/`. Its five release PNGs match the saved `e336454` images byte for byte on the same RTX 5070 Ti Vulkan adapter. A GPU test resolved slots 3 and 1 in both orders with holes at 0 and 2, then checked entity generation reuse and rejected rows before upload. The shared index image test now mirrors one of the independently sampled twins and checks its surface, bone colours and outline.

A separate copy under `target/voxel-rendering/97901f2/mixed/` capped pages at 16,385 records to force the large model onto another page. The same pixel checks passed through growth, despawn and respawn with two simultaneous GPU binding pairs (`mixed.log`). The production page limit is unchanged.

**Checks** — Release build, formatting, workspace all-target check, strict Clippy, workspace tests, standalone plugin tests and docs passed. The additional tests covered both table cases, group 3, shared indices, pool growth, two F12 cases and five Photographrwr cases. See `target/voxel-rendering/97901f2/checks.txt` and the corresponding logs.

#### 6C.3 — Upload only changed records

**Goal** — A stationary grid should need zero group 2 writes while its characters animate. Keep `64e82d3` as the full-upload control. Preserve the 64-byte layout, slot ownership, shader and direct draws from [6C.2](#6c2--select-the-character-with-the-instance-index).

##### 6C.3a — Detect changed rows

- [x] In [`CharacterTable::sync`](../../../crates/bevy_animated_pointclouds/src/render/instances.rs), reuse the CPU records in `RawBufferVec<Character>`. Compare the previous 64 bytes with the newly packed record before replacing it. Bevy change ticks alone can flag identical values.
- [x] Track dirty slots in reusable scratch space. Always initialise new and recycled slots, even when their bytes match the previous occupant. Remove retired slots from pending writes and discard indices beyond the trimmed table length.
- [x] Test each field independently, including a colour or width edit that rounds to the same packed value. A changed point offset or pose slot affects the record. A page change at the same offset, a new point count or a different group 3 binding belongs to draw metadata. Keep future indirect command invalidation separate.
- [x] Initially retain full writes and check that the predicted dirty set matches the expected slots across insertion, culling, removal and reuse.

**6C.3a results · based on `64e82d3`** — A reusable flag per slot records pending changes in row order. The renderer still writes the full populated span. Tests changed each of the 16 words independently and verified that rounding-equivalent colour and width edits, culling and changes to page, point count or pose buffer at fixed offsets leave the row clean. A recycled slot requires a write even with identical bytes. GPU readback confirmed both rows when only the frozen character changed.

Formatting, workspace all-target checks and strict Clippy passed. The standalone plugin suite passed 55 tests with five ignored. Both character-table GPU tests passed separately. Logs are under `target/voxel-rendering/64e82d3/`.

##### 6C.3b — Plan contiguous writes

- [x] Build a small, testable planner that returns no writes, contiguous row ranges or one full write. Process slots in ascending order regardless of extraction order. Merge adjacent rows and avoid duplicate writes.
- [x] Test empty, unchanged, single, adjacent, scattered and all-changed inputs. For example, slots `[7, 3, 4, 3]` give `3..5` and `7..8`, two writes totalling 192 bytes.
- [x] Compare the range count and bytes with a full write of `rows.len() * 64`. Retained GPU capacity can be larger. Start with exact ranges for partial changes, then use the measurements in 6C.4 to decide whether fragmented updates warrant an earlier switch to a full write.

**6C.3b results · based on `9926ffc`** — [`planned_writes`](../../../crates/bevy_animated_pointclouds/src/render/instances.rs) walks the dirty flags in slot order and yields a half-open range for each contiguous run. It needs no sorting or additional allocation. These are predicted writes for an existing 266-row buffer. The renderer still submits one full write of 17,024 bytes.

| Changes | Planned writes | Planned bytes |
| --- | ---: | ---: |
| None | 0 | 0 |
| Slots `[7, 3, 4, 3]` | 2 | 192 |
| Every other row | 133 | 8,512 |
| All rows | 1 | 17,024 |

The GPU test also checked that shrinking the populated span to one changed row plans just 64 bytes despite retained capacity. Keep exact ranges until 6C.4 measures the cost of fragmented writes. Formatting, workspace all-target checks, strict Clippy, 57 standalone plugin tests and two separate GPU tests passed. Logs are under `target/voxel-rendering/9926ffc/`.

##### 6C.3c — Submit writes and preserve readiness

- [x] In `CharacterTable::upload`, reserve capacity before selecting writes. On first allocation, growth or device recovery, upload the entire populated span and bind the current buffer. A replacement buffer has no valid unchanged rows.
- [x] Use `RawBufferVec::write_buffer_range` for partial writes. Pass half-open **row indices** and check each range against `rows.len()`. Keep `write_buffer` for full uploads. On a range failure, restore the complete span or keep the table unavailable and retry a full upload.
- [x] On an unchanged frame, reuse the valid binding and restore draw readiness without a queue write. Keep empty tables unbound. Clear pending changes only when the current buffer is ready. Verify stale entities cannot draw or acknowledge a capture.
- [x] Read back GPU bytes after sparse updates, slot reuse and growth. Confirm untouched live rows survive, changed rows match their packed CPU records and the bind group stays stable while the buffer stays bound.

**6C.3c results · based on `4b68f87`** — [`CharacterTable::upload`](../../../crates/bevy_animated_pointclouds/src/render/instances.rs) reserves capacity first and checks the current buffer ID. A new binding requires a full write, including unchanged live rows after growth. Otherwise the renderer writes the planned ranges, skips the queue on clean frames and keeps the group. It checks partial ranges against the populated length. A failed or out-of-bounds range triggers a full write after any ranges already queued.

GPU readback covered two disjoint ranges (`0..2` and `4..5`), a clean frame, slot reuse and growth on two independently initialised devices. The sparse test left a retired row between updates. Its GPU bytes stayed untouched until reassignment, while the old entity remained ineligible to draw. The [draw command](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) skips unavailable rows before submission and capture acknowledgement. A forced range beyond the CPU slice but within GPU capacity verified full recovery.

Formatting, workspace all-target checks, strict Clippy, 57 standalone plugin tests and four separate GPU tests passed. Logs are under `target/voxel-rendering/4b68f87/`. Actual viewer write counts and matched captures remain for 6C.3d.

##### 6C.3d — Verify uploads in the viewer and captures

- [x] In untimed runs, record live rows, populated span, dirty rows, actual queue calls, bytes written and the reason for any full write. Count character, pose and point uploads separately. Check the following cases.

| Scenario | Expected group 2 behaviour |
| --- | --- |
| First full grid entry | Initialise every live row. A dense 266-row table occupies 17,024 bytes. |
| Settled playback, pause, camera movement or temporary culling | Zero writes while packed records stay fixed. Verify poses keep advancing during playback. |
| One changed transform or appearance | One 64-byte write when the packed value changes and the buffer is stable. |
| Several moving characters | Adjacent slots coalesce. Compare scattered writes with the cost of one full upload. |
| Grid exit, warm re-entry and F12 | Initialise returning or frozen characters before drawing. Check that releasing a capture leaves the live rows intact. |

- [x] Repeat the [shared index image test](../../../tests/shared_index_buffer.rs), F12 tests and five matched Photographrwr captures. Compare with the [6C.2 evidence](#6c2--select-the-character-with-the-instance-index) and run the build checks in the [comparison protocol](#binding-comparison-protocol).

**Acceptance** — Record the write counts and bytes, confirm zero character uploads during settled stationary playback and verify image parity. Keep the timing comparison and adoption decision in 6C.4.

##### 6C.3d results · `d4446f9`

**Settled playback met the target.** Both full and partial grids made zero character writes in all 250 playing and 250 paused samples per view. Each playing frame still updated 266 poses. The full grid issued 266 draws per frame and the partial view issued 171–173 while playing. Both retained 266 live character rows in a span of 266, with room for 512.

The isolated diagnostic build ran Quick at 800 × 600 with AutoNoVsync, vanilla `running`, 562,442 points, local transport 150–175°, sticks off and RTX 5070 Ti Vulkan 617.42. A third run scripted camera and character motion during pause. Use these runs for upload counts only. Sizes below are bytes per frame or event.

| Scenario | Live / span | Dirty | Character writes × bytes | Pose bytes | Point bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Initial single | 1 / 1 | 1 | 1 × 64, first binding | 1,088 mapped | 16,072 |
| First grid | 266 / 266 | 266 | 1 × 17,024, growth | 289,408 mapped | 4,483,464 |
| Settled playback | 266 / 266 | 0 | 0 | 289,408 queued | 0 |
| Paused, including 40 camera-only frames | 266 / 266 | 0 | 0 | 0 | 0 |
| Move one character | 266 / 266 | 1 | 1 × 64 | 0 | 0 |
| Move five adjacent slots | 266 / 266 | 5 | 1 × 320 | 0 | 0 |
| Move alternating slots | 266 / 266 | 133 | 133 × 64 | 0 | 0 |
| Move every character | 266 / 266 | 266 | 1 × 17,024, all changed | 0 | 0 |
| Each of three exits | 1 / 1 | 1 | 1 × 64, new owner | 1,088 mapped | 0 |
| Each of three warm entries | 266 / 266 | 266 | 1 × 17,024, new owners | 289,408 mapped | 0 |

Counters recorded successful character and point writes at the call sites. One initial point upload and 265 on first grid entry account for all 4,499,536 point bytes. Pose bytes come from extracted data lengths. Bevy 0.20.1's `GpuShaderBuffer::prepare_asset` maps new allocations and queues one write when the prepared buffer ID stays the same. No range fallback occurred.

**F12** — Seven captures across both tests each initialised a frozen 1,088-byte pose. The first capture per test grew the character buffer and wrote 128 bytes. Later captures wrote 64 bytes for a single new row or 128 when both rows changed. All seven cleanup frames made zero character writes. The live character remained drawable in six cases and the deliberate live despawn left no draws in the seventh.

**Build provenance and parity** — The first shared-index run found two pages. Cargo's cached dependency paths pointed to the earlier forced two-page experiment in debug and the uniform draw probe in release. Retired the affected cache fingerprints, rebuilt the workspace plugin and confirmed the new binary contains the changed-row path. Rebuilt `64e82d3` from its archive using distinct package names. The five release PNGs match byte for byte across `e336454`, rebuilt `64e82d3` and `d4446f9`. For 6C.4 isolate build outputs by revision or use distinct package identities and verify each executable before measurement.

Local evidence under `target/voxel-rendering/d4446f9/` includes `full.csv`, `partial.csv`, `motion.csv`, `audit-f12.csv`, `report.py`, `verify.py`, `verified.txt` and the release builds in `control-images/` and `table/`. Disregard `discarded-probe/` and the superseded initial runs. Alternating rows saved half the bytes but needed 133 calls. Leave the trade-off for 6C.4.

**Verification** — Formatting, workspace all-target checks and strict Clippy passed. Workspace tests passed 262 with 22 ignored. The standalone plugin passed 57 with seven ignored. Separate runs passed the shared-index image test, two F12 tests, five Photographrwr tests and four character-table GPU tests. See `checks.txt` and the `verified` and `final` logs.

#### 6C.4 — Gap merging with an adaptive write budget

**Question** — How many character-buffer writes should we allow per frame before it becomes cheaper to resend some clean rows? In [6C.3d](#6c3d-results--d4446f9), alternating changes cost 133 calls for 8,512 bytes. A single write from the first through the last changed row would cost 16,960 bytes. Stationary playback already costs zero character writes.

Start with a configurable maximum of `B` writes per character table per frame. The planner adapts which gaps it crosses to the distribution of changes. Treat **eight writes as a trial value**. Measure whether one budget suits the viewer and larger plugin workloads. These limits apply to group 2 queue writes. Draw counts, point uploads and pose uploads stay independent.

##### 6C.4a — Plan the cheapest merges

- [x] Extend [`planned_writes`](../../../crates/bevy_animated_pointclouds/src/render/instances.rs) from the exact ranges in `d4446f9`. Keep zero writes for a clean table. Merge across clean gaps of at most `G` rows first. Start with `G = 1` so alternating rows coalesce. Use `G = 0` to isolate the effect of the budget.
- [x] If more than `B` ranges remain, merge across the shortest remaining gaps until the plan fits. Equivalently, preserve the largest `B − 1` gaps. Each crossed gap costs `64 × clean rows` extra bytes and removes one call. Break ties consistently by slot order.
- [x] Plan the entire update before issuing writes. Keep only the first and last dirty positions and the largest gaps in bounded, reusable scratch space. Emit ascending, non-overlapping half-open ranges. Exclude clean leading and trailing rows. Require `B ≥ 1`.
- [x] Test zero changes, one row, all rows, alternating rows, equal gaps, separated clusters, `B = 1`, exactly `B` ranges and `B + 1` ranges. For small masks, compare with exhaustive partitions to verify minimum extra bytes under the budget after the initial gap rule.

**Worked example** — Four changed runs have gaps of 5, 6 and 15 clean rows. With `G = 1` and `B = 3`, bridge the five-row gap for 320 extra bytes. Preserve the two larger gaps. The ninth range under an eight-write budget should likewise require only one additional merge.

**6C.4a results · based on `7c5fb6f`** — `budgeted_writes` consumes the exact runs once, retains up to `B − 1` gaps in a fixed stack array and emits the writes in slot order. Earlier gaps win ties. The planner is test-only until integration in 6C.4b. For the 266-row alternating mask, `G = 1` and `B = 8` predict one write of 16,960 bytes. The last clean row stays outside the write.

The planner matched the minimum row count from exhaustive legal partitions in all 46,080 cases (1,024 ten-row masks × nine gap sizes × five budgets). Formatting, workspace all-target checks and strict Clippy passed. The standalone plugin passed 59 tests with seven GPU tests ignored. GPU readback and timing remain for 6C.4b and 6C.4c respectively.

##### 6C.4b — Integrate and verify the writes

- [x] Feed the planned ranges into the existing upload path. A merged range can include clean live rows and unowned holes. Copy current CPU bytes and preserve slot ownership, readiness and capture checks. Keep full initialisation on allocation, buffer replacement or device recovery and full recovery after a failed range write.
- [x] Extend GPU readback tests across merged gaps, retirement, reuse, growth and unchanged frames. Confirm the image, binding identity and untouched live rows remain correct.
- [x] In untimed runs, record dirty rows, exact and merged range counts, calls issued, bytes transferred and extra clean bytes. Separate normal merges from full writes caused by growth or recovery. Keep diagnostics out of timed samples.

**6C.4b results · based on `f4f4cae`** — Existing buffers now use the trial settings `G = 1` and `B = 8`. The isolated diagnostic build counted successful queue writes in three Quick runs under the [6C.3d conditions](#6c3d-results--d4446f9). Each scripted edit and its reversal produced the same counts. Bytes are per update.

| Change | Dirty rows | Exact ranges | Merged ranges | Calls issued | Bytes | Extra clean bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Stationary or camera only | 0 | 0 | 0 | 0 | 0 | 0 |
| One character | 1 | 1 | 1 | 1 | 64 | 0 |
| Five adjacent | 5 | 1 | 1 | 1 | 320 | 0 |
| Nine spaced three slots apart | 9 | 9 | 8 | 8 | 704 | 128 |
| Alternating | 133 | 133 | 1 | 1 | 16,960 | 8,448 |
| Every character | 266 | 1 | 1 | 1 | 17,024 | 0 |

Full and partial views each made zero character writes over 250 settled playing and 250 paused frames. Pose updates continued at 289,408 bytes per playing frame. Full playback issued 266 draws and partial playback issued 171–173. Initial allocation wrote 64 bytes and first grid growth wrote 17,024 bytes. Each of three exits and warm entries rewrote the new owners in one call. No recovery occurred during these runs.

**Readback** — Five GPU tests passed. Merged ranges preserved clean live rows and cleared crossed holes. Skipped holes retained old GPU bytes and remained undrawable. Reuse, growth, device recreation and binding identity passed. Forcing an invalid second range after a successful merge triggered a full refresh of all five populated rows. Seven F12 captures each froze a pose and made zero character writes on cleanup. The first per test grew the table and copied 128 bytes with only one dirty row.

**Evidence** — See `target/voxel-rendering/f4f4cae/` for the distinct `audit4b` build, `motion.csv`, `full.csv`, `partial.csv`, `audit-f12.csv`, `diagnostic-images/`, `workspace-images/`, `verify.py`, `verified.txt` and `checks.txt`. All five PNGs from both diagnostic and ordinary debug builds match the `d4446f9` release references byte for byte. Keep timing and threshold selection for 6C.4c.

**Verification** — Formatting, workspace all-target checks and strict Clippy passed. Workspace tests passed 264 with 23 ignored. The standalone plugin passed 59 with eight ignored. Separate runs passed all five character-table GPU tests, the shared-index image test, two F12 tests and five Photographrwr tests.

##### 6C.4c — Choose the gap and write thresholds

- [x] Replay identical dirty masks against exact ranges, gap merging alone, budgeted merging and a full populated-span write on any change. Compare budgets `B = 1, 2, 4, 8, 16, 32`. At `B = 1` every non-empty plan spans the first through last dirty rows, so measure it once per workload.
- [x] **Search gap sizes low, high, then midpoint.** Hold the budget and workload fixed. Start with `G = 0, 8, 4` clean rows. Bisect the more promising interval next (`2` or `6`), then refine around the best candidate. Skip equivalent range plans for upload timings. If the high end still improves, expand the bracket. Repeat close measurements and check the other half when results are noisy or show multiple minima. Confirm neighbouring settings before shortlisting. Timing need not vary monotonically with gap size.
- [x] Repeat the 266-row motion cases from 6C.3d. Include workloads with more than `B` separated clusters **after** the gap rule. Alternating rows alone cannot distinguish budgets once one-row gaps merge.
- [x] Stress larger synthetic tables with clustered and widely scattered changes. Nine edits at slots `0, 1000, …, 8000` cost 576 bytes in nine exact writes. An eight-write cap forces at least 63,936 extra bytes. Check whether a larger budget for large sparse spans is justified.
- [x] Measure planner CPU time, queue submission cost, median and p95 frame times, write calls and bytes separately. Prefer the simplest policy with repeatable gains over gap merging alone. Where timings tie within run-to-run variation, prefer fewer redundant bytes. Record the selected `G` and `B`, or the evidence for scaling the budget, before adoption.

##### 6C.4c results · `04270cd`

**Shortlist gap merging alone with `G = 128` for 6C.4d.** Keep the existing `G = 1, B = 8` trial as a control. No production setting changed in this stage. Each gap crossed at 128 costs at most 8 KiB. The total can be larger when a write crosses multiple gaps. Four separate runs would need at least four dirty rows and three gaps of 129 clean rows, so the 266-row grid already needs at most three writes. A fixed cap can still force costly merges on larger tables.

**Search and measurement.** An isolated optimised replay used the planner from this revision and Bevy 0.20.1 `RawBufferVec` on the RTX 5070 Ti, Vulkan 617.42. Compare exact runs, full span on any change, gaps alone and budgets 1, 2, 4, 8, 16 and 32. Budget 1 covers the first through last dirty rows. The full-span control includes clean ends.

- Tried 0, 8, 4 clean rows first, bisected promising intervals, checked the other half and extended the bracket where wider gaps mattered. Rechecked 127/128/129 and 255/256/257. Repeated the search on 35 additional seeded layouts across seven size and density combinations. Tested every 6C.3d row pattern, including stationary and all-dirty masks.
- For each mask, timed each distinct upload plan once per repetition and measured planner cost separately for equivalent plans. The first search used five repetitions, the expanded comparison seven and confirmation five. Independent checks verified calls and bytes for 8,243 mask and policy combinations across the three runs.
- The table gives medians from the expanded comparison in microseconds. Plan is CPU time to enumerate the ranges. Write is CPU time to stage the precomputed ranges. Submit times a separate queue submission with no draws. These are isolated CPU costs. The viewer shares submission with other work. Exclude device waits and avoid adding these medians to estimate frame time.

| Changed rows / span | Policy | Calls | Bytes | Plan µs | Write µs | Submit µs |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 133 alternating / 266 | Exact | 133 | 8,512 | 0.12 | 119.8 | 22.7 |
| Same | Trial | 1 | 16,960 | 0.15 | 2.7 | 8.9 |
| 22 increasing gaps / 266 | Exact | 22 | 1,408 | 0.09 | 17.8 | 28.7 |
| Same | Trial | 8 | 8,128 | 0.25 | 7.3 | 8.9 |
| Same | Gap 128 alone | 1 | 16,192 | 0.09 | 2.2 | 8.7 |
| Nine at 0, 1000, …, 8000 / 8,001 | Trial | 8 | 64,512 | 1.16 | 9.8 | 11.0 |
| Same | Gap 128 alone | 9 | 576 | 1.39 | 8.4 | 9.1 |
| 16 clusters of eight / 8,192 | Trial | 8 | 266,240 | 1.29 | 35.8 | 10.9 |
| Same | Gap 128 alone | 16 | 8,192 | 1.63 | 15.5 | 14.1 |
| 64 evenly spaced / 32,768 | Trial | 8 | 1,835,520 | 5.01 | 85.1 | 12.2 |
| Same | Gap 128, budget 32 | 32 | 1,050,624 | 5.13 | 77.5 | 13.5 |
| Same | Gap 128 alone | 64 | 4,096 | 6.10 | 68.7 | 15.9 |

**Where the choice changes.** For two edits separated by 128 clean rows, merging reduced planning plus staging from 3.87 to 3.25 µs in confirmation. At 384 the two results were within 0.01 µs and at 512 merging cost more. For 96 random edits in 8,192 rows, gap 256 beat gap 128 across the five layouts by median planning plus staging (41.66 versus 49.44 µs), sending a median 401,408 versus 229,120 bytes. Keep 256 as a throughput alternative for larger scattered workloads. The best cutoff depends on the distribution and hardware. If retaining a cap, allow at least 16 writes for the clustered case above and 64 for the widest evenly spaced case. Neither a universal eight-write limit nor a scaling rule showed a consistent advantage over gaps alone.

**Frame check.** The isolated `tune4c` release build shifted selected character rows one unit along X on alternate frames. The scripted changes continued during pause. Each Quick run used a fresh process, full vanilla grid, 266 models, 562,442 points, `running`, 800 × 600, AutoNoVsync, local transport 150–175° and sticks off. The table shows medians of per-run median and p95 frame intervals in ms. The first 24 runs varied order. Another 18 repeated the three mixed-motion candidates. No upload counters ran during frame samples.

| Motion | Policy | Runs | Playing median / p95 | Paused median / p95 |
| --- | --- | ---: | ---: | ---: |
| Alternating slots | Exact | 4 | 1.751 / 2.379 | 1.658 / 2.198 |
| Alternating slots | Trial | 4 | 1.545 / 2.170 | 1.542 / 2.021 |
| 22 edits, gaps 1–21 | Exact | 4 | 1.546 / 2.135 | 1.524 / 2.048 |
| Same | Trial | 10 | 1.549 / 2.157 | 1.529 / 2.071 |
| Same | Gap 128, budget 8 | 10 | 1.578 / 2.189 | 1.503 / 2.064 |
| Same | Gap 128 alone | 10 | 1.693 / 2.277 | 1.490 / 2.086 |

Alternating playback improved in all four pairs by 0.158–0.284 ms at the median. The one-row gap rule alone accounts for that merge. In mixed motion, gap 128 alone was slower than the trial in seven of ten playing pairs and faster in nine of ten paused pairs. Both 128 variants submitted the same range. The size and direction of the frame difference varied, so treat the playing regression as an open issue. Repeat this case in 6C.4d before adopting a change. Ordinary stationary playback cannot distinguish these write policies.

**Local evidence** — `target/voxel-rendering/04270cd/` contains the isolated `tune4c` workspace, release executable (SHA-256 prefix `2ADE7BED951E`), `planner.rs`, `replay.rs`, `search.py`, `expanded.py`, `confirm.py`, the three replay CSVs, `verify.py`, `verified.txt`, `frames/`, `repeat/` and `aggregate.txt`. Replay budget codes 0, 100 and 999 mean exact, gap-only and full span respectively.

##### 6C.4d — Compare and decide

- [x] Compare `e336454` uniforms, rebuilt `64e82d3` full uploads, `d4446f9` exact ranges, `04270cd` with `G = 1, B = 8` and the gap-only `G = 128` candidate. Isolate each build and verify its identity. Follow the [comparison protocol](#binding-comparison-protocol) for images, workloads, checks and timings. Record effective group selections, CPU and GPU time, retained capacity and transition costs.
- [x] Repeat the alternating and 22-edit motion cases with separate release builds and balanced run order. Investigate the mixed playing regression before adopting a threshold. Keep the trial if the wider gap gives no repeatable benefit in the target workload.
- [x] Require image parity, zero character writes during settled stationary playback, continuing pose updates and 266 direct draws for the full grid. Verify moving characters remain independent and check cold entry, warm re-entry, partial views and F12.

**Verification record · based on `1607dde`**

- [x] Isolate the two contenders from `04270cd` as `trial4d` and `gap4d` with distinct Cargo package identities. Check the three archived executable hashes against `d4446f9/verified.txt`. Both contenders support the same scripted motion switch. Their upload loops are compiled separately.
- [x] Validate the five E1 captures, a side view of the still agent and 17 frames of `running` at 30 FPS. All 23 PNGs per build are byte-identical to the uniform control.
- [x] Check the workspace. Formatting, all-target checks and strict Clippy passed. Workspace tests passed 264 with 23 ignored. Standalone plugin tests passed 59 with eight ignored. Eighteen additional tests passed separately, including five table readbacks, point-pool recovery, group 3, shared indices, two F12 cases, five headless cases and three installed-content checks.
- [x] Record Standard frame and transition timings, peak working set, CPU and 3D engine samples.
- [x] Verify the candidate's storage and lifecycle behaviour in separate untimed diagnostics.

##### 6C.4d results · `1607dde`

**Builds and controls.** Uniforms are the pre-table `e336454` renderer, Full upload is the rebuilt `64e82d3` storage table, Exact is `d4446f9` and Trial is the current `04270cd` planner with one-row gaps and up to eight writes. Gap 128 merges across up to 128 clean rows without a cap. Only the two contenders include the optional motion switch, which is off for the stationary comparison. Separate release binaries remove the runtime policy selector from 6C.4c.

| Build | SHA-256 prefix | Reserved character bytes at 266 rows | Writes in settled playback |
| --- | --- | ---: | ---: |
| Uniforms | `d703abb1639e` | 17,024 B | 1 × 17,024 B |
| Full upload | `26a416f39f62` | 32,768 B | 1 × 17,024 B |
| Exact | `e641bcc322bf` | 32,768 B | 0 |
| Trial | `d2e35a7fe089` | 32,768 B | 0 |
| Gap 128 | `29e3f2454109` | 32,768 B | 0 |

The measured dynamic uniform stride here was **64 bytes** ([writer test](../../../target/voxel-rendering/e336454/stride2.log)). A storage table reserves 512 rows at 64 bytes, retaining 15,744 bytes more than the uniform control. The uniform writer still transfers 17,024 bytes after returning to one character. The full-table path writes only the populated span. The three dirty-row paths skip clean frames. A camera change alone does not change the packed rows.

**Standard runs.** Four rounds in each view, reversing the order within pairs and rotating the starting build halfway through. Each of the 56 fresh processes used vanilla `running`, 266 models, 562,442 points, 800 × 600, AutoNoVsync, sticks off and local transport 150–175° on RTX 5070 Ti Vulkan 617.42. Playing and paused each use 120 warmup and 500 sampled frames. Alternating shifts the 133 even slots and Mixed shifts 22 slots separated by 1–21 clean rows on alternate frames, including during pause. No counters in the timed renderer.

Each cell reports the median of four run summaries. Timing pairs are median / p95 in ms. Cold entry is one five-frame measurement per run. Warm entry and exit each cover ten five-frame transitions. Peak is process lifetime working set. CPU is cumulative process user plus kernel time from launch to exit, including startup, across threads.

| View / edits | Policy | Playing | Paused | Cold entry | Warm entry | Exit | Peak MiB | CPU s |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Full | Uniforms | 1.565 / 2.104 | 1.524 / 2.079 | 20.557 | 9.180 / 9.964 | 6.951 / 8.200 | 374.8 | 4.188 |
| Full | Full upload | 1.505 / 2.040 | 1.478 / 1.962 | 19.701 | 8.441 / 9.767 | 6.864 / 7.909 | 378.7 | 4.094 |
| Full | Exact | 1.524 / 2.077 | 1.470 / 2.022 | 20.377 | 8.465 / 9.898 | 6.997 / 8.080 | 371.1 | 4.180 |
| Full | Trial | 1.543 / 2.098 | 1.489 / 2.036 | 19.847 | 8.474 / 9.319 | 6.864 / 8.250 | 371.3 | 4.234 |
| Full | Gap 128 | 1.532 / 2.110 | 1.511 / 2.052 | 20.739 | 8.545 / 9.805 | 7.137 / 8.212 | 371.0 | 4.180 |
| Partial | Uniforms | 1.540 / 2.103 | 1.486 / 2.037 | 20.943 | 9.072 / 9.799 | 6.698 / 8.082 | 371.6 | 4.242 |
| Partial | Full upload | 1.548 / 2.220 | 1.453 / 1.987 | 19.947 | 8.549 / 9.255 | 6.966 / 7.849 | 371.2 | 4.117 |
| Partial | Exact | 1.516 / 2.079 | 1.473 / 2.016 | 20.296 | 9.036 / 9.877 | 6.912 / 8.052 | 370.7 | 4.234 |
| Partial | Trial | 1.511 / 2.057 | 1.476 / 2.006 | 20.395 | 8.605 / 9.666 | 6.893 / 7.982 | 371.4 | 4.164 |
| Partial | Gap 128 | 1.503 / 2.059 | 1.478 / 2.051 | 20.242 | 9.010 / 10.046 | 7.094 / 7.880 | 371.3 | 4.172 |
| Alternating | Trial | 1.535 / 2.066 | 1.480 / 2.016 | 19.931 | 8.430 / 10.021 | 6.675 / 8.130 | 372.0 | 4.180 |
| Alternating | Gap 128 | 1.536 / 2.100 | 1.493 / 2.034 | 20.037 | 8.445 / 9.366 | 7.072 / 8.329 | 371.2 | 4.141 |
| Mixed | Trial | 1.542 / 2.102 | 1.518 / 2.035 | 20.861 | 8.508 / 9.705 | 6.938 / 8.371 | 371.6 | 4.250 |
| Mixed | Gap 128 | 1.621 / 2.272 | 1.522 / 2.064 | 21.136 | 8.507 / 9.419 | 7.007 / 7.893 | 372.1 | 4.305 |

Paired deltas are median [minimum, maximum] in µs within each round. Negative favours the first named policy.

| View / edits | Difference | Playing median | Playing p95 | Paused p95 | Cold entry |
| --- | --- | ---: | ---: | ---: | ---: |
| Full | Trial − Uniforms | -22 [-48, 60] | -4.5 [-115, 58] | -5.5 [-76, 56] | -434 [-2049, 263] |
| Full | Trial − Exact | 36.5 [-15, 78] | 23 [-58, 101] | 77 [-4, 147] | -529.5 [-1831, 715] |
| Full | Gap 128 − Trial | -19.5 [-42, 20] | 22 [-62, 99] | 16 [-59, 183] | 892.5 [627, 1156] |
| Partial | Trial − Uniforms | -31 [-54, 68] | -33.5 [-119, -1] | -30 [-59, 16] | -483.5 [-1265, 642] |
| Partial | Trial − Exact | -13 [-97, 1] | -32 [-94, 5] | -17 [-89, 115] | -77 [-2719, 630] |
| Partial | Gap 128 − Trial | -8 [-85, 63] | 33 [-132, 55] | 28.5 [-5, 161] | -154 [-1547, 1187] |
| Alternating | Gap 128 − Trial | 3.5 [-25, 33] | 51 [-45, 125] | 5 [-484, 55] | -33 [-935, 1604] |
| Mixed | Gap 128 − Trial | 90.5 [-109, 151] | 225 [-206, 385] | -13.5 [-454, 72] | 274.5 [-559, 1941] |

**GPU sampling.** PresentMon produced no trace. Used the Windows per-process 3D engine running-time counter in a separate full-grid Standard session per build after compilation stopped. Last cumulative readings before exit were 1,001 / 995 / 977 / 981 / 979 ms respectively in the build order above. The sampling window misses the final fraction of a second. These readings include application setup and transitions. They cannot isolate the voxel pass or distinguish small per-frame GPU differences. Discard the preliminary traces that overlapped compilation.

**Binding and upload checks.** A separate untimed `audit4d` build recorded the Gap 128 path. During all 250 playing and 250 paused samples per view the stationary grid issued zero character writes. Playing still queued 289,408 pose bytes per frame, paused queued none. Full view drew 266 characters. Partial playback drew 171–173 with all 266 rows resident. Alternating motion wrote 16,960 bytes once per frame. Mixed motion wrote 16,192 once, compared with eight writes totalling 8,128 in the trial.

- Each visible voxel draw calls both group setters. All 266 full-view draws used the same group 2 and group 3 IDs, with no dynamic offsets. This gives one effective selection per group in the contiguous voxel draws, using Bevy's tracked-pass equality rule. The uniform control requires a different offset for each character. These are logical selections, not hardware command counts. All five builds report zero voxel material assets.
- The candidate retained one live page/pose pair, with two group 3 creations through cold entry and eight after three exit/re-entry cycles. The old pair retired at each switch. The point page reserved 5,313,120 bytes. Pose storage reserved 557,056 in the grid and 1,088 after exit. The shared index buffer retained 196,608. Point uploads were 16,072 bytes initially and 4,483,464 on first grid entry, then zero across warm switches.
- Gap 128 GPU readback rewrote a 128-row gap and skipped a 129-row gap. Both retired slots stayed undrawable and were safely reused. Shared-index images passed with normal allocation and a forced 16,385-point limit that split the test onto two pages. Six F12 captures drew both live and frozen views. One deliberately removed the live character. All seven cleanup frames released the temporary group with zero character writes.
- Both release contenders exported 266 vanilla `still` portraits at 128 × 128 with a peak of one cached geometry. All 266 matched byte for byte. Historical builds used their archived checks plus fresh release image comparisons. The current workspace and the separate candidate received the new lifecycle checks.

**Initial interpretation.** The trial eliminated steady character uploads while retaining direct draws. Full and partial playing median differences versus uniforms were small and changed sign between rounds. Full uploads had the lowest full-grid playing median, but also the highest partial playing p95. No consistent whole-renderer speedup emerged. Partial cold entry and paused p95 varied in both directions. The mixed-motion playing median and p95 were higher for Gap 128 in three of four pairs. Full-grid cold entry was slower for Gap 128 in all four stationary pairs, even though new buffers use the same full initialisation path.

**Reverse-order check.** Another 16 Standard sessions brought the two full-grid comparisons below to eight pairs each, 72 timed processes in all. These figures combine all eight rounds. Values are ms. The paired column uses Gap 128 minus Trial within each round, so it can differ from subtracting the two run medians.

| Case | Trial | Gap 128 | Paired median [range] |
| --- | ---: | ---: | ---: |
| Mixed playing median | 1.540 | 1.540 | +0.012 [−0.109, +0.151] |
| Mixed playing p95 | 2.086 | 2.115 | +0.053 [−0.206, +0.385] |
| Mixed paused median | 1.516 | 1.485 | −0.021 [−0.230, +0.043] |
| Full playing median | 1.532 | 1.551 | +0.008 [−0.042, +0.040] |
| Full paused p95 | 2.038 | 2.031 | +0.005 [−0.118, +0.183] |
| Full cold entry | 19.914 | 21.061 | +1.140 [+0.100, +1.912] |
| Full warm entry median | 8.501 | 8.985 | +0.292 [−0.850, +1.073] |

The mixed playing slowdown from 6C.4c did **not** repeat consistently. Each policy won four pairs. The candidate issued fewer calls but sent nearly twice as many bytes per mixed frame. Its paused median improved in six pairs. The alternating case produced identical ranges with very similar playing medians.

The clearest adverse result was cold entry in the stationary full view. Gap 128 took longer in all eight pairs. This measures five frames including initialisation. Only the existing-buffer branch changed between the contenders, and a replacement buffer always takes the full upload path. Neither partial view nor scripted motion repeated the effect consistently. The cause remains unresolved. A per-frame breakdown of allocation, upload, pipeline readiness and waiting would be needed to attribute it.

**Decision · 6C approved.** Retain the read-only character table and direct indexed draws from `04270cd` as the production fallback. The E5 comparison now uses 7B.2 direct draws. Merge gaps of at most one clean row and limit updates to eight writes per table per frame (`G = 1, B = 8`). The table removes per-character dynamic offsets, and stationary playback needs no character uploads. The wider gap did not show a repeatable playing advantage here. Retain the large sparse-table concern from 6C.4c for future work. Reconsider the hard cap if those workloads become a priority. No production code or API changed in this comparison.

**Evidence.** Local `target/voxel-rendering/1607dde/` holds the per-process logs and JSON under `frames/`, the first four rounds in `summary.csv` and `paired.log`, and the combined eight-pair results in `reverse.log`. See `pm/isolated-*.csv`, `images/`, `catalogue-hashes.json`, `checks.txt`, `verified.txt`, `boundary.log`, `forced.log`, `audit-f12.log` and `cand-*.log`. The candidate also passed both F12, five headless and three installed-content tests. These local artefacts are ignored.

The [bounding-range fallback](#future-research-outside-the-initial-comparison) remains deferred.

### Stage 7 — Evaluate compute skinning and culling

Keep CPU pose evaluation, the read-only 6C character table, pooled point pages, pose table and shared index buffer. In 7B.3 the vertex control skins each corner. The compute candidate and both sides of 6D and 7A reuse posed centres across layers. The vertex shader still applies the world transform, expands camera-facing corners and adjusts outline depth.

| Path | Character visibility | Skinning | Submission | Additional requirements |
| --- | --- | --- | --- | --- |
| 6C · Production | CPU per view | Vertex | Direct indexed draws | Vertex-stage storage access and sufficient binding limits |
| 7B.2 · Direct reference | CPU per view | Compute over visible union | Direct indexed draws | Compute and scratch storage |
| 6D · E5 | CPU per view | Same as 7B.2 | CPU-built arguments and CPU count | Indirect execution and non-zero indirect first instance |
| 7A · E6 | GPU per view | Compute over GPU-selected union | GPU-built arguments and GPU count | Writable visibility, argument and count buffers, indirect count support |

The local RTX 5070 Ti reported `multiDrawIndirect`, `drawIndirectFirstInstance` and `drawIndirectCount` in `vulkaninfo`. Check Bevy's enabled device features and limits. If indirect submission is unavailable, retain CPU visibility and direct 7B.2 draws. Preserve the existing 6C vertex fallback when compute itself is unavailable or unready. Record the path actually used and exclude fallback frames from experimental comparisons.

#### Hardware coverage and fallback

Treat the rows above as candidate paths. Device features determine eligibility. Matched measurements determine which eligible path is worth maintaining. [Compute rasterisation](plan_00025_compute_rasterisation.md#stage-6--fuse-skinning-and-rasterisation) is a separate option with its own storage and atomic requirements. It can work without indirect drawing.

- [ ] Exercise missing indirect count support, missing indirect first instance, insufficient centre storage and unavailable compute. Try 6D when only GPU counts are unavailable, 7B.2 when indirect drawing is unavailable and 6C when compute cannot run. Use only verified paths included in the build. Check the base storage requirements before offering 6C.
- [ ] Compare full and partial grids on a lower-spec or integrated GPU when available. Include native versus emulated multi-draw, memory pressure, frame p95 and capture parity. Forced feature limits can verify fallback logic. Record hardware coverage gaps separately.
- [ ] At Stage 8, recommend the smallest set of supported paths. Keep Auto on vertex/direct until measurements justify a change. Share packed points, poses, character records, camera conventions and visibility inputs across backends.

### Stage 7B — Compute skinning

**F** — Transform each visible voxel centre once per posed character. Reuse it across four corners and both layers. Keep CPU culling and one direct two-instance indexed draw per visible character. This test can run independently of both indirect experiments.

```mermaid
flowchart LR
    A[CPU pose evaluation] --> B[Pose table]
    B --> C[Compute skinning]
    P[Packed point pages] --> C
    T[Read-only character table] --> C
    V[Visible characters] --> C
    C --> S[Writable posed centres]
    S --> M[Main instance]
    S --> O[Outline instance]
    K[Per-view camera] --> M
    K --> O
```

#### 7B.1 — Map visible points to scratch storage

- [x] Record compute limits, available storage bindings and scratch capacity. Start with the union of CPU-visible characters across views. Map each character's point range to an independent output range. Two characters sharing a model can have different poses.
- [x] Budget 16 bytes per posed centre, about 8.58 MiB for 562,442 full-grid voxels. Check growth, empty ranges and buffer replacement. Keep immutable points, colours and bone assignments intact.

**7B.1 results · based on `1dc413e`** — The opt-in `bevy_voxel_anim/experimental-compute-skinning` feature prepares [scratch storage](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) after character table preparation. Both configurations still draw with vertex skinning. The default build excludes the prototype.

[Extraction](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) supplies one visible render entity per character across views. A prefix sum in character slot order assigns disjoint half-open ranges. Hidden rows and holes consume no centres. Two characters can share a point allocation or use pose slot zero in separate snapshots without sharing output. The CPU rebuilds the mapping each frame. The GPU buffer grows on demand and is retained through smaller or empty frames. Unsupported devices and oversized frames have no usable mapping.

| RTX 5070 Ti · Vulkan · Bevy test device | Reported limit |
| --- | ---: |
| Compute shaders | Supported |
| Storage buffers per shader stage | 524,288 |
| Compute invocations per workgroup | 1,024 |
| Workgroup X × Y × Z limits | 1,024 × 1,024 × 64 |
| Workgroups per dimension | 65,535 |
| Workgroup storage | 49,152 B |
| Maximum buffer / storage binding | 4,294,967,295 B / 2,147,483,644 B |
| Addressable centres per binding at 16 B each | 134,217,727 |

The capacity test allocated **8,999,072 bytes (8.58 MiB)** for a synthetic range matching the full grid. It checked empty input, reuse, replacement at a simulated limit, overflow, resource reinitialisation and independent ranges for two visible characters sharing a model. The binding limit describes addressability. Available memory may be lower. Five storage bindings are provisionally budgeted for the compute stage covering characters, work list, points, poses and output. Check final pipeline layouts in 7B.2.

**Verification** — Workspace formatting and the default locked all-target check passed. With the feature enabled, strict plugin Clippy, 56 unit tests including GPU checks, 12 playback tests and two doctests passed. The F12 test saved three embedded-character captures on the RTX 5070 Ti with Vulkan driver 617.42. No compute dispatch or performance comparison was attempted.

```powershell
cargo test --locked -p bevy_voxel_anim --features experimental-compute-skinning -- --include-ignored --test-threads=1
cargo test --locked -p animatrwr --features bevy_voxel_anim/experimental-compute-skinning --lib f12_preserves_pose_excludes_overlays_and_releases_draws -- --ignored
```

#### 7B.2 — Skin once and reuse both layers

- [x] Dispatch after point and pose uploads and before the first consuming draw. Confirm each source page and pose buffer is ready, and rebuild any scratch bindings after replacement. Write model-space centres to scratch. Use vertex skinning when the compute path is unavailable. Keep camera-facing expansion, outline width and depth adjustment in the vertex shader.
- [x] Compare matched direct-draw images with 6C. Check skinning bypass, cross-fades, movement, independent poses, pose-slot recycling, model reloads, simultaneous cameras and frozen captures. Share results across views only when source and pose match.
- [x] Start by recomputing visible centres each frame. Test paused reuse separately and invalidate on pose, source or allocation changes.

**7B.2 implementation · based on `24ad2ff`** — [Dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) runs after point, pose and character preparation. The [compute shader](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) uses one 128-thread workgroup per visible character. Each lane strides over that character's points. One dispatch per point-page and pose-buffer pair writes independent model-space ranges. One queue submission precedes all consuming camera passes.

The compute stage reads points, poses and a 16-byte job per character and writes centres. The [specialised vertex shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) uses a 4-byte offset per character slot, retaining the source colours and bone indices. It still applies the world transform, expands both layers and adjusts outline depth. The original pipeline remains available during compilation, on unsupported devices and for invalid or oversized batches.

Reuse is conservative across the visible union. An in-place upload to any participating pose buffer triggers another dispatch for all groups. Changes to point allocations, entities, slots, ranges or GPU buffers rebuild jobs and bindings. Camera and appearance changes alone require no dispatch when visible inputs stay the same. A fully paused scene can skip compute submission, while a mixed scene can redo unchanged work. Preserve this behaviour in 6D. Revisit visibility changes during pause in 7A.

**7B.2 verification** — On the RTX 5070 Ti, Vulkan 617.42, all 21 PNGs matched the original direct renderer at `24ad2ff` byte for byte with both the revised default and the feature enabled. All had transparent, partially covered and fully opaque pixels and opaque black outlines. These dev builds establish correctness only.

| Vanilla model and clip | Camera and sampling | Evidence |
| --- | --- | --- |
| Agent, pink cowboy and panda · `running` | 640 × 640 · pitch 15° · yaw 0°, 45°, −35° · times 0.35, 0.125, 0.52 s respectively | Three matching stills |
| Agent · `salute` | 640 × 640 · yaw 20° · pitch 15° · 0.38 s · sticks and joint markers | Matching overlay |
| Agent · `running` | 384 × 384 · yaw 35° · pitch 15° · 30 FPS | 17 matching frames. One initial direct draw during pipeline warm-up, then 17 compute submissions and 69 reuses across 86 posed draws. |

[Local evidence](../../../target/voxel-rendering/24ad2ff) contains the original `direct`, revised default `control` and experimental `final` builds, images and logs. All used `game/vanilla` with local animations and local transport 150°–175°. Enable `RUST_LOG=info,bevy_voxel_anim::render::skinning=trace` for path checks. Disable tracing for timings.

- The [GPU readback test](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests.rs) checked two independent live poses and a frozen buffer sharing 129 points at a nonzero offset, including bone 16. It verified in-place pose writes, skipped submission on an unchanged frame, replacement points at the same offset and invalidation when a source disappears.
- Playback tests covered bypass, cross-fades, bounds and pose-slot recycling. Both F12 tests passed with simultaneous live and frozen draws, including model switches. Five headless capture tests passed. No GPU validation errors were observed.
- All 71 plugin tests including GPU and doc tests passed with the feature enabled. Workspace formatting, default locked all-target checks, strict workspace Clippy and strict feature-enabled plugin Clippy passed.

```powershell
$feature = 'bevy_voxel_anim/experimental-compute-skinning'
cargo dev --features $feature
cargo test --locked -p animatrwr --features $feature --lib f12_preserves -- --ignored --test-threads=1
cargo test --locked -p animatrwr --features $feature --bin animatrwr photographrwr_ -- --ignored --test-threads=1
```

#### 7B.3 — Measure and review

**Reopened after 6D.5.** We originally skipped this comparison to keep compute skinning fixed through the submission experiments. Measure whether transforming each visible point once pays for dispatch, storage and another buffer read. Follow the [calibrated benchmark workflow](plan_00014_headless_benchmarking.md#stage-6-results).

| Locked release build | Skinning | Submission | Extra Cargo features |
| --- | --- | --- | --- |
| A · 6C | Vertex | Direct indexed | None |
| B · 7B.2 | Compute | Direct indexed | `bevy_voxel_anim/experimental-compute-skinning` |

- [x] Build the CLI and outline example for both variants at one revision. Save separate binaries and hashes. Verify the build logs against the checkout after the stale plugin artefact in 6D.5. Exclude multi-draw from both builds.
- [x] In separate diagnostic runs, verify direct submission and identical visible work. Confirm A uses vertex skinning and B dispatches during playback and reuses centres when paused. Distinguish startup fallback from measured samples. Use isolated diagnostic counters if the vertex build lacks trace coverage.
- [x] Compare all eight [reference scenes](../../../examples/outline_references.rs) and a fixed transparent export. Recheck the [one-pixel side-view difference](#6d5--compare-direct-and-indirect-submission) at (203, 216). Record exact differences and repeatability before considering any tolerance.
- [x] Run [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with four alternating Standard pairs per series, vertex A/A then A/B. Match the 6D.5 vanilla workload. Report playing and paused medians, paired changes and noise separately. Confirm marginal results, p95 and transitions in a window.
- [x] Record centre capacity, growth and retention after grid exit, mapping and job storage, dispatch counts and reuse. At 562,442 points, one centre per point needs 8,999,072 bytes (about 9 MB) before spare capacity. Separate calculated payload from measured allocation. Check single-view and capture costs separately where practical. The synchronised grid alone cannot establish a single-view or cross-device preference.

**7B.3 evidence · `4ace439`.** Build A and B with `cargo build --release --locked -p animatrwr --bin animatrwr --example outline_references`, adding `--features bevy_voxel_anim/experimental-compute-skinning` only for B. Save the executables, hashes and logs under `target/voxel-rendering/4ace439/7b3/{vertex,compute}/`. Keep the [6D.5 workload](#6d5--compare-direct-and-indirect-submission) fixed.

The CLI and outline example SHA-256 prefixes were `497e9fada3b2` / `82c9fcfb9af5` for A and `a4b6988ce0db` / `a7840770d0cf` for B. A recompiled the plugin. Both B links used Cargo's existing `62592409b219534b` plugin artefact from the clean compute build. Its fingerprint lists only compute skinning, its dependency file points to the checkout and `git diff fd6c61c..4ace439` shows only documentation changes. Neither build included multi-draw.

**Submission checks.** Ran Quick `benchmark --headless` and `benchmark` separately with `RUST_LOG=warn,bevy_voxel_anim::render=trace`. The vertex build compiles out the compute path and direct draw trace. Added diagnostic counters to the isolated development builds described below, never to the timed releases. Ordered entity IDs and index counts matched between both probes and B's release trace on all 666 image and 665 window grid frames. Each frame submitted 266 direct draws, 3,374,652 indices before instancing and 532 surface/outline instances.

B used vertex skinning for one single-character startup draw. Each Quick trace then showed 29 single-character dispatches before grid entry. In the grid, B dispatched once per playing frame (280 including warmup), once on reset to time zero, then reused the centres for 279 frames. Each grid dispatch had one batch of 266 workgroups. All grid draws used posed centres. Timings use separate processes without per-frame tracing.

**Images.** Ran `outline_references --output <dir>` twice per build and compared decoded RGB with `--compare`. Each build repeated exactly. A versus B failed the exact comparison at one pixel across all eight 800 × 600 scenes. In both repetitions, `side.png` at (203, 216) changed from RGB (9, 9, 11) to (16, 16, 20). This reproduces the 6D.5 observation with skinning as the variable. The precise cause remains unverified. Keep the exact comparator and track this pixel in Plan 27.

All four `render shot soldier_agent_female -a running -t 0.1 -s 512x512 -o <file.png>` exports were byte-identical with transparent corners and an opaque centre. Each B export trace recorded one startup vertex draw, one dispatch and five reuses. The single-view warmup and shot expose resource and dispatch costs. Neither is a steady single-character timing test.

**Storage.** In an isolated copy of `4ace439` under `experiments/voxel-rendering/4ace439/7b3-probe/`, recorded [centre capacity](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs), the CPU range vector and [offset and job buffer sizes](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs). Used `Buffer::size()` for the GPU resources. These are logical buffer sizes. Physical VRAM use, driver allocation granularity and transient overlap during replacement were not measured.

| B · Quick diagnostic | Centre buffer | GPU offsets | GPU jobs | CPU range slots in use / capacity |
| --- | ---: | ---: | ---: | ---: |
| Initial single or standalone agent shot | 32,144 B | 4 B | 16 B | 1 / 4 |
| Full grid | 8,999,072 B | 1,064 B | 4,256 B | 266 / 266 |
| Single after grid exit | 8,999,072 B | 4 B | 16 B | 1 / 266 |

The grid needs 562,442 × 16 B for centres, exactly the observed capacity. B grew once from 2,009 centres and retained the grid allocation through all 105 single-view frames across three exits on each target. Offsets and jobs were rebuilt on scene changes, four times per scene size including initial setup. The grid adds **9.004 MB** of GPU buffers over A. A has no compute scratch, offset or job buffers. The shared geometry cache is separate.

**Matched timings.** Used [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with the saved A and B binaries, `-Preset standard -Pairs 4 -Grid full -Skeleton off`, then repeated with `-Windowed`. Each target ran four A/A pairs followed by four A/B pairs, alternating AB, BA, AB, BA. All 32 launches passed identity and workload checks. Each state had 120 warmup and 500 measured updates per process. No runs were discarded, including the +0.693 ms headless playing pair.

RTX 5070 Ti, Vulkan 617.42, 800 × 600 at scale 1, 4× MSAA, en-GB, windowed `AutoNoVsync`. All runs used vanilla models and animations, `running`, local transport 150–175°, 266 characters and 562,442 points. The first and last grid had 266 cache misses cumulatively and 4,696,144 B of cached geometry throughout.

A and B are medians of the four A/B run medians. Paired changes are medians of individual B − A differences and percentages. Positive means slower with compute. Noise is the largest absolute A/A change per row.

| Target / state | Vertex (ms) | Compute (ms) | Paired Δ (ms) | Paired % | Noise (ms) | B faster |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Image · playing | 1.2330 | 1.3520 | +0.1190 | +9.66% | 0.142 | 1/4 |
| Image · paused | 1.2055 | 1.2810 | +0.0940 | +7.83% | 0.100 | 1/4 |
| Window · playing | 1.7360 | 1.7430 | +0.0025 | +0.14% | 0.199 | 2/4 |
| Window · paused | 1.6660 | 1.6920 | −0.0175 | −1.05% | 0.277 | 3/4 |

Windowed playing and paused p95 changed by −0.271 and −0.345 ms against 0.766 and 0.653 ms noise. Five-frame medians for cold entry, repeated entry and exit changed by +0.9955, +0.3525 and +0.3365 ms against 1.469, 1.587 and 1.280 ms noise. The ten-cycle transition p95s also stayed within noise. See `standard-image/` and `standard-window/` for per-run logs, `pairs.csv` and `summary.csv`.

**Separate export check.** Timed the same 512 × 512 shot from process launch through exit, without tracing. Four alternating A/A pairs then four A/B pairs produced 16 identical files. B took 30.4 ms longer by paired median against 54.6 ms A/A variation. This includes startup, loading, rendering, readback and PNG writing. It cannot isolate GPU time or predict single-view frame intervals.

**Decision after review** — No repeatable advantage or regression on this workload. Keep Auto on vertex/direct and offer compute as an explicit option. Reusing posed centres while paused did not establish a frame-time win. Keep the one-pixel difference visible in regression reports. Revisit defaults with independent animations, larger clouds and lower-end or non-Vulkan devices.

### Stage 6D — CPU-built multi-draw indirect

**E5** — Change submission only. Use 7B.2 direct draws as the control. Keep the CPU's per-view visible lists, the existing [scratch mapping](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) and [compute dispatch and reuse](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs).

```mermaid
flowchart LR
    A[CPU visible characters per view] --> B[Union of character slots]
    B --> C[Compute or reuse posed centres]
    A --> D[CPU builds ordered commands per view and group]
    C --> E[Multi-draw indexed indirect]
    D -->|Arguments and CPU count| E
    E --> F[Main and outline read the same centres]
```

- [x] Check [indirect first instance](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.INDIRECT_FIRST_INSTANCE) and native versus emulated multi-draw. Require ready compute output and a compatible posed pipeline before submitting indirect draws.
- [x] Group commands per camera by compatible pipeline, shared index buffer and format, character table and actual posed draw bindings (point page, centres and slot offsets). Keep skinning jobs grouped by point page and pose buffer. Preserve frozen and live pose identities, depth-tie order and boundaries where other draws intervene.
- [x] Write one 20-byte indexed argument per visible character. Set `index_count = 6 * point_count`, `instance_count = 2`, `first_index = 0`, `base_vertex = 0` and `first_instance = 2 * character_slot`. The slot selects both the character row and its centre offset. Never substitute the command's position in the batch. Validate ranges and overflow. The full grid needs 5,320 bytes of arguments.
- [x] Submit `multi_draw_indexed_indirect` with a CPU count. Save ordered slot IDs and arguments per view and group for 7A. Compare images, membership and centre reuse with direct 7B.2, including sparse slots, paused camera motion, multiple views and F12. Only acknowledge a capture when its intended draw was submitted.
- [x] Compare argument construction, upload bytes, API calls, underlying draws and frame time against 7B.2 under matched conditions. Confirm both runs used compute skinning. Defer command caching and CPU tuning.

**Review** — Require matching draws and images before moving command generation to compute. Keep E5 as a correctness reference even if batching alone saves little time.

#### 6D.1 — Check indirect draw eligibility

The [compute path](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) distinguishes device support from readiness for a particular draw. The [render command](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) still submits directly in every case. These checks prepare the next experiment without changing the reference draw.

| Condition | Eligibility |
| --- | --- |
| Missing adapter `INDIRECT_EXECUTION` or device [`INDIRECT_FIRST_INSTANCE`](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.INDIRECT_FIRST_INSTANCE) | Direct only. The shader needs non-zero first instances to select character rows beyond slot zero. |
| Both available, GPU count feature disabled | CPU-counted multi-draw remains eligible. The backend may emulate it. |
| Both available and [`MULTI_DRAW_INDIRECT_COUNT`](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.MULTI_DRAW_INDIRECT_COUNT) enabled | wgpu guarantees native multi-draw support. The CPU still supplies the count in 6D. |
| Render view carries `NoIndirectDrawing` | Keep direct submission even on capable hardware. Bevy can set this during camera extraction. |
| No submitted or reused centres for the point page and pose buffer, or no compiled posed variant for the view pipeline | Use direct vertex skinning when ready. Skip if neither pipeline is ready. |

**Results · based on `41263bf`** — On the RTX 5070 Ti, Vulkan driver 617.42, `vulkaninfo` reported a maximum indirect count of 4,294,967,295. Bevy reported indirect execution, first instance and indirect count enabled. Photographrwr traced one `DirectOnly` vertex draw during warm-up, followed by `Native` eligibility after compute dispatch and on reuse. The 640 × 640 PNG matched the [7B.2](#7b2--skin-once-and-reuse-both-layers) agent reference byte for byte. No indirect commands were issued or timed.

The [capability test](../../../crates/bevy_voxel_anim/src/render/indirect/tests.rs) simulated missing execution, first instance and GPU counts, and the camera opt-out. Actual emulation on other hardware remains unverified. In Step 2, keep direct-only draws as breaks between eligible groups.

**Verification** — With compute skinning enabled, all 72 plugin tests (including GPU checks and doctests), five headless capture tests and two F12 tests passed. Workspace formatting, default locked all-target checks, both workspace lint checks and strict feature-enabled plugin Clippy passed. The headless test process reported repeated global logger registration when creating multiple Bevy apps.

```powershell
$feature = 'bevy_voxel_anim/experimental-compute-skinning'
cargo test --locked -p bevy_voxel_anim --features experimental-compute-skinning -- --include-ignored --test-threads=1
cargo test --locked -p animatrwr --features $feature --bin animatrwr photographrwr_ -- --ignored --test-threads=1
cargo test --locked -p animatrwr --features $feature --lib f12_preserves -- --ignored --test-threads=1
$previousLog = $env:RUST_LOG
$env:RUST_LOG = 'info,bevy_voxel_anim::render=trace'
cargo run --locked --features $feature --bin animatrwr -- --render --package game/vanilla --model soldier_agent_female --animation running --time 0.35 --width 640 --height 640 --pitch 15 --output target/voxel-rendering/41263bf/6d1/agent.png
$env:RUST_LOG = $previousLog
```

#### 6D.2 — Group consecutive posed draws

The [group planner](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs) runs at the start of Bevy’s render graph, after pipeline compilation has been polled. It follows the same non-mesh bins and entity iteration as Bevy 0.20.1’s `BinnedRenderPhase::render_non_meshes`. Equal depths use `GreaterEqual`, so sorting by page or character slot could change which surface wins.

- Each run has one camera, compiled posed pipeline, shared index buffer and format, character binding and posed draw binding. A bin boundary, missing member or direct-only draw ends a run. Camera opt-outs and unready posed variants stay out of the candidate list.
- [Dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) still groups jobs by point page and pose buffer. Each rebuild creates one draw binding per point page because the centre and offset buffers are common to that rebuild. Frozen and live poses can share this binding while keeping independent slots.
- Members retain the main entity for capture, the actual character slot and the checked index count. Step 3 can use the recorded ranges. Submission remains direct.

**Evidence · based on `548bf32`** — Unit tests cover sparse, unsorted slots, intervening draws, bin boundaries, different views and each binding change. The GPU fixture verified distinct compute groups and a shared draw binding for live and frozen poses. On the RTX 5070 Ti (Vulkan 617.42), the Step 1 Photographrwr command with output `target/voxel-rendering/548bf32/6d2/agent.png` traced slot 0 and 12,054 indices for 2,009 points, including centre reuse. The 640 × 640 PNG matched Step 1 byte for byte. No indirect arguments, indirect calls or timings yet.

**Verification** — Repeated the three test commands in [6D.1](#6d1--check-indirect-draw-eligibility). All 74 plugin checks, five Photographrwr tests and two F12 tests passed. With `RUST_LOG=warn,bevy_voxel_anim::render::skinning::dispatch::groups=trace`, the `f12_preserves_pose` test showed separate live and capture views using slots 0 and 1 with the same posed binding. Multi-member runs were checked with synthetic inputs. For current builds use `bevy_voxel_anim::render::indirect=trace` after the module move in Plan 30. Full-grid submission comparisons remain in Steps 4–5. The existing repeated logger registration message appeared in the headless suite.

Workspace formatting, the locked all-target workspace check, both standard Clippy checks and `cargo clippy --locked -p bevy_voxel_anim --all-targets --features experimental-compute-skinning -- -D warnings` passed.

#### 6D.3 — Write and upload indexed arguments

The [group planner](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs) writes one 20-byte `DrawIndexedIndirectArgs` per eligible character per view in phase order. All groups share one reusable indirect buffer. A run starts at `range.start × 20` bytes and covers `range.len()` commands. Each non-empty frame uploads the active prefix once. Step 4 must use the current ranges even when the retained allocation is larger.

The [shared index prefix](../../../crates/bevy_animated_pointclouds/src/render/shared_index_buffer.rs) checks the six indices per point. The [direct draw’s instance range](../../../crates/bevy_animated_pointclouds/src/render/instances.rs) selects both layers from the actual character slot. Invalid ranges, overflow or exceeding the device buffer limit discard the whole candidate list for that frame. All draws still submit directly.

**Evidence · based on `e1f5e07`** — A synthetic grid of 266 commands fits exactly 5,320 bytes and fails at a 5,319-byte limit. Two views with slots 9, 2 and 9 produced first instances 18, 4 and 18. GPU readback verified the five words in each record across buffer growth and reuse. An invalid final slot cleared the partial list. All 77 compute-enabled plugin checks passed, including 11 adapter tests.

**Verification** — Repeated the [6D.1 commands](#6d1--check-indirect-draw-eligibility) on the RTX 5070 Ti (Vulkan 617.42). The 640 × 640 agent capture at `target/voxel-rendering/e1f5e07/6d3/agent.png` matched Step 2 byte for byte. The trace showed one 20-byte upload for 12,054 indices. Five Photographrwr tests and both F12 tests passed. With the [6D.2 trace filter](#6d2--group-consecutive-posed-draws) and `--nocapture`, simultaneous live and frozen views used offsets 0 and 20 in a single 40-byte upload. Formatting, the locked workspace all-target check, both standard Clippy checks and strict compute-enabled plugin Clippy passed. These checks verify argument preparation. Actual indirect submission and performance remain in Steps 4 and 5.

#### 6D.4 — Submit CPU-counted multi-draws

Enable `bevy_voxel_anim/experimental-multi-draw` to include compute skinning and [submit compatible runs](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs). The first item checks its live bindings and submits the run’s offset and CPU count. Later items skip their direct draw only after submission in that view and frame. A [capture](../../../crates/bevy_voxel_anim/src/snapshot.rs) checks its requested entity against the submitted members, including followers. Missing support, a camera opt-out, invalid arguments or unavailable posed data retain the direct path. Compute-only builds skip grouping and argument uploads. Default builds still use vertex skinning.

**Evidence · based on `6fa9688`** — RTX 5070 Ti, Vulkan 617.42. The [headless grid test](../../../tests/voxel_submission.rs) toggled `NoIndirectDrawing` on the same camera with playback paused. All three 800 × 600 image pairs matched pixel for pixel. The traces matched direct entity order, slot and index count for every member and verified all five indirect words.

| View | Visible characters | Multi-draw calls per frame | Argument bytes | Skinning |
| --- | ---: | ---: | ---: | --- |
| Full grid | 266 | 1 | 5,320 | Compute once, then reuse |
| Moved camera, full grid | 266 | 1 | 5,320 | Reuse |
| Partial grid | 119 | 1 | 2,380 | Recompute once for the changed set, then reuse |

The partial view used sparse slots from 3 through 259. Local `target/voxel-rendering/6fa9688/6d4/ordered-draws.json` retains the three ordered lists and the per-view groups for F12, index growth and the running sequence for 7A. Entity and binding IDs are specific to a run.

All 21 [7B.2](#7b2--skin-once-and-reuse-both-layers) Photographrwr PNGs matched byte for byte. The 17-frame running sequence matched the original 17 compute dispatches and 69 reuses. Five headless capture tests, both F12 tests and the shared index growth test passed. Live and frozen cameras submitted separate groups at offsets 0 and 20. The growth test exercised both index widths.

Repeat the [6D.1 tests](#6d1--check-indirect-draw-eligibility) using `experimental-multi-draw` in place of `experimental-compute-skinning`. For the grid and shared index checks, use a fresh PowerShell session with the installed vanilla catalogue.

```powershell
$feature = 'bevy_voxel_anim/experimental-multi-draw'
$env:RUST_LOG = 'warn,bevy_voxel_anim::render=trace,voxel_submission=info'
cargo test --locked -p animatrwr --features $feature --test voxel_submission -- --ignored --nocapture
cargo test --locked -p animatrwr --features $feature --test shared_index_buffer -- --ignored --nocapture
```

**Verification** — Both feature builds passed all 79 plugin checks and the grid test. Each grid run recorded two compute dispatches (266 and 119 characters) and 91 reuses. The compute-only control recorded no indirect groups, argument uploads or multi-draws. The default locked workspace suite passed with 265 tests and 24 ignored. Formatting, the locked workspace all-target check, both standard Clippy checks and strict Clippy for both plugin builds and the new test passed. The headless suites logged the expected missing-asset test and the existing repeated logger registration messages.

Check the trace for `Submitted voxel multi-draw` as unsupported devices can pass the pixel test using direct draws. Emulated multi-draw remains unverified. Step 5 will compare release timings and distinguish API calls from underlying GPU draws.

#### 6D.5 — Compare direct and indirect submission

- [x] Build and identify two locked release binaries at `fd6c61c`. A uses `bevy_voxel_anim/experimental-compute-skinning`. B uses `bevy_voxel_anim/experimental-multi-draw`, which includes the same compute skinning.
- [x] Trace each binary separately from timing. Check dispatch, paused reuse, submission mode, argument words, upload volume and underlying draw count. Compare all eight [outline references](../../../examples/outline_references.rs).
- [x] Measure the CPU work to group, encode and stage arguments separately from end-to-end frame intervals.
- [x] Use [matched comparisons](plan_00014_headless_benchmarking.md#stage-4--automate-matched-ab-comparisons). Compare full-grid playing and paused medians against same-build variation. Confirm marginal results in a window.
- [x] Summarise the trade-off for review before 7A. Leave caching, CPU tuning and production defaults unchanged.

**Method · `fd6c61c`.** Build each release with `cargo build --release --locked -p animatrwr --bin animatrwr --example outline_references --features <feature>`. Save each executable before building the next variant. Local evidence lives in `target/voxel-rendering/fd6c61c/6d5/`. The first A build replayed Cargo warnings for a prior `trial` module absent from the checkout. Exclude `direct/`. Refreshed the modification time of the unchanged plugin source and confirmed Cargo recompiled the plugin for both `direct-clean/` and `indirect/`.

**Workload.** RTX 5070 Ti, Vulkan 617.42, full vanilla grid of 266 characters and 562,442 points, `running`, local transport 150–175°, no sticks, en-GB, 800 × 600 at scale 1 and 4× MSAA. A and B both use CPU culling and compute skinning. Only B builds indirect commands. Use `RUST_LOG=warn,bevy_voxel_anim::render=trace` for separate Quick submission checks on the saved binaries. Exclude these logs and all capture and probe timings from the matched runs.

**API calls and draws.** Each character draws two layers over the same index prefix. For this grid the commands address 3,374,652 indices before instancing. A multi-draw call still describes 266 indexed draws. The installed Vulkan driver reports `multiDrawIndirect` and `drawIndirectFirstInstance` with a maximum count of 4,294,967,295. The pinned wgpu-hal 30.0.2 Vulkan backend (`src/vulkan/command.rs`, `draw_indexed_indirect`) can issue the run natively. Counts below describe calls recorded by the renderer and the indexed commands they carry. No driver-level GPU capture was used.

**Submission evidence.** SHA-256 prefixes for the release benchmark binaries were `d49a6069db21` (A) and `2cd8ad6a60a4` (B). With both an image and a window, each trace recorded 280 playing grid dispatches, one for the reset to time zero and 279 reuses. The only vertex-skinned draw in each run preceded the first single-character compute dispatch. No measured grid draw used vertex fallback.

| Per full-grid frame | A · Direct | B · CPU-counted indirect |
| --- | ---: | ---: |
| Groups built for indirect submission | 0 | 1 |
| Indexed arguments written | 0 | 266 × 20 B |
| Argument uploads while playing or paused | 0 | 1 × 5,320 B |
| Voxel draw API calls | 266 | 1 |
| Logical indexed draws / layer instances | 266 / 532 | 266 / 532 |

Ordered entity IDs and index counts matched on 666 submitted grid frames per image run and 665 per window run, including transitions. Window shutdown stopped after the final preparation, outside the playback samples. Slot numbers can differ across processes. Each B command matched its own member's index count and slot, with two instances, zero first index, zero base vertex and first instance twice the slot. No B grid member fell back to a direct draw.

**Images.** All eight 800 × 600 RGB references matched exactly between A and B. The 512 × 512 transparent agent exports (`running`, 0.100 s) were byte-identical. A repeat of A matched all eight captures. Against the earlier vertex-skinned [Plan 14 controls](plan_00014_headless_benchmarking.md#stage-6-results), both compute variants differed at one outline edge pixel in `side.png`. At (203, 216) RGB changed from (9, 9, 11) to (16, 16, 20). This is consistent with a coverage difference at 4× MSAA. Its cause is unconfirmed and independent of the A/B submission change. Keep exact comparison.

**CPU preparation.** A skips both indirect systems. For B, instrumented an isolated copy of `fd6c61c` in `experiments/voxel-rendering/fd6c61c/6d5-probe/`. Used `Instant` around the body of [group preparation](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs), argument encoding including the lookup table, and `write_buffer`. Recorded one line after all three measurements and tagged reuse in the skinning system. These are CPU durations, excluding GPU execution, queue submission and draw recording. The probe did not supply frame times.

Three fresh headless Standard runs yielded 1,500 steady samples per state. Excluded warmup and the reset dispatch. Each component reports its own median. Combined statistics use each frame's sum.

| State | Group | Encode | Stage buffer | Combined median | Combined p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playing | 3.8 µs | 1.5 µs | 4.8 µs | 10.0 µs | 15.2 µs |
| Paused | 3.5 µs | 1.5 µs | 2.1 µs | 7.1 µs | 7.7 µs |

**Matched timings.** Ran [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-Preset standard -Grid full -Skeleton off -Pairs 4`, then repeated with `-Windowed`. Each target had four direct/direct controls followed by four direct/indirect pairs in AB, BA, AB, BA order. All 32 processes used fresh launches with 120 warmup and 500 measured updates per state. No trace, probe or readback was active. See `standard-image/` and `standard-window/` for the executable hashes, logs, pairs and summaries.

The A and B columns are medians of run medians. Δ and % are medians of the four paired B − A differences and percentages, so they can differ from subtracting those columns. Noise is the largest absolute A/A change in the same state. Compare within a target.

| Target / state | Direct (ms) | Indirect (ms) | Paired Δ (ms) | Paired % | Noise (ms) | B faster |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Image · playing | 1.3480 | 1.3160 | −0.0320 | −2.37% | 0.073 | 3/4 |
| Image · paused | 1.2455 | 1.1910 | −0.0605 | −4.84% | 0.016 | 4/4 |
| Window · playing | 1.7105 | 1.7255 | +0.0175 | +1.06% | 0.177 | 1/4 |
| Window · paused | 1.6465 | 1.6395 | −0.0165 | −1.00% | 0.084 | 3/4 |

Only the paused image median cleared the A/A threshold consistently. Windowed p95 changes stayed within variation for playing (+0.0885 ms vs 0.149 ms noise) and paused (−0.045 ms vs 0.070 ms). All four warm exit pairs in each target were slower with B, but all four windowed A/A pairs also had slower second runs. The five-frame exit delta was +0.274 ms headless (exploratory) and +0.1225 ms windowed (0.662 ms noise). Watch exits in 7A without attributing the effect to multi-draw yet.

**Recommendation for review.** Retain the opt-in CPU-built path as a reference for the GPU-generated list in 7A. Use the ordered membership, per-slot arguments and images to check correctness. Compare E6 against E5 to isolate culling and command generation, keeping direct compute as a performance control. The full grid already fits one submission and offers little culling opportunity. Include the partial view to test whether skipping invisible work pays for the extra compute. Defer caching and keep the production renderer unchanged.

### Stage 7A — GPU-built indirect commands and counts

Add GPU-built submission under the [Plan 27 Checkpoint B contract](../plan_00027_point_cloud_render_strategies.md#stage-2--select-and-verify-billboard-paths). Force compute billboards for E5 and E6, keeping direct compute as a third control. Recheck full-grid overhead, partial-grid savings and exits before offering a High profile.

**E6** — Move character frustum tests and command generation to compute. Cull before skinning so a character outside every camera costs no voxel transforms. Keep the E5 argument layout and group boundaries. The former separate 7A + 7B trial is part of this stage.

```mermaid
flowchart TD
    A[Eligible characters and animated bounds] --> B[GPU frustum tests per view]
    B --> C[Union of visible slots across views]
    B --> D[Ordered commands and counts per view and group]
    C --> E[Skin selected slots once]
    P[Point pages and pose buffers] --> E
    E --> F[Posed centres and slot offsets]
    D --> G[Multi-draw indexed indirect count]
    F --> G
    G --> H[Per-view billboards and outlines]
```

#### 7A.1 — Prepare candidates and resolve visibility

- [x] Separate eligibility from CPU frustum results. [Extraction](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) currently retains character rows but drops draw buffers for globally culled entities. Prepare bindings, point counts, group metadata and [animated bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) for all eligible candidates. Preserve explicit and inherited visibility, render layers and camera exclusions. Keep the CPU reference available for fallback.
- [x] Test bounds per view. Reset and populate per-view masks and a shared visible-slot bitset before skinning. Compare membership with E5 at frustum edges and in full, partial, empty and moving views. Distinguish separate characters sharing a model and frozen captures sharing a pose.

**7A.1 evidence · Based on `bea361e`.** An opt-in [visibility probe](../../../crates/bevy_animated_pointclouds/src/render/visibility.rs) retains offscreen candidates separately from the E5 draw queue. It preserves inherited visibility, camera activity, layer and range checks, and prepares point and pose bindings for eligible characters. The [compute kernel](../../../crates/bevy_animated_pointclouds/src/voxel_visibility.wesl) checks the same four side planes and near plane as Bevy. It tests the bounding sphere and transformed box before setting the character slot in a camera mask and the shared union. Resetting the output also clears empty views and recycled slots.

- `cargo test --locked -p bevy_voxel_anim --features experimental-multi-draw render::visibility -- --include-ignored` passed three checks. These cover eligibility, shared models and a separate capture layer, transformed and missing bounds, exact plane contacts, sparse slots across three words and clearing a previous nonempty dispatch.
- `cargo test --locked -p animatrwr --test voxel_submission gpu_visibility -- --ignored --nocapture` matched CPU masks for 82 grid frames in the first run on the RTX 5070 Ti. Three cameras included a full grid, partial views and an empty view. The main camera moved from 266 to 119 visible models. Each comparison included the union. Readback is confined to the test. The submitted images still use the CPU-selected path at this step.

The repeat with both submission tests passed. The partial camera saw 119 characters, the secondary camera saw 13 and the third saw none. Their union contained 120 distinct slots. Skinning only the primary view would miss one, while skinning each camera separately would repeat 12. The candidate pass still has to consider every eligible character. These diagnostic runs do not establish a frame-time improvement.

**Review pause.** The workspace suite passed 339 tests. Formatting, all-target workspace checks, both strict Clippy checks and standalone vertex-only and compute-only checks passed. Local logs are under `target/voxel-rendering/bea361e/7a1/`. The probe runs only when explicitly installed for CPU-built indirect submission. Review the comparison before connecting its masks to skinning or changing the CLI.

#### 7A.2 — Skin the visible union

**Agreed scope.** Opt in with `--graphics medium --submission gpu-indirect` in the viewer and LAB BENCH. In this step the GPU controls skinning and the CPU still builds indirect commands. Keep Auto and the existing three paths unchanged. Reserve centres on the CPU for every eligible character (option A). Revisit GPU compaction and indirect skinning dispatch (option B) if scratch space or launching hidden workgroups becomes expensive. Keep F12 on direct submission for this experiment and exclude the new option from Photographrwr.

- [x] Start with CPU-reserved centre ranges for all eligible slots and one candidate workgroup per character. Read the union bit before transforming points. Hidden slots reserve space but skip skinning. Check capacity and fallback before dispatch. Measure the extra scratch space before considering GPU compaction or indirect dispatch.
- [x] Ensure each visible slot has current centres before any view consumes them. Invalidate reuse on changes to poses, allocations, slot ownership or visibility. A paused camera can expose a previously unskinned character. Start conservatively by rerunning the masked dispatch when a view changes. Check disjoint and overlapping views and recycled slots.
- [x] Keep F12 and Photographrwr on verified direct draws until GPU membership and capture acknowledgements can be checked. Include any direct camera's required slots in the skinning union or use independent scratch storage.

**7A.2 evidence · Based on `ec79877`.** The [masked kernel](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) reads a fifth job word for the character slot. A clear union bit returns before any point or pose reads. Other paths keep four-word jobs. Until 7A.3, the CPU seeds the union with required draws so a frustum-edge disagreement cannot leave an E5 draw reading stale centres. Per-view masks remain independent. When GPU commands take over, narrow this safety measure to cameras that still issue CPU-selected draws.

On the RTX 5070 Ti, [three-camera comparisons](../../../tests/voxel_submission.rs) matched per-view masks and unions for 82 frames per path in the first run. The paused partial view saw 119 characters, a second camera saw 13, and the third saw none. Twelve overlapped and one was exclusive to the second camera. The main camera then revealed the full grid and moved again. At all three positions the 800 × 600 images matched byte for byte across direct and indirect draws and between E5 and masked skinning.

| Vanilla grid · 266 eligible | Visible slots | E5 centres | Reserved centres | Extra scratch |
| --- | ---: | ---: | ---: | ---: |
| Partial, three cameras | 120 | 244,841 · 3.92 MB | 562,442 · 9.00 MB | 5.08 MB |
| Full, three cameras | 266 | 562,442 · 9.00 MB | 562,442 · 9.00 MB | 0 MB |

The allocation logs match these counts at 16 bytes per centre when entering the partial grid first. Both paths can retain full capacity once grown. The comparison excludes masks, jobs, offsets and other GPU allocations. These were correctness checks with diagnostic readback. Defer timing conclusions to 7A.3.

The first F12 test exposed a startup race. Before a live camera report existed, the capture treated its deliberate direct submission as an error. It now uses the direct camera's available path when the frozen path is unknown. All three F12 checks passed, including direct compute reports and matching PNGs across model switches. All five Photographrwr checks passed. The existing export options remain available.

**Verification.** `cargo test --workspace --locked` passed 339 tests. Formatting, workspace all-target checks, both strict Clippy checks and standalone vertex-only and compute-only checks passed. The 16 plugin GPU checks include hidden centres, sparse slots, paused reveals, slot recycling, allocation replacement, capacity fallback and mask reset. Logs are under `target/voxel-rendering/ec79877/7a2/`.

```powershell
cargo test --locked -p bevy_voxel_anim --features experimental-multi-draw -- --ignored --test-threads=1
cargo test --locked -p animatrwr --test voxel_submission -- --ignored --test-threads=1 --nocapture
cargo test --locked -p animatrwr --lib f12_preserves -- --ignored --test-threads=1
cargo test --locked -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1
```

**Review pause.** Try `cargo dev -- view --graphics medium --submission gpu-indirect`. Pause LAB BENCH, move from a partial to a full grid, then return to single view and try F12. Check for missing or stale characters before starting GPU command generation.

**7A.2 sign-off.** The user confirmed `cargo dev` on `992dc3b` and approved 7A.3.

#### 7A.3 — Submit and compare with E5

- [x] Compact visible commands in stable order per view and compatible group. Reset counts, bound writes and validate zero-visible cases. Use separate writable argument and count buffers with storage and indirect usage. Check [indirect count support](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.MULTI_DRAW_INDIRECT_COUNT) and submit `multi_draw_indexed_indirect_count` after visibility, command and centre writes, without a synchronous CPU readback.
- [x] Compare ordered IDs, arguments, counts, posed centres and images with E5. Record candidate uploads, culling and compaction cost, skinning work, synchronisation, GPU time and CPU submission. Use 7B.2 direct draws for the overall comparison. Report full-grid overhead separately from partial and empty views.

**Implementation · Based on `992dc3b`.** The existing `--graphics medium --submission gpu-indirect` opt-in now requests `GpuIndirect`. Auto stays on vertex/direct. F12 uses direct submission and CLI photography retains its existing choices. The viewer can fall back on devices without native counted multi-draw. Strict benchmarks require the requested path.

1. Preserve Bevy's opaque bin order for depth ties and append the remaining eligible slots. Keep the CPU bin for fallback and restore it after rendering so Bevy can track removals. CPU visibility and candidate preparation still cost work.
2. Skin the union of camera masks, seeding it only for CPU-selected draws such as F12. Each [compaction workgroup](../../../crates/bevy_animated_pointclouds/src/voxel_commands.wesl) scans a contiguous compatible run in tiles of 64. Two visibility words give every selected lane a stable output index. Every run has a bounded argument range and an independent count.
3. [Submit](../../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs) one counted call per run, including zero-visible runs. The benchmark records API calls and **CPU reference** members. Only the separate diagnostic reads back GPU counts. During startup, vertex fallback avoids drawing stale centres before GPU commands are ready.

**Correctness.** Repeated the four [7A.2 checks](#7a2--skin-the-visible-union). The kernel test covers sparse and non-monotonic slots, multiple runs, tile boundaries and a reset to zero. The grid test matched the three 800 × 600 RGBA captures against E5 byte for byte after partial and full camera moves, with direct draws as a control.

A separate diagnostic build read back 195 camera/run results. The primary camera emitted 119 or 266 commands on 31 counted frames. Across 82 frames each, the secondary camera emitted 13 and the empty camera emitted zero. Every count and all five argument words including the slot-derived first instance matched the ordered CPU bin. Per-character centre data produced matching hashes for 120 visible characters (244,841 points) and 266 (562,442 points). The empty camera verifies correctness only. It shares the other views' skinning work.

**Uploads.** For one dense 266-slot view with one run, E6 sends 17,184 bytes of visibility inputs (bounds, five planes, eligibility and union seed) and 2,144 bytes of run and member data per frame. E5 sends 5,320 bytes of arguments at full visibility and 20 bytes per visible draw otherwise. These estimates exclude skinning inputs, shared buffers and allocation padding. Both paths reuse paused centres. E6 still submits visibility and compaction separately each frame, with two more queue submissions than E5.

**Verification.** All 339 workspace tests, 17 plugin GPU tests, two installed-grid tests, three F12 tests and five Photographrwr tests passed. Also passed formatting, workspace all-target checks, both strict Clippy checks, standalone vertex and compute builds, and `scripts/benchmark/Test-Report.ps1`. The [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md) now distinguishes reference members from measured calls.

**Headless comparison.** Built with `cargo build --release --locked --bin animatrwr`. Used the same executable (SHA-256 prefix `E222012A3B61`) for both sides, before the final draw helper extraction for Clippy. The test suite above ran on the final code. Ran [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-BaselinePath compute-indirect -CandidatePath gpu-indirect -Pairs 3` on full and partial grids, Quick and Standard. Added a Quick full-grid comparison against `compute-direct`. Each comparison had three A/A and three alternating A/B pairs. Raw logs and reports are under `target/voxel-rendering/992dc3b/7a3/`.

One RTX 5070 Ti, Vulkan 617.42, 800 × 600 image, 4× MSAA, 266 vanilla characters, `running`, local transport 150–175°, no sticks. Values below are **median paired changes in milliseconds**. Positive means E6 took longer. The A/A columns give the largest absolute control delta. Only full-grid playing and paused medians are calibrated. Partial views, tails and the five-frame exit intervals are exploratory.

| Grid and preset | Baseline | Playing | A/A | Paused | A/A | Exit |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Full Quick | CPU indirect | +0.239 | 0.027 | +0.143 | 0.033 | +0.325 |
| Full Standard | CPU indirect | +0.194 | 0.150 | +0.217 | 0.115 | +1.246 |
| Partial Quick | CPU indirect | +0.126 | 0.100 | +0.166 | 0.186 | +0.243 |
| Partial Standard | CPU indirect | +0.120 | 0.049 | +0.159 | 0.076 | +0.516 |
| Full Quick | Compute direct | +0.086 | 0.017 | +0.134 | 0.061 | +1.005 |

All 60 fresh processes reported zero missing draws and zero fallback samples. Full Standard playing was mixed (two slower pairs, one faster). All three full Standard paused pairs and all six partial Standard comparisons across both states were slower. Standard playing and paused p95 changed by +0.295 and +0.317 ms on the full grid, −0.108 and +0.167 ms on the partial grid. One full Standard first entry was an outlier (+127 ms). Keep it in the reports. These headless measurements cannot predict presentation time.

**Separate diagnostics.** One instrumented Quick run per path and grid, outside the timing pairs. Matched GPU timestamps to 249–250 of 250 source frames per phase. Values are medians in microseconds. The CPU spans include preparation, uploads and queue submission where applicable. The GPU spans cover the named passes. They can overlap other work, so adding them does not reconstruct frame time.

| Playing | CPU visibility | CPU command preparation | GPU visibility | GPU compaction | GPU skinning | GPU opaque pass |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full E5 | — | 9.9 | — | — | 17.9 | 422.7 |
| Full E6 | 153.5 | 48.8 | 7.2 | 7.7 | 17.7 | 423.2 |
| Partial E5 | — | 9.0 | — | — | 16.9 | 244.5 |
| Partial E6 | 157.8 | 47.0 | 7.4 | 7.7 | 17.2 | 243.2 |

The CPU draw call spans were below 1 µs each (E6 also includes binding). Paused E6 still spent about 155–156 µs on visibility and 59 µs on command preparation, with no skinning pass. During partial playback E5 launched a median 172 skinning workgroups and E6 launched 266, returning early for hidden slots. Both paths produced the same median vertex invocation count, equivalent to 364,367 points. Full playback launched 266 groups on both paths.

**Recommendation for review.** Retain CPU-built indirect as the compute multi-draw reference. Keep GPU submission experimental and leave Auto unchanged. There is no case for promoting this to High from these measurements. If revisited, first test recording visibility, skinning and compaction together to reduce submission overhead. Then test reusing masks and commands on unchanged paused frames. Measure each change independently before considering compact skinning dispatch.

**7A.3 sign-off.** The user confirmed the interactive review passed. Keep GPU submission opt-in, CPU-built indirect as the compute multi-draw reference and Auto on vertex/direct. Per-voxel occlusion remains a separate 7C investigation.

#### 7A.4 — Reduce GPU submission overhead

**Question.** How much of the 7A.3 regression comes from queue submission, and how much from preparing work every frame? Full-grid playback spent about 202 µs on the CPU preparing and submitting E6 visibility and commands, versus 10 µs preparing E5 commands. GPU visibility and compaction together took about 15 µs. The CPU spans include several operations and can overlap GPU work. Measure the parts before estimating savings.

**A and B are complementary.** A changes how we record the work. B changes who submits it. Keep separate compute passes and shaders throughout. C skips work that remains valid. D reduces the cost of rebuilding it when inputs change.

| Variant | Recording | Extra plugin queue submissions, playing / paused with reusable centres |
| --- | --- | --- |
| E6 at `e3eaec3` | One encoder per active compute pass | 3 / 2 |
| A | One encoder for all active passes, submitted by the plugin | Target 1 / 1 |
| A + B | Same command buffer handed to Bevy before dependent draws | Target 0 / 0 if Bevy can include it in an existing submission |

Count total queue submissions too. Moving a call into Bevy can leave the total unchanged.

##### 7A.4a — Isolate CPU costs

- [x] Reproduce E5 and E6 on `e3eaec3`. Time candidate collection, resource lookups, staging writes, bind group creation, encoding, encoder finish and each submit separately. Record upload bytes and calls, pending writes flushed by the first submit where observable, and GPU pass timestamps.
- [x] Compare playing, stationary pause and camera motion while paused. Identify the largest measured costs. Keep probes and readbacks out of wall-time comparisons.

**Clean baseline · `e3eaec3`.** The only changes through `438f12e` were documentation. Rebuilt with `cargo build --release --locked --bin animatrwr` (SHA-256 prefix `785CBE12715D`). Ran `scripts/Compare-LabBench.ps1` with `-BaselinePath compute-indirect -CandidatePath gpu-indirect -Pairs 3 -Grid full` for Quick and Standard. All 24 fresh headless processes matched the 7A.3 workload and reported native support, zero fallback and zero missing samples. No instrumentation in this binary.

| Full grid | E5 median | E6 median | Paired change | A/A noise | E6 slower |
| --- | ---: | ---: | ---: | ---: | ---: |
| Quick playing | 1.343 ms | 1.457 ms | +0.117 ms (+8.68%) | 0.138 ms | 2/3 |
| Quick paused | 1.302 ms | 1.402 ms | +0.100 ms (+7.68%) | 0.045 ms | 3/3 |
| Standard playing | 1.358 ms | 1.463 ms | +0.110 ms (+8.08%) | 0.065 ms | 3/3 |
| Standard paused | 1.238 ms | 1.368 ms | +0.137 ms (+11.13%) | 0.074 ms | 3/3 |

The first two timing columns summarise the A/B runs independently. The change is the median of paired differences. Quick playing was within noise. Both Standard regressions repeated in every pair, with smaller deltas than in 7A.3. Standard p95 changed by +0.106 ms playing and +0.159 ms paused (exploratory).

**Isolated probes.** Used a separate release copy under `experiments/voxel-rendering/e3eaec3/7a4a/` (binary SHA-256 prefix `DAB5970377DF`). Local `run74.py` alternated E5/E6 order across three CPU runs per path and camera, then ran one timestamp pass per combination. The three cameras were full grid, partial grid and the same partial grid with a lateral pan during pause (±360 world units, 125 frames per cycle). All 24 Quick processes completed without fallback or missing submissions. Local `analysis74.py` wrote `profiles.csv` beside the reports under `target/voxel-rendering/e3eaec3/7a4a/`.

CPU figures are medians of three per-run medians over 250 samples after 30 warmup frames. Timers surround the named operations. Each total uses per-frame sums before taking medians. Do not add independent medians or interpret them as end-to-end savings.

| Full grid · CPU time (µs) | E5 playing | E6 playing | E5 paused | E6 paused |
| --- | ---: | ---: | ---: | ---: |
| Extra candidate extraction | — | 11.1 | — | 11.0 |
| Visibility resource checks and bounds | — | 5.7 | — | 5.7 |
| Camera eligibility and reference masks | — | 2.0 | — | 2.0 |
| Skinning input collection and lookups | 8.2 | 8.5 | 6.8 | 7.2 |
| Draw group collection | 3.9 | 3.9 | 3.7 | 3.8 |
| CPU argument encoding | 1.4 | — | 1.4 | — |
| Staging writes for visibility / commands | — / 4.8 | 5.7 / 2.7 | — / 2.1 | 5.4 / 2.7 |
| Visibility / compaction bind group creation | — | 1.9 / 2.7 | — | 1.8 / 2.6 |
| Encoder creation / recording / finish | 0.6 / 1.3 / 14.8 | 1.5 / 3.7 / 38.4 | — | 1.0 / 2.9 / 30.2 |
| Visibility submit | — | 81.4 | — | 108.2 |
| Skinning submit | 101.8 | 19.1 | — | — |
| Compaction submit | — | 25.3 | — | 29.2 |
| All explicit plugin submits | 101.8 | 126.4 | 0 | 137.3 |

**Where the time went.** The first plugin submission is expensive on both playing paths. Its run medians ranged from 71.8–110.6 µs for E5 and 75.2–105.3 µs for E6. The 7A.3 visibility figure included that cost and the earlier comparison omitted E5’s skinning submit. E6’s two later calls took 43.9 µs together during full playback. Finishing three encoders also cost about 24 µs more than finishing one. These are the clearest targets for A. A single encoder still has to finish and submit its work.

E6 queued four visibility writes (17,184 bytes) before its first submit and two command metadata writes (2,144 bytes) before compaction every full-grid frame. E5 queued one 5,320-byte argument write **after** skinning, or with no plugin submit while stationary and paused. No full-grid job or offset buffers needed rebuilding. The probe measured plugin inputs. Other pending Bevy uploads and driver bookkeeping inside the shared queue could not be attributed individually. Check whether B moves the cost into Bevy's later submit.

**Paused movement.** On a stationary partial grid both paths skipped skinning. During the pan E5 dispatched on 220/250 frames in each run. On those frames it rebuilt two buffers (median 3,656 bytes) and spent 12.5 µs rebuilding, including 5.0 µs initialising buffers and 3.3 µs creating bindings. E6 reused its job buffers but dispatched on all 250 frames as the frustum changed. Plugin submit time rose from 138.4 to 153.9 µs on E6 and from zero to 76.0 µs on E5 across all paused samples. For C, test stationary reuse and first-frame reveals independently.

**GPU timestamps.** Matched 249–250 source frames per phase. Values are medians in µs from separate diagnostic runs. Opaque time includes the whole pass. E5 pan skinning covers only the 220 dispatched frames.

| Workload | E6 visibility / compaction | Skinning E5 / E6 | Opaque E5 / E6 |
| --- | ---: | ---: | ---: |
| Full playing | 7.2 / 7.9 | 18.2 / 18.4 | 422.4 / 423.2 |
| Full paused | 7.2 / 7.7 | — / — | 415.7 / 416.0 |
| Partial playing | 7.4 / 7.7 | 16.6 / 17.2 | 242.9 / 243.7 |
| Partial paused | 7.4 / 7.7 | — / — | 247.3 / 247.8 |
| Partial paused with pan | 7.4 / 7.7 | 16.1 / 16.4 | 228.2 / 226.6 |

**Review pause.** Try A next, keeping shader inputs and the three pass boundaries fixed. Compare finish and submit time alongside clean wall times. B and C remain especially relevant while stationary, when A alone still needs one explicit submit. Leave D until the larger costs have been remeasured.

##### 7A.4b — A · Record once and submit once

- [x] Separate recording from submission in [visibility](../../../crates/bevy_animated_pointclouds/src/render/visibility/gpu.rs), [skinning](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) and [compaction](../../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs). Bridge `PrepareBindGroups` and `RenderGraphSystems::Begin` without changing candidate order or shader inputs.
- [x] Record clears and visibility before both consumers, skip reusable centres and submit before drawing. Check pending writes, early returns and direct cameras. Compare A to E6, including any lost overlap from starting GPU work later.

**Implementation · Based on `436bb5a`.** Only `GpuIndirect` installs the [shared encoder](../../../crates/bevy_animated_pointclouds/src/render/compute.rs). The first active pass creates it. `PrepareBindGroups` records visibility then skinning when centres need refreshing. `RenderGraphSystems::Begin` appends compaction and drains the encoder before camera draws. The submit system runs even if compaction returns early, so a direct camera can consume recorded work. An empty encoder resource submits nothing. CPU-built draws and the standalone visibility probe keep immediate submission. Shader inputs, candidate order and Auto are unchanged.

**Protocol.** Preserved the 7A.4a E6 executable (`785CBE12715D`) and built A (`A7BA530312C3`) with `cargo build --release --locked --bin animatrwr`. [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) now accepts `-RenderPath gpu-indirect` alongside `-Baseline`, `-Candidate` and `-Difference` to hold the renderer fixed across builds. Same hardware and workload as 7A.4a. Compare median paired changes with the maximum absolute A/A delta in each series. Negative changes favour A. Reports are local under `target/voxel-rendering/436bb5a/7a4b/`.

**Clean results.** The 52 headless processes all reported native `gpu-indirect`, no missing draws and no fallback. Each series used as many A/A pairs as A/B pairs. Repeated Standard with four pairs to balance AB/BA order after the first series landed within noise. Changes are medians of paired differences in milliseconds.

| Grid / preset | Pairs per series | Playing | A/A noise | Paused | A/A noise | Exit median | Exit p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Full Quick | 3 | −0.100 | 0.140 | −0.020 | 0.080 | −0.150 | −0.276 |
| Full Standard | 3 | −0.130 | 0.143 | −0.126 | 0.150 | +0.001 | +0.760 |
| Full Standard repeat | 4 | −0.088 | 0.077 | −0.096 | 0.193 | +0.021 | +1.530 |
| Partial Standard | 3 | −0.069 | 0.022 | −0.071 | 0.012 | −0.792 | +1.080 |

Both full-grid medians improved in all seven Standard pairs. Only playback in the repeat cleared its noise threshold (−5.97%). Paused improvement remains inconclusive. Repeat p95 changed by −0.087 ms playing and −0.100 ms paused. Partial-grid and tail measurements are exploratory. In particular, the slowest five-frame exit in each full Standard run was worse in all seven pairs. The repeat's +1.530 ms exceeded its 1.191 ms A/A range. Exit medians were stable. Recheck the tail before adopting this strategy or making claims about the interactive viewer.

**Correctness.** Passed formatting, workspace all-target checks, both strict Clippy checks, standalone vertex and compute builds, 339 workspace tests and the benchmark report fixtures. The 18 plugin GPU tests include a new test for writes queued after recording, ordered clear and copy operations, and draining earlier work without compaction. Two installed-grid tests checked the masks and exact 800 × 600 pixels, direct cameras, partial and full reveals and an empty view. Three F12 and five Photographrwr tests passed. Used the [7A.2 commands](#7a2--skin-the-visible-union).

**Separate CPU and GPU probes.** The ignored experiment in `experiments/voxel-rendering/436bb5a/7a4b/` repeated the 7A.4a protocol with reference probe `DAB5970377DF` and candidate `99A284C1BBD0`. All 24 Quick processes passed. Each path had three CPU runs and one GPU timestamp run per camera. CPU values below are the median of three run medians in µs. Each combined cost sums finish and submit **per frame** before taking medians. Counts cover explicit voxel compute submissions, excluding Bevy's own queue work.

| Workload | Submits E6 → A | Finish E6 → A | Submit E6 → A | Combined cost E6 → A |
| --- | ---: | ---: | ---: | ---: |
| Full playing | 3 → 1 | 42.5 → 30.6 | 153.0 → 90.6 | 206.3 → 127.3 |
| Full paused | 2 → 1 | 30.9 → 26.3 | 137.6 → 109.9 | 168.8 → 136.1 |
| Partial playing | 3 → 1 | 40.2 → 30.4 | 154.3 → 116.5 | 210.9 → 146.5 |
| Partial paused | 2 → 1 | 30.6 → 25.6 | 139.3 → 115.2 | 170.2 → 140.3 |
| Paused pan | 3 → 1 | 40.1 → 30.4 | 151.6 → 116.5 | 203.0 → 147.4 |

**Overlap.** During full playback, A held visibility work for 94.9 µs and skinning work for 80.8 µs between recording and starting the shared finish. This measures the CPU opportunity to submit earlier. Actual GPU idle time remains unknown. In 249–250 matched frames per phase the full playing opaque pass took 423.9 µs on both builds. Visibility, skinning and compaction took 7.2 / 18.2 / 7.9 µs on E6 and 7.2 / 17.7 / 7.7 µs on A. Stationary pause skipped skinning on both builds. The pan dispatched skinning on every sampled frame. No sustained playback penalty surfaced in these runs.

**Review pause.** Keep A as the candidate for comparison with B. Its CPU saving is repeatable, but the full-grid playback gain only narrowly cleared noise in the repeat. Preserve the original E6 executable. Recheck exit tails separately and measure Bevy's total submissions before deciding whether B helps. Keep Auto unchanged.

##### 7A.4c — B · Let Bevy submit the buffer

- [x] Trace Bevy 0.20.1's `PendingCommandBuffers` and render graph ordering. Prove the buffer executes after its uploads and before every dependent camera, including F12. Retain A's explicit submit if ordering cannot be guaranteed.
- [x] Compare A + B against A with identical work. Check whole-frame CPU and GPU timing for costs shifted into Bevy's submission.

**Ordering · Based on `61aa489`.** The [GPU-indirect system](../../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs) chains preparation and handoff in `RenderGraphSystems::Begin`, explicitly before `Render`. It takes the [shared encoder](../../../crates/bevy_animated_pointclouds/src/render/compute.rs) once, even if compaction returned early. Direct cameras such as F12 may still need the visibility and skinning work. An empty resource appends nothing. The shader passes, queue writes, draw order and runtime selection stay the same. Direct and CPU-built paths still submit their own compute work.

1. In Bevy 0.20.1, `bevy_core_pipeline/src/lib.rs` places the camera driver in `Render` and submission in `Submit`. Camera schedules append their encoders to the same list after the voxel encoder.
2. In `bevy_render/src/renderer/render_context.rs`, `PendingCommandBuffers::finish` drains the list. Native workers finish in parallel and restore insertion order by index. Wasm finishes sequentially. `bevy_core_pipeline/src/schedule.rs` submits the non-empty list together.
3. Pending writes on the same queue precede the recorded commands (`wgpu-core` 30.0.2, `device/queue.rs`). Thus uploads precede voxel compute and every dependent camera read. Bevy's `renderer/mod.rs` still submits a separate screenshot and readback encoder after the graph. Recheck these assumptions if the graph or engine changes.

**Clean comparison.** Built with `cargo build --release --locked --bin animatrwr`. Used [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-RenderPath gpu-indirect -Pairs 4`, comparing the saved A binary (`A7BA530312C3`) with A + B (`082EEDD2284E`). Each series starts with four A/A pairs then four alternating A/B pairs. Same hardware and scene as 7A.4b. Local reports under `target/voxel-rendering/61aa489/7a4c/`. Negative paired changes in ms favour Bevy submission. Noise is the largest absolute A/A difference.

All 48 headless runs reported native GPU-indirect draws with zero fallback and zero missing draws. Each Standard full-grid run drew 266,000 character instances across 1,000 samples, dispatched skinning 500 times and reused centres 500 times. The cache stayed at 266 models and 4,696,144 bytes. The partial view submitted 172,662–172,693 instances as animated bounds crossed the frustum.

| Grid / preset | Playing Δ | Noise | Faster | Paused Δ | Noise | Faster | Exit median Δ | Exit p95 Δ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Full Quick | −0.0255 | 0.034 | 4/4 | −0.0375 | 0.091 | 3/4 | +0.371 | +0.0655 |
| Full Standard | −0.0565 | 0.208 | 3/4 | −0.0455 | 0.122 | 3/4 | −0.4955 | −1.8835 |
| Partial Standard | −0.0115 | 0.057 | 2/4 | −0.0545 | 0.036 | 2/4 | −0.628 | −1.994 |

Full Standard medians moved by −4.06% playing and −3.41% paused. Both fell inside A/A variation. The corresponding p95 changes were −0.0545 and −0.0095 ms. The slowest five-frame exit improved in all four Standard full-grid pairs, just inside its 1.885 ms noise bound. The partial-grid exit p95 shift exceeded its 1.523 ms bound in aggregate, with three faster pairs. Treat partial views and transitions as exploratory. These runs do not establish that B reverses A's exit regression against the original E6.

**Correctness.** Passed `cargo fmt --all --check`, all-target workspace checks, standalone vertex and compute checks, both strict Clippy checks, 339 workspace tests and the report fixtures. The [7A.2 GPU checks](#7a2--skin-the-visible-union) passed with 19 plugin, two installed-grid, three F12 and five Photographrwr tests. The new ordering test queues a write after recording, clears half the buffer, hands off twice and verifies that both simulated cameras see the same result from a single queued encoder. The grid tests compare pixels and visibility including empty and mixed views. F12 verified direct capture alongside GPU visibility.

**Submission counts and timings.** The isolated probe (`6E7B1B4AAF82`) selected explicit submission or Bevy handoff in the same executable. Its 34 Quick runs comprised four count traces, three CPU runs and two GPU runs per method for each of full, partial and paused pan. The four count traces covered full and partial views. Counting wgpu-core `Queue::submit` calls confirmed **3 → 2 per frame** in all 2,000 steady samples, playing and paused. The plugin's extra submit disappeared. The graph submitted a median of ten pending buffers together instead of nine, followed by the separate readback submission. Visibility and command uploads stayed at 19,328 bytes per frame.

Times below are medians of run medians in µs, A → A + B. The plugin column times explicit finish and submission or the handoff. The Bevy column covers the graph's Submit set including scheduling overhead. Combined sums both spans per frame. Render covers the CPU render schedule from before extraction commands to cleanup. GPU spans the first visibility command through the last camera, including any gaps between submissions. It excludes the later readback and presentation.

| Scenario | Plugin CPU | Bevy CPU | Combined CPU | Render CPU | GPU span |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full playing | 144.7 → 0.1 | 189.9 → 285.8 | 335.5 → 285.9 | 791.4 → 765.8 | 801.1 → 617.0 |
| Full paused | 136.4 → 0.1 | 165.4 → 276.7 | 299.4 → 276.8 | 766.4 → 727.6 | 818.0 → 585.7 |
| Partial playing | 142.3 → 0.1 | 183.2 → 274.9 | 327.0 → 275.0 | 788.1 → 723.7 | 610.8 → 436.8 |
| Partial paused | 111.3 → 0.1 | 161.6 → 265.5 | 286.7 → 265.6 | 746.3 → 703.3 | 626.1 → 417.8 |
| Paused pan | 144.6 → 0.1 | 185.1 → 283.0 | 330.1 → 283.1 | 767.6 → 725.3 | 617.2 → 420.0 |

In 249–250 matched frames per phase the full playing opaque pass stayed near 423 µs. Visibility, skinning and compaction stayed at 7.2 / 17.9 / 7.7 µs. Stationary pause skipped skinning and the paused pan dispatched it throughout. B starts compute later, alongside camera work. The shorter GPU interval includes the effect of moving that start time. Individual shader costs barely changed.

**Measurement limits.** Use only the corrected diagnostics in `7a4c/ordered/` for this comparison. The first probe allowed query resolution before the final timestamp and relied on submission index gaps. wgpu can reserve indices without submitting. The corrected probe explicitly orders the last timestamp before `resolve_encoder` and counts calls in separate untimed runs. No instrumentation ran in the clean builds.

**Review approved.** Carry A + B into 7A.4d. One fewer queue call and lower combined CPU costs justify the small handoff change. A repeatable frame-rate gain remains unproven. Keep Auto and the direct paths unchanged.

##### 7A.4d — C · Reuse unchanged work

- [x] Track validity separately for visibility, centres and commands. Cover camera and layer changes, bounds, poses, slot reuse, membership, draw order, bindings, buffer replacement and device recreation. A paused animation alone cannot establish validity.
- [x] Target zero voxel compute dispatches on a stationary paused grid. Check first-frame reveals, empty views, camera removal, unpausing and grid transitions against forced rebuilds.

**Implementation · Based on `de74c90`.** Keep the CPU reference and gather current inputs every frame. Check each GPU result against the data that produced it. Playback state alone never authorises reuse.

| Result | Conditions for reuse |
| --- | --- |
| [Visibility masks](../../../crates/bevy_animated_pointclouds/src/render/visibility/gpu.rs) | Same compiled kernel, output buffer, slot bounds, camera planes in order, eligibility words and direct-camera union seeds. A recording advances the mask revision, even for an in-place update. Missing views or failed preparation invalidate it. The standalone CPU-path probe keeps dispatching. |
| [Posed centres](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) | Keep the existing checks for jobs, entities, allocation revisions, pose writes, buffers and kernel. A new mask recording forces skinning on the same frame. A pose write alone can refresh centres even if bounds are unchanged. |
| [Counted commands](../../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs) | Same mask buffer and revision, compaction kernel, argument and count buffers, ordered runs and ordered slot/index-count pairs. Recollect camera bindings and install and restore phase entries every frame. A binding change that leaves the numeric arguments identical can use the same commands with the new binding. |

All cached outputs belong to render-device resources. Replacing the device starts with no valid recording. The 19 plugin GPU tests passed, including readbacks after changes to camera count, eligibility, bounds, planes, sparse slots, direct seeds, run offsets, order, point counts and buffer identities. Repeating unchanged inputs left the shared encoder empty in the mask and command tests.

**Forced rebuild comparison.** The local `experiments/voxel-rendering/de74c90/7a4d/` fixture extended [the installed-grid test](../../../tests/voxel_submission.rs) with a fixed 60 Hz clock and counters at all three dispatch sites and the voxel encoder handoff. Ran `cargo test --locked --test reuse74d -- --nocapture --test-threads=1` in that copy, first with reuse, then forcing a fresh mask revision every frame. Neither the counters nor the force switch ship in the plugin.

| Stationary paused sample | Visibility | Skinning | Compaction | Voxel encoders queued |
| --- | ---: | ---: | ---: | ---: |
| Partial grid · 250 frames | 0 | 0 | 0 | 0 |
| Full grid · 250 frames | 0 | 0 | 0 | 0 |
| Forced · same 500 frames | 500 | 500 | 500 | 500 |

All 13 pairs of 800 × 600 RGBA captures matched byte for byte. The script checked the first reveal from 119 to 266 visible characters, removal of a secondary camera, one playback step and re-pause, an empty view and return, grid exit and re-entry, and a return to the partial grid. The empty image was uniform and the playback step changed the image. Each change that needed new masks recorded all three passes on that frame. GPU masks matched the independent CPU reference throughout. Regular camera rendering and indirect draws continued while voxel compute was idle.

**Matched releases.** Ran `cargo build --release --locked --bin animatrwr` and [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-RenderPath gpu-indirect -Preset standard -Pairs 4` for each grid. Compared 7A.4c (`082EEDD2284E`) with reuse (`B79485B6426C`) on the same 800 × 600 Vulkan workload. Each grid had four A/A controls and four alternating A/B pairs. All 32 processes used native GPU-indirect rendering with zero fallback or missing draws. Each retained 266 cached models. All full-grid runs submitted 266,000 members across 1,000 samples. The benchmark's dispatch counter covers skinning only.

| Headless Standard | Median paired Δ (ms) | Change | Largest A/A Δ (ms) | Faster pairs | p95 Δ (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full playing | +0.0110 | +0.85% | 0.012 | 1/4 | +0.0390 |
| Full paused | −0.0315 | −2.48% | 0.062 | 4/4 | +0.0025 |
| Partial playing | −0.0255 | −1.88% | 0.073 | 2/4 | −0.0310 |
| Partial paused | −0.0245 | −1.92% | 0.091 | 3/4 | +0.0610 |

Every median stayed within its A/A variation. Full-grid exit median and p95 moved by −0.3335 and −0.0015 ms respectively. Partial-grid exit median and p95 moved by −0.3050 and +0.0875 ms. Transitions, tails and partial views remain exploratory. Local reports are in `target/voxel-rendering/de74c90/7a4d/`.

**Verification.** Passed formatting, both strict Clippy checks, all-target workspace and standalone vertex and compute checks, 339 workspace tests, 19 plugin GPU tests, two installed-grid comparisons, three F12 and five Photographrwr checks. Used the [7A.2 commands](#7a2--skin-the-visible-union). Cargo reused an instrumented debug library during the first grid check. Rebuilt from workspace sources and repeated the grid, F12, photography and workspace tests without probe symbols. The clean release comparisons preceded the probe. Give future instrumented copies their own Cargo target directory.

**Review complete.** Retain reuse for the GPU-indirect experiment. It eliminates idle dispatches with exact image parity. The CPU still collects candidates and validates bindings on every frame. Review the moving-grid cost in 7A.4e before attributing a frame-time improvement to reuse. Keep Auto unchanged.

##### 7A.4e — D · Reduce CPU preparation and uploads

- [x] Profile remaining traversals and repeated lookups. Separate moving cameras from moving characters.
- [x] Evaluate persistent slot and run metadata, sharing character table data where layout and ownership permit. Preserve depth-tie order, fallback and independent diagnostic comparisons.
- [x] Measure changes individually on moving scenes where C cannot skip all work. Compare full and changed-range uploads against the 7A.3 dense-view estimate of 19,328 bytes per frame. Record retained memory and invalidation costs.

**CPU profile · Based on `1cca39a`.** Used isolated release copies under `experiments/voxel-rendering/1cca39a/7a4e/` with their own Cargo target. Each variant ran three fresh Quick processes per scene with `benchmark --headless --graphics medium --submission gpu-indirect`. Sampled frames 30–279 in each phase. The camera experiment moved the paused partial view 360 units either side of its starting position over two cycles. All scenes used 266 characters. Results below are medians of process medians for CPU scopes and medians of process totals divided by 250 for upload counts and sizes.

- Baseline full playback spent 11.8 µs extracting candidates, 5.9 µs checking rows, pages and bindings and filling bounds, 1.7 µs building view masks and 4.0 µs gathering commands. These are CPU scopes, separate from GPU execution.
- Retain eligible point leases and pose handles, refreshing bounds and binding requests once per draw and dropping absent entries at the end of extraction. Resolve current slots from the existing character table. Keep animated bounds separate from its 64-byte rows. Neither the shader layout nor the vertex renderer needs to change.
- Rebuild the ordered list from the current opaque phase. The partial view changed member order or contents on about 7 of 250 playing frames and 220 of 250 camera-motion frames. Caching a run by membership alone could change the winner of a depth tie. Compare the ordered numeric input with the existing snapshot instead. Keep the CPU visibility reference independent.

**Moving scenes.** Keep at most one contiguous upload per input, spanning the first through last changed row. This limits write count even when changes alternate. Clear an unseeded output union on the GPU. A non-zero seed from a direct camera still needs writing on every new mask dispatch because the previous dispatch can set additional bits.

| Quick scene | Full writes, bytes/frame | Skip equal buffers, bytes/frame | Trim changed range, bytes/frame | Writes/frame after trimming |
| --- | ---: | ---: | ---: | ---: |
| Full playing | 19,328 | 17,024 | 17,024 | 1.00 |
| Partial playing | 19,328 | 17,084 | 17,066 | 1.04 |
| Partial paused with moving camera | 19,328 | 1,953 | 1,293 | 1.88 |
| Stationary paused | 0 | 0 | 0 | 0 |

The totals cover visibility and command inputs only. Full playback changes the 266 × 64-byte bounds buffer every frame. Planes, eligibility and command inputs stayed constant. A camera pan changes the planes and often reorders members, leaving the bounds untouched. Trimming cut another 34% off the pan uploads without adding calls. It gave no extra saving on the dense playing view.

| Isolated change | Full playing CPU observation |
| --- | --- |
| Retain candidate handles | Extraction fell from 11.8 to 9.2 µs. Bounds and validation rose from 5.9 to 7.0 µs. |
| Resolve the ready row once | 6.9 µs for bounds and validation. No convincing timing benefit on its own. Keep one authoritative lookup and avoid a second slot cache. |
| Skip unchanged buffers and zero seed | Visibility upload scope fell from 6.2 to 2.9 µs and command uploads from 2.7 to 0.4 µs. |
| Trim changed edges too | 2.8 and 0.4 µs respectively. Moving-camera upload scopes totalled 4.1 µs versus 4.0 µs for skipping alone. Retain for lower transfer volume. |

**Lifetime and invalidation.** Reuse C’s existing CPU snapshots. No new GPU buffers or extra per-slot table. The extraction map keeps one current handle pair per eligible entity. Its candidate record is 112 bytes including the seen flag and alignment. Refresh changed handles before use, release stale entries after the camera scan and keep checking GPU bindings each frame. A resized input or missing buffer gets a complete upload. Empty views and the standalone diagnostic cannot supply previous input data for a later masked dispatch. Device recreation starts with fresh resources. Rebuild mask and count outputs whenever C requires it, independently of whether input buffers needed writing.

**Clean comparison.** Built with `cargo build --release --locked --bin animatrwr`. Ran `scripts/Compare-LabBench.ps1 -RenderPath gpu-indirect -Grid full -Preset standard -Pairs 4` against `1cca39a` with A/A controls. Release SHA-256 prefixes were `B79485B6426C` and `FE2634E440E2`. All 16 runs used native GPU-indirect with 266 models, 562,442 points, `running`, 800 × 600 and 4× MSAA. Each reported 1,000 calls, 266,000 members, 500 dispatches and 500 reuses, with no fallback or missing draws.

| Full grid | Median paired Δ (ms) | Change | Largest A/A Δ (ms) | Faster pairs | p95 Δ (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playing | −0.0695 | −4.92% | 0.123 | 3/4 | −0.1175 |
| Paused | +0.0360 | +2.81% | 0.057 | 1/4 | −0.0130 |

Both medians stayed within A/A variation. The exploratory five-frame exit median moved by −0.2100 ms and p95 by −0.4945 ms. Keep diagnostic timings separate from the clean comparison. The isolated variants measured candidate extraction, row validation and the two upload scopes. A repeated timer in the temporary skinning instrumentation invalidated that separate scope, so no skinning timings are used here.

**Verification.** Passed formatting, both strict Clippy checks, workspace all-target checks, standalone vertex and compute checks, 340 workspace tests, 19 GPU tests, two installed-grid comparisons, three F12 and five Photographrwr checks. Added coverage for changed spans, replacing an eligible character’s point allocation and transform, and a new camera plane arriving while the grid is empty. The 45 diagnostic processes and 16 clean processes logged to `target/voxel-rendering/1cca39a/7a4e/`. The isolated probe build occupies about 5 GB there.

**Review approved.** Retain D for fewer queue writes and lower transfer volume. A reliable frame-time gain remains unproven. Carry A–D into the comparison with E5 and original E6 in 7A.4f.

##### 7A.4f — Compare and decide

- [x] Repeat 7A.3 ordered command, count and centre readbacks, including empty and mixed cameras.
- [x] Repeat installed-grid image checks, F12 and photography. Test fallback when pipelines or device features are unavailable.
- [x] Match the retained release executable to the 7A.4e measurements and the original E6 executable to 7A.4a. Keep diagnostic builds separate from timed runs.
- [x] Use the [LAB BENCH workflow](../../skills/benchmark-lab-bench/SKILL.md) for matched release comparisons. Compare each change with its predecessor and the best combination with original E6 and E5. Record A/A noise, paired playing and paused medians, p95, exits and submission counts. Keep partial-grid and transition findings exploratory.

**Timing results · `4012c3d`.** The combined GPU path improved on original E6 in all four full-grid pairs for both playback and pause. Its median advantage over the original exceeded the matching A/A variation. Against CPU-built E5, neither full-grid median cleared that threshold. These runs no longer show the 7A.3 regression relative to E5. They do not establish a performance win over E5.

**Protocol.** Ran `scripts/benchmark/Test-Report.ps1` and [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-Preset standard -Pairs 4` for both `-Grid full` and `-Grid partial`. Each of four comparisons used four A/A pairs then four alternating A/B pairs. Kept all 64 fresh headless runs. Reports are under `target/voxel-rendering/4012c3d/7a4f/`.

- **Original E6 → A–D** used `-RenderPath gpu-indirect` with the saved `e3eaec3` and `4012c3d` binaries. SHA-256 prefixes `785CBE12715D` and `FE2634E440E2` matched the locked release builds from 7A.4a and 7A.4e.
- **E5 → A–D** used the same `4012c3d` executable on both sides with `-BaselinePath compute-indirect -CandidatePath gpu-indirect`. This isolates CPU-built versus GPU-built commands with compute skinning.
- RTX 5070 Ti, Vulkan 617.42, 800 × 600 image, scale 1, 4× MSAA, en-GB, `game/vanilla` with local animations, 266 characters, 562,442 points, `running`, local transport 150–175°, sticks off. Each process used 120 warm-up frames, 500 samples per state and ten grid cycles.

**Combined comparison.** Times in ms. The two absolute columns show medians across runs. Changes are medians of paired differences, so they can differ from the difference between columns. Negative favours A–D. A/A is the largest absolute control difference. Only the full-grid playing and paused medians are calibrated. Treat partial views, tails and exits as exploratory.

| Reference | Grid · state | Reference median | A–D median | Paired Δ | Change | A/A | Faster | p95 Δ |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original E6 | Full · playing | 1.4285 | 1.3310 | −0.0935 | −6.58% | 0.054 | 4/4 | −0.0230 |
| Original E6 | Full · paused | 1.4280 | 1.2225 | −0.2105 | −14.74% | 0.081 | 4/4 | −0.2795 |
| E5 | Full · playing | 1.3470 | 1.3410 | −0.0060 | −0.45% | 0.055 | 3/4 | +0.0170 |
| E5 | Full · paused | 1.2365 | 1.2585 | +0.0310 | +2.51% | 0.069 | 1/4 | +0.0515 |
| Original E6 | Partial · playing | 1.4485 | 1.2990 | −0.1430 | −9.87% | 0.118 | 4/4 | −0.1350 |
| Original E6 | Partial · paused | 1.3825 | 1.2280 | −0.1545 | −11.16% | 0.217 | 4/4 | −0.1315 |
| E5 | Partial · playing | 1.3250 | 1.3065 | −0.0185 | −1.39% | 0.095 | 2/4 | +0.0105 |
| E5 | Partial · paused | 1.2040 | 1.2255 | +0.0315 | +2.62% | 0.034 | 1/4 | +0.0515 |

Five-frame exit median / p95 deltas in ms were −0.7170 / −1.1910 against original E6 and −0.1725 / −0.0055 against E5 on the full grid. Partial-grid equivalents were −0.7225 / −0.6415 and −0.1615 / −0.2340. The slower exit tail in A alone did not recur in the combined full-grid series.

**Submission counts.** All runs reported native support, zero fallback, zero missing submissions, 1,000 draw calls, 500 skinning dispatches and 500 centre reuses. Full grids had 266,000 reference members and partial grids 172,655–172,694. These counters do not measure GPU command counts or queue submissions.

**Queue submissions.** Ran three additional full-grid Quick processes with `RUST_LOG=warn,wgpu_core::device::queue=trace,bevy_voxel_anim::render::skinning::dispatch=trace`. Counted exact `Queue::submit` entries between consecutive skinning markers for 250 intervals within each steady phase. Excluded these traces from timings. Each column was constant across all 250 intervals.

| Path | Playing submits/frame | Paused submits/frame |
| --- | ---: | ---: |
| Original E6 | 5 | 4 |
| E5 | 3 | 2 |
| E6 with A–D | 2 | 2 |

The final path hands work to Bevy even on frames that require all three compute passes. As in [7A.4c](#7a4c--b--let-bevy-submit-the-buffer), the totals include the graph and the separate readback submission.

**Correctness.** Repeated the [7A.2 checks](#7a2--skin-the-visible-union) with `--locked` on the workspace. All 19 GPU tests, two installed-grid tests, three F12 tests and five Photographrwr tests passed. The 62 feature-enabled plugin unit tests and strict benchmark rejection test also passed. The installed-grid test verified the union and three camera masks for 82 frames per path and compared three 800 × 600 RGBA images byte for byte with E5 and compute/direct at `running` 0.35 s.

**Independent readback.** Adapted the [installed-grid fixture](../../../tests/voxel_submission.rs) in `experiments/voxel-rendering/4012c3d/7a4f/`. Read arguments, counts and centres during render cleanup after Bevy submitted the shared encoder and restored the CPU bins. The release diagnostic used a separate Cargo target. It never ran inside a timed comparison.

- All 195 camera results matched the CPU bin in order, including all five indexed argument words per command and the slot-derived first instance. The primary camera alternated direct and counted draws. Its counted runs produced 119 commands ten times and 266 commands 21 times. The secondary camera produced 13 on all 82 frames. The camera facing away produced zero on all 82 frames.
- The visible union covered 120 characters (244,841 points) or 266 (562,442 points). Hashes of sorted per-character centre blocks matched E5 in both cases, 41 frames each. The empty camera shared the other cameras’ skinning work.

**Individual changes.** Rechecked the five existing full-grid Standard series (76 processes) against the executable hashes, workload and submission logs. Both A series are included. Each row compares with the immediate predecessor. Do not add the deltas across series. Values in ms show paired median Δ / A/A for playback and pause, then paired p95 deltas and exit changes.

| Change | Pairs | Playing | Paused | p95 playing / paused | Exit median / p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [A · One encoder](#7a4b--a--record-once-and-submit-once) | 3 | −0.1300 / 0.143 | −0.1260 / 0.150 | −0.2400 / −0.1990 | +0.0010 / +0.7600 |
| A repeat | 4 | −0.0875 / 0.077 | −0.0955 / 0.193 | −0.0865 / −0.1000 | +0.0210 / +1.5295 |
| [B · Bevy submission](#7a4c--b--let-bevy-submit-the-buffer) | 4 | −0.0565 / 0.208 | −0.0455 / 0.122 | −0.0545 / −0.0095 | −0.4955 / −1.8835 |
| [C · Reuse](#7a4d--c--reuse-unchanged-work) | 4 | +0.0110 / 0.012 | −0.0315 / 0.062 | +0.0390 / +0.0025 | −0.3335 / −0.0015 |
| [D · Preparation and uploads](#7a4e--d--reduce-cpu-preparation-and-uploads) | 4 | −0.0695 / 0.123 | +0.0360 / 0.057 | −0.1175 / −0.0130 | −0.2100 / −0.4945 |

**Fallback.** Repeated each of these cases twice on the same adapter with viewer fallback allowed. Used `cargo build --release --locked --bin verify74f` in the isolated copy and selected the device or pipeline condition at startup. No fault switches or blocking readbacks ship in the plugin.

| Condition | Observed path on the primary camera | Image check |
| --- | --- | --- |
| Normal GPU submission | GPU indirect, alternating with compute/direct via `NoIndirectDrawing` | All three matched E5 exactly |
| Disabled `MULTI_DRAW_INDIRECT_COUNT` on the device | Compute/direct with `IndirectCountUnsupported` | All three matched E5 exactly |
| Withheld compaction kernel | Vertex/direct with `Pending` on the counted view. The restricted view kept compute/direct | All three counted-view images matched the vertex control exactly |
| Withheld skinning kernel | Vertex/direct on both views | Same vertex images for E5 and E6 requests |

The first missing-compaction run failed the original cross-path equality assertion. Saved both sides separately and compared every pixel against the independent vertex control. One of 480,000 pixels changed on the partial grid at (500, 0), from RGBA (84, 13, 0, 255) with compute to (71, 13, 0, 255) with vertex skinning. Both full-grid views matched exactly. The difference repeated and followed the skinning path. The precise numerical cause is unconfirmed. Keep exact checks. The initial diagnostic parser also expected centre counts where the probe reported bytes. Dividing by the 16-byte centre stride reconciled both totals.

**7A.4f sign-off.** Retain A+B+C+D together as the opt-in E6 implementation. A and B eliminate the plugin’s extra queue submissions. C skips unchanged work. D reduces uploads while preserving draw order. Keep E5 as the compute multi-draw reference and Auto on vertex/direct. On this adapter the original full-grid regression against E5 is no longer measurable, and the remaining differences do not justify promoting E6. These headless tests cover one adapter and a synchronised grid. Windowed performance, other devices and independent character motion remain unverified here.

#### 7A.5 — Make billboard paths permanent

**Approved direction · Option A.** Compile all four billboard paths into every `bevy_voxel_anim` build. The application already does this. Standalone hosts will lose the smaller vertex-only and compute-only build configurations. Neither feature adds dependencies. This supersedes [Plan 27’s original Cargo migration](../plan_00027_point_cloud_render_strategies.md#cargo-migration). Keep the existing startup API, CLI and device checks.

| Requested path | Runtime contract |
| --- | --- |
| Vertex/direct | Plugin default, Auto and Low. No posed pipelines, centre allocation, compute dispatch or indirect uploads. |
| Compute/direct | Medium default. Skin once and draw directly. Skip indirect grouping and argument uploads. |
| Compute/CPU indirect (E5) | Explicit Medium option and compute multi-draw reference. Continue reporting possible driver emulation. |
| Compute/GPU indirect (E6) | Keep A+B+C+D. Experimental opt-in for viewer and benchmark only. Require native indirect count support. Keep F12 direct and preserve Photographrwr’s existing choices. |

##### 7A.5a — Remove compile-time selection

- [x] Remove `experimental-compute-skinning` and `experimental-multi-draw` from the [plugin manifest](../../../crates/bevy_voxel_anim/Cargo.toml) and [application dependency](../../../Cargo.toml). Remove their `cfg` branches from modules, exports, systems, examples and tests. Keep unrelated platform and test guards.
- [x] Audit [strategy](../../../crates/bevy_voxel_anim/src/strategy.rs) and [status](../../../crates/bevy_animated_pointclouds/src/render/status.rs). Remove `VoxelRenderIssue::NotCompiled` if unreachable and update exhaustive matches. Preserve distinct reasons for device limits, unsupported features, view restrictions and pending pipelines.

##### 7A.5b — Keep inactive paths idle

- [x] Trace [shader registration](../../../crates/bevy_voxel_anim/src/lib.rs), [render setup](../../../crates/bevy_animated_pointclouds/src/render/mod.rs), pipeline specialisation, queueing and draw commands. Use startup preferences to schedule only the requested work and its fallback. Preserve playback-only use without a render world.
- [x] Verify the table above with focused tests. Check that disabled systems leave no missing mandatory resources in draw commands. Preserve the independent visibility probe, camera opt-outs, device recreation and the strict path requirement for benchmarks and CLI exports.

##### 7A.5c — Verify and migrate consumers

- [x] Build and test the plugin on its own with no feature arguments, then run workspace checks, formatting and both strict Clippy checks. Compare standalone compile cost and binary size with a matched pre-change build where practical. Record any unmeasured cost.
- [x] Repeat the [7A.4f checks](#7a4f--compare-and-decide) relevant to path selection. Exercise all four paths with headless Quick runs, assert active paths and submission counts, and check unavailable compute, missing indirect count support and pending kernels. Compare installed-grid images, F12 and Photographrwr against the existing controls. Preserve the known one-pixel vertex/compute distinction.
- [x] Update the README, plugin guide, examples, build commands and affected skills, including the target-cleaning examples. Keep historical benchmark reports readable. Tell standalone hosts to remove both feature names from their manifests and build commands and use `VoxelRenderPreferences` before adding the plugin.
- [x] Bump `bevy_voxel_anim` from `0.4.0` to `0.5.0` for the breaking Cargo change, update `Cargo.lock` and rerun locked checks before committing.

**Migration · Based on `fb7c5bc`.** The [plugin guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md#where-skinning-runs) covers the 0.5.0 migration. Remove both renderer feature names and any exhaustive match arm for `VoxelRenderIssue::NotCompiled`. Keep startup preferences. Auto and Low still select vertex/direct. GPU-built submission remains experimental and opt-in.

[Registration](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) now installs the requested systems and their fallback. The direct vertex pipeline is always available to a renderer. Compute adds posed variants. Only CPU indirect creates CPU draw groups. GPU indirect reads device support from the per-device audit and owns its mask, encoder and commands. The CPU-indirect visibility probe can inspect masks independently. Queueing and draw commands accept absent resources.

The first standalone test run caught a missing billboard shader in a host without a render world. The full plugin again embeds that shader before checking for a render world. Playback alone still needs no renderer.

**Verification · `fb7c5bc` plus 7A.5.** Ran `cargo fmt --all --check`, locked workspace check with all targets, `cargo test --workspace --locked` (340 passed), and both [strict Clippy commands](../../../README.md#rust-and-clippy-checks). The [benchmark parser checks](../../../scripts/benchmark/Test-Report.ps1) passed with legacy report handling intact. Local evidence lives under `target/voxel-rendering/fb7c5bc/7a5/`.

- Without feature arguments, `cargo test --locked -p bevy_voxel_anim` passed 62 unit, 14 integration and three documentation tests. Repeating with `-- --ignored --test-threads=1` passed 20 GPU tests including resource selection, camera masks and device replacement. The standalone playback example ran successfully.
- `cargo build --locked -p bevy_voxel_anim --example playback` produced a 23.55 MB debug executable before and after (512 bytes smaller after). This example uses playback alone. It cannot measure the size of a linked render host. Warm dependency builds took 12.52 s and 17.64 s. The latter waited on a build lock. Cold build cost and a reliable time delta remain unmeasured.
- Two installed-grid, three F12 and five Photographrwr GPU tests passed. Compared `render shot costume_panda -a running --time 0.35 -s 512x512` on Low, Medium and Medium with CPU indirect. All six PNGs matched byte for byte between release executables `FE2634E440E2` and `6C9C26A9F2D0` (SHA-256 prefixes).

**Headless Quick.** Built with `cargo build --release --locked --bin animatrwr`. Ran `benchmark --headless` on the full vanilla grid with `running` (266 models, 562,442 points), Vulkan, RTX 5070 Ti, driver 617.42, 800 × 600 and 4× MSAA. Each process confirmed 250 playing frames, 250 paused frames, 35 transition samples, 133,000 reference members and zero fallback or missing draws. These runs verified selection and submission counts only.

| Options | Active | Draw calls | Skinning dispatches | Reuses |
| --- | --- | ---: | ---: | ---: |
| Auto and `--graphics low` (one run each) | Vertex/direct | 133,000 | 0 | 0 |
| `--graphics medium` | Compute/direct | 133,000 | 250 | 250 |
| Medium with `--submission indirect` | Compute/CPU indirect | 500 | 250 | 250 |
| Medium with `--submission gpu-indirect` | Compute/GPU indirect | 500 | 250 | 250 |

**Fallback and image checks.** Repeated the [7A.4f diagnostic](#7a4f--compare-and-decide) in an isolated release build under `experiments/voxel-rendering/fb7c5bc/7a5-final/`. All 195 camera command lists matched CPU order, including empty views. Centre hashes agreed between CPU and GPU indirect for both visible unions. Disabling native indirect count or opting out on a camera gave compute/direct. Withholding the skinning kernel gave vertex/direct. Withholding command compaction gave vertex/direct on the counted camera while its direct control retained compute.

Simulating zero compute capacity selected vertex/direct with `ComputeLimits`. The first probe incorrectly expected GPU visibility results on that path. After requiring zero masks instead, both indirect requests matched the vertex controls. These were simulated limits on one adapter. No lower-spec device was tested.

All images matched the corresponding 7A.4f controls. Vertex and compute still differ at exactly one pixel on the partial grid at (500, 0), red 71 versus 84. Both full-grid frames match exactly. The numerical cause remains open.

**Review before 7C · Signed off.** Use the four runtime paths at `84f4e08` as the baseline for the visibility audit. Keep Auto and Low on vertex/direct and GPU-built submission opt-in.

### Stage 7C — Voxel visibility and surface opacity

**Question** — How many of the 562,442 full-grid voxels contribute to the final image? A character can be fully in view while its chest hides its back. [7A](#stage-7a--gpu-built-indirect-commands-and-counts) selects whole characters. This experiment measures visibility within those characters, including self-occlusion during animation. The diagnostic can run independently of indirect submission or compute skinning.

**Preferred behaviour** — Only the winning surface voxel determines opacity at each covered sample of a character. Resolve visibility before applying a fade. At 50% opacity a solid torso should look as translucent as a thin sleeve. Blending eight overlapping 50% voxels would instead produce 99.6% opacity. The same rule should let a character appear gradually from boots to hat.

#### 7C.1 — Measure which voxels contribute

Share the two-layer reference and outline-only samples with [Plan 33 · Screen-space outlines](plan_00033_screen_space_outlines.md). That investigation compares a single main layer with depth-aware internal contours and distance-field silhouettes. Keep the 7C.1 audit independent so it can also validate the existing renderer and future compute paths.

- [x] Add a diagnostic variant of the [indexed renderer](../../../crates/bevy_animated_pointclouds/src/render/mod.rs). Write an integer ID for each posed voxel and layer, reserving zero for the background. Distinguish instances sharing a model. Preserve the [billboard footprints and depth bias](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl), reverse-Z depth ties, draw order, clipping and MSAA. Read individual samples before resolve. Averaging IDs destroys ownership.
- [x] Scan the final IDs into separate main and outline bitsets. Count main only, outline only, both and neither. Measure coverage before depth rejection separately so off-screen and subpixel points with no covered samples do not inflate the fully occluded count. Cross-check a torso in isolation and behind another character.
- [x] Compare single view, full and partial grids at 800 × 600 and a larger viewport. Inspect near and distant poses, orbiting, playback and pause. Record how often winners change between frames. Report unique contributing voxels, submitted quads and draw calls separately.

**Review** — Estimate how much work could be avoided before expanding billboards. The diagnostic already draws the entire model. Its counts establish an opportunity, not a speedup. Decide whether to prototype 7C.2. The opacity experiment can proceed with a rasterised surface even if compute offers little benefit.

##### 7C.1 results · `8e735d7`

**The full grid is worth a compute visibility prototype.** At 800 × 600, 49,338 of 562,442 voxels won a sample (8.77%). At 1920 × 1080, 106,648 won (18.96%). Drawing both layers for only those points could skip at most **91.23% and 81.04%** of the original quads respectively. This assumes perfect current-frame visibility for free. We measured neither a frame-time saving nor a reduction in draw calls.

**Reference.** An isolated headless build replayed the viewer's ordered opaque voxel draws using vertex skinning and direct indexed submission on an RTX 5070 Ti, Vulkan 617.42, 4× MSAA. It reused the posed transforms, vertex shader, two instances per character, depth bias and clipping. One replay marked coverage without depth rejection. Another wrote `1 + (character_slot << 15 | local_point << 1 | layer)` to a multisampled `R32Uint` attachment with reverse-Z `GreaterEqual`. Zero denotes background. The probe checked its limits of 512 slots and 16,384 points per character. A compute scan recorded both layers separately. CPU scans of the four unresolved IDs per pixel agreed with the bitsets and every winning point covered a sample.

**Paused** · `game/vanilla`, `running` at clip time 0.35 s. The first three ownership columns are exclusive. Winners count their union once. Hidden means at least one layer covered a sample but neither won. No sample includes clipped and subpixel points. Characters rejected by view culling never enter the submitted total. Calls and quads describe one reference draw of the scene, excluding diagnostic replays.

| View | Calls | Submitted points | Submitted quads | Main only | Outline only | Both | Hidden | No sample | Winners | Winning quads |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 · Near | 1 | 2,009 | 4,018 | 390 | 29 | 357 | 1,233 | 0 | 776 | 1,133 |
| Far | 1 | 2,009 | 4,018 | 358 | 40 | 321 | 1,290 | 0 | 719 | 1,040 |
| Full | 266 | 562,442 | 1,124,884 | 42,729 | 5,829 | 780 | 480,998 | 32,106 | 49,338 | 50,118 |
| Partial | 172 | 364,367 | 728,734 | 61,101 | 3,309 | 22,652 | 246,774 | 30,531 | 87,062 | 109,714 |
| 1920 × 1080 · Near | 1 | 2,009 | 4,018 | 391 | 24 | 371 | 1,223 | 0 | 786 | 1,157 |
| Far | 1 | 2,009 | 4,018 | 368 | 24 | 359 | 1,258 | 0 | 751 | 1,110 |
| Full | 266 | 562,442 | 1,124,884 | 87,079 | 7,924 | 11,645 | 455,794 | 0 | 106,648 | 118,293 |
| Partial | 199 | 425,273 | 850,546 | 72,521 | 2,943 | 48,321 | 282,993 | 18,495 | 123,785 | 172,106 |

Both views target `(0, 27.5, 0)`. Near and far use `soldier_agent_female` at camera distances 82 and 215 along +Z. The full-grid camera offset is `(0.65, 0.8, 0.65) × 1933.75`. Partial uses 30% of that offset. The aspect ratio changes with resolution, so the partial grids contain different character counts.

**Motion.** Each cell gives playback / orbit means over 12 transitions each. Playback advanced at 30 Hz with clip speed 1.6 across the loop. Orbit held the resulting pose at 0.09 s and moved 1.5° per step through 18°. New winners are the share of current contributing voxels absent from the preceding frame. Sample changes count changed IDs, including layer and background transitions, over sample locations occupied in either frame.

| View | Winners / submitted | New winners | Sample changes |
| --- | ---: | ---: | ---: |
| 800 × 600 · Near | 36.29% / 37.87% | 8.64% / 2.68% | 87.51% / 29.18% |
| Far | 34.66% / 37.21% | 9.47% / 3.05% | 86.75% / 26.68% |
| Full | 9.03% / 9.72% | **56.47% / 54.95%** | 88.46% / 99.88% |
| Partial | 24.57% / 26.02% | 13.58% / 8.93% | 88.16% / 99.77% |
| 1920 × 1080 · Near | 36.78% / 38.32% | 8.57% / 2.40% | 87.51% / 29.18% |
| Far | 36.23% / 38.39% | 9.11% / 2.54% | 86.76% / 26.70% |
| Full | 19.72% / 21.14% | **24.17% / 19.60%** | 88.49% / 99.88% |
| Partial | 29.28% / 30.37% | 10.58% / 4.78% | 88.13% / 99.82% |

**Cross-checks and implications**

- All eight paused repeats matched byte for byte. Independent timestamps and fixed-step live playback agreed on the contributing set in 91 of 96 moving frames. The remaining five differed by at most four points. One more frame differed only by layer. Repeating the four affected runs with the player's accumulated `f32` clock matched every live layer bitset.
- At 800 × 600, placing a second agent in front reduced the rear agent's winners from 755 to 44, including 176 to two among the 656 torso points on sticks 5–9. At 1920 × 1080 the counts went from 777 to 48 and 180 to two. All 2,009 rear points still covered samples. At both sizes every overlapped sample matched the two isolated renders composed front first. At identical depth the later draw won all ties.
- In the paused full grids, 46,653 and 61,267 points respectively won exactly one sample across the image. Reading only sample lane zero would miss 36,311 and 64,867 winners. A main-only test also loses 5,829 and 7,924 outline-only points. Keep these samples for [Plan 33](plan_00033_screen_space_outlines.md).
- These are final opaque winners across characters. Fading the front character can expose a rear surface that this global winner set discarded. Revisit per-character ownership or separate compositing for 7C.3.

**Local evidence.** The [report](../../../target/voxel-rendering/8e735d7/7c1/index.html) and [208-frame CSV](../../../target/voxel-rendering/8e735d7/7c1/visibility.csv) are local. The [scratch workspace](../../../experiments/voxel-rendering/8e735d7/7c1) is ignored. From the repository root, build with `cargo build --locked --manifest-path experiments/voxel-rendering/8e735d7/7c1/Cargo.toml --target-dir target --bin probe7c`. Set `OUT7C` to a fresh directory per run and execute `target/debug/probe7c.exe full small`. Substitute `near`, `far`, `partial` or `controls` and `large` as needed. Set `LIVE=1` or `ACCUMULATE=1` separately for the clock checks. The scratch scripts `measure.py`, `samples.py` and `report.py` processed the run directories. Production rendering and Auto are unchanged.

**Recommendation for review** — Start 7C.2 with a current-frame ownership comparison against all four samples of both layers. A previous-frame mask alone would drop over half the small full grid's contributors during playback. Compare the cost of finding winners with the work saved before adopting compaction.

#### 7C.2 — Compare compute visibility paths

```mermaid
flowchart TD
    A[Posed centres] --> B[Project both footprints per view]
    B --> C[Resolve nearest depth and ID per sample]
    B --> H[Mark survivors across both layers per view]
    H --> D[Scan one character per workgroup]
    D --> I[Ordered local point indices]
    D --> J[Indexed indirect command]
    I --> E[Indirect indexed billboards]
    J --> E
    C --> F[Look up winning colours directly]
    F --> G[Composite colour and integrate scene depth]
```

- [x] **7C.2a · Coverage** — Reuse [7B.2](#7b2--skin-once-and-reuse-both-layers) posed centres. Project both billboard footprints in compute and compare each covered MSAA sample against 7C.1 before depth rejection.
- [x] **7C.2b · Ownership** — Check atomic support, reverse-Z precision, outline bias and deterministic ties. Compare winning IDs per sample, including overlap controls. Review any mismatches before timing or compaction.
- [ ] **7C.2c · Hybrid** — Use the [conservative mask](#7c2c1--test-conservative-visibility-before-compaction) to [compact points and generate commands](#7c2c2--compact-points-and-write-draw-arguments) in one dispatch. [Redraw on the GPU](#7c2c3--redraw-through-the-index-remap) and [check parity and cost](#7c2c4--verify-parity-and-measure-the-hybrid-path) before considering adoption.
- [ ] **Compute rasterisation** — Fetch colours from winning IDs and composite directly. Compare eliminating billboard geometry against the cost of competing writes, large close-up footprints, MSAA and integrating other scene geometry. See [Rendering Point Clouds with Compute Shaders](https://arxiv.org/abs/1908.02681).
- [ ] Compare both paths with 6C using matched opaque captures, total GPU time, frame median and p95, scratch memory and synchronization costs. Keep diagnostics outside timed samples. Use [Plan 25’s culling experiments](plan_00025_compute_rasterisation.md#stage-7--cull-and-cluster-points) to evaluate bone and cluster rejection. Keep [optional distance-based reduction](plan_00025_compute_rasterisation.md#7e--explore-distance-based-reduction) separate from full-detail comparisons.

##### 7C.2a–b results · `c6e1916`

**Review required.** Across 216 frames, 1,629 of 79,229,260 occupied sample positions changed owner (0.00206%). A strict winner mask would omit **167 contributing voxel occurrences** and add 163. The largest loss in one frame was seven points. The prototype is a close approximation. It cannot yet guarantee lossless culling.

**7C.2a · Coverage.** The isolated probe requested compute/direct and waited for dispatched or reused 7B.2 centres. It projected the main and biased outline corners with the character and view transforms, clipped to the viewport and evaluated two triangles on a 1/256-pixel grid with the top-left rule and four Vulkan sample locations. The comparison independently replayed 7C.1's vertex-skinned indexed draws. Each raster hit set a bit addressed by character, voxel, layer, pixel within the footprint and sample. Compute cleared predicted hits. Checks rejected address collisions and oversized footprints. The coverage data served only to measure disagreement.

- Across 1,734,022,464 raster hits before depth rejection, compute missed 5,449 main and 6,718 outline hits. It added 5,462 main and 6,630 outline hits.
- On the 800 × 600 full grid, a two-corner rectangle gave 45 owner differences. Four corners and triangle edge tests gave 35. Six projection and rounding variants failed to improve on 35. The exact cause of residual edge differences remains open.

**7C.2b · Ownership.** The first dispatch used 32-bit unsigned `atomicMax` on non-negative reverse-Z float bits. A second dispatch selected the largest draw, instance and point rank at the winning depth. Later draws therefore win equal depths independently of workgroup order. The two passes require no 64-bit atomics. Depth and rank together cost 32 bytes per pixel at 4× MSAA, about 15.4 MB or 66.4 MB at the tested sizes, excluding validation buffers.

The shader used one corner depth per triangle, including the outline bias. For identical winners, stored depths differed by at most five float steps. In **1,581** owner disagreements at least one winning layer failed the other path's coverage test. Of these, **157** switched between occupied and background. In the other **48**, both candidates covered the sample in both paths and depth ordering differed. Their winning depths were within three float steps. All eight overlap control frames agreed on ownership, including the exact tie and isolated front/rear composition.

| View | Occupied samples | Changed IDs | Coverage / order | Background changes | Lost / extra voxels |
| --- | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 · Near | 5,521,148 | 35 | 35 / 0 | 2 | 0 / 0 |
| Far | 721,329 | 0 | 0 / 0 | 0 | 0 / 0 |
| Full | 1,437,200 | 35 | 35 / 0 | 2 | 26 / 26 |
| Partial | 8,620,831 | 229 | 223 / 6 | 24 | 29 / 27 |
| Overlap controls | 449,702 | 0 | 0 / 0 | 0 | 0 / 0 |
| 1920 × 1080 · Near | 17,888,619 | 0 | 0 / 0 | 0 | 0 / 0 |
| Far | 2,337,536 | 22 | 22 / 0 | 2 | 0 / 0 |
| Full | 4,654,844 | 207 | 200 / 7 | 26 | 72 / 79 |
| Partial | 36,140,348 | 1,101 | 1,066 / 35 | 101 | 40 / 31 |
| Overlap controls | 1,457,703 | 0 | 0 / 0 | 0 | 0 / 0 |

Occupied counts the union of sample addresses in the two paths. Lost and extra count each voxel once per frame across both layers. In the paused 800 × 600 full grid both paths found 49,338 points, yet one was missing and another took its place. Compare identities even when totals agree.

**Verification.** Two runs on the RTX 5070 Ti, Vulkan 617.42, reproduced the same frame statistics. Each used the 208-frame 7C.1 matrix and eight controls. Matching character slots by entity accounted for allocation order changes between runs. All 264 saved reference bitsets, coverage files and sample images per run matched after remapping. The comparison covers the tested cameras and poses only. Other GPUs, arbitrary sample patterns and quads intersecting the near plane remain unverified. There were no timings or production changes.

The [visibility probe guide](../../../tools/voxel-visibility/README.md) supersedes the original scratch commands. It reproduces the [interactive report](../ref/7c2/index.html) and [per-frame CSV](../ref/7c2/comparison.csv) without a local copy of the old experiment.

**Recommendation before 7C.2c** — Test a conservative mask that retains uncertain edge and near-tied candidates alongside winners. Require zero missing reference voxels across these frames and measure the extra survivors. That could protect a second hardware draw. Direct compute colour would still need its own sample-level quality decision. Keep compaction and performance tests pending review.

##### 7C.2b.1 — Preserve the visibility research infrastructure

- [x] Gate the renderer diagnostics and headless example behind a non-default `visibility-probe` feature. Require explicit activation and share the production billboard projection.
- [x] Preserve the hardware reference, compute comparison, repeat checks and reporting workflow. Remove dependencies on ignored experiments and old readbacks.
- [x] Track the original comparison CSV and standalone report. Keep generated raw samples local.
- [x] Check ordinary builds and the feature-enabled probe. Repeat the 216-frame matrix and compare with the 7C.2a–b results. Stop before conservative visibility or compaction.

**Verification · based on `c6e1916`.** The [headless example](../../../tools/voxel-visibility/main.rs) explicitly inserts `VisibilityProbe` before the plugin. The [renderer diagnostics](../../../crates/bevy_voxel_anim/src/render/diagnostics) compile only with the feature. No live viewer control, dependency, default graphics setting or submission path changed.

```powershell
cargo build --locked --features visibility-probe --example voxel_visibility
python tools/voxel-visibility/compare.py --output target/voxel-rendering/c6e1916/preserved/final --check-reference
```

- Both 216-frame passes reproduced every counter in the [recorded CSV](../ref/7c2/comparison.csv). The original [standalone report](../ref/7c2/index.html) remains available even after local cleanup. On this installation, two passes produced about 2.2 GB of rebuildable data.
- An additional comparison against the original 7C.1 captures matched 264 hardware bitsets, coverage files and sample images after remapping slots. Entity numbers in the new grid shifted by one. We verified the entity mapping and point counts before comparing the corresponding samples. Routine checks regenerate both references alongside compute.
- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, both README Clippy commands and strict feature-enabled workspace Clippy passed. `cargo test --workspace --locked` passed 340 tests with 43 ignored. Feature checks passed both example tests and 63 plugin tests with 20 ignored. Both opt-in headless HUD tests passed with the feature off and on.
- Results remain specific to the tested hardware and scenes. Reproducing the baseline includes its known visibility differences. Review the proposed conservative mask before implementing 7C.2c.

##### 7C.2c.1 — Test conservative visibility before compaction

- [x] Keep the strict 7C.2a–b comparison and its original CSV unchanged. Compute extra candidates without consulting hardware winners or coverage.
- [x] Compare coverage margins and reverse-Z tolerances separately and together. Count each character-local point once across both layers. Distinguish exact depth ties from the strict draw-order winner.
- [x] Run the two-pass matrix. Require zero missing hardware winners on every frame, report extra survivors and check overlap, ties, paused repeats and motion. Review before 7C.2c.2.

**Results · based on `696edae`.** The [probe](../../../tools/voxel-visibility/README.md#compare-conservative-masks) tested 24 settings in the same two compute dispatches. For positive margins, a point can hide others only inside its inset footprint, but can survive anywhere inside its expanded footprint. The strict triangle tests still feed the original comparison. One bit per setting records whether either layer could contribute any sample. Only the later validation reads hardware results to judge those decisions.

| Margin | Depth allowance | Missing | Extra | Frames with loss |
| --- | ---: | ---: | ---: | ---: |
| Strict draw-order winner | — | 167 | 163 | 82 |
| Zero, keep all ties | 0 ULP | 164 | 1,756 | 81 |
| Zero | 1 ULP | 163 | 1,818 | 80 |
| Zero | 16 ULPs | 163 | 4,534 | 80 |
| 1/256 px | 0 ULP | 0 | 213,167 | 0 |
| **1/256 px** | **4 ULPs** | **0** | **213,550** | **0** |
| 2/256 px | 0 ULP | 0 | 427,133 | 0 |
| 4/256 px | 0 ULP | 0 | 865,920 | 0 |

Depth allowance measures representable float steps behind the nearest accepted reverse-Z depth. All 18 positive-margin settings kept all 10,166,492 hardware point occurrences. Depth tolerance alone left 163 missing even at 16 ULPs. These counts concern the union of points needed for a hardware redraw. The strict path still has 1,629 differing sample owners.

**Recommendation for review.** Carry **1/256 px and 4 ULPs** into 7C.2c.2. The lowest passing cost used zero tolerance at that margin. Four steps give some headroom around the observed 3 ULP ordering differences for just 383 more point occurrences over 216 frames. That gap compared compute and hardware depths, so it cannot guarantee a bound on competing compute depths. Doubling the margin roughly doubled the excess.

| View at the proposed setting | Submitted | Hardware winners | Retained | Share of submitted |
| --- | ---: | ---: | ---: | ---: |
| Full grid · 800 × 600 | 14,623,492 | 1,363,835 | 1,454,852 | 9.95% |
| Full grid · 1920 × 1080 | 14,623,492 | 2,971,391 | 3,048,795 | 20.85% |
| Partial grid · 800 × 600 | 9,513,554 | 2,396,426 | 2,422,876 | 25.47% |
| Partial grid · 1920 × 1080 | 11,255,634 | 3,351,196 | 3,368,138 | 29.92% |
| All scenes including single characters and controls | 50,249,216 | 10,166,492 | 10,380,042 | 20.66% |

- The proposed mask kept 2.10% more points than the hardware minimum across the suite. The worst ordinary frame was `full-small/play08` at 7.11% extra. Deliberate exact overlap kept both copies of every candidate, accounting for 1,557 extras across the two tied frames. The nearer character retained its isolated mask and the obscured character lost candidates without gaining any.
- The 16 paused, 96 playback, 96 orbit and eight control frames all had zero missing winners at the proposed setting. Both 216-frame runs on the RTX 5070 Ti (Vulkan 617.42) matched every original counter and every candidate word repeated by entity and point. The diagnostic uses three extra depth planes and a word per posed point to test all settings at once. A single-setting prototype can discard the other planes.
- Reproduce with the commands below. Local `masks.csv` and `mask-summary.csv` contain all settings. Formatting, default workspace check, strict feature-enabled workspace Clippy, five example tests and 63 plugin tests passed (20 ignored).

```powershell
cargo build --locked --features visibility-probe --example voxel_visibility
python tools/voxel-visibility/compare.py --output target/voxel-rendering/696edae/7c2c1/final --check-reference
```

**Review before 7C.2c.2** — Carry the proposed mask into the design below. Other devices, sample patterns and near-plane crossings remain unverified. No production change, redraw or timing measurement yet.

##### 7C.2c.2 — Compact points and write draw arguments

**Proposed experiment.** Give each character in a view one workgroup. Its final survivor count determines exactly how many indices to draw, so **write the indexed indirect command inside the compaction shader**. Test both outputs in the opt-in probe before connecting them to a render pass.

| Approach | How it works | Trade-off |
| --- | --- | --- |
| Workgroup-local exclusive scan · try first | Scan the visible counts of 128 words in shared memory. Each lane learns how many points precede its word. Carry the batch total forward for larger models. | One compaction dispatch, stable order and no coordination across characters. Small models leave lanes idle and one large model can occupy only one workgroup. |
| Hierarchical parallel scan · revisit for larger clouds | Split a model across workgroups. Scan chunks locally, scan their totals, then scatter using each chunk's global offset. Repeat the totals scan for very large inputs. | More parallelism within one model. Needs intermediate buffers, extra memory traffic and ordered dispatches, which can share a queue submission. A dense global output also needs character offsets. |

The vanilla grid averages about 2,114 points per character. A 128-lane group covers 4,096 points per batch at 32 bits per word. Start here and measure the distribution of batch counts and inactive lanes. Revisit the hierarchical approach if a few large clouds dominate or the general point cloud renderer needs it. Avoid assigning destinations with a per-point atomic append because execution order could change which voxel wins equal-depth samples.

**A · Build the per-view bitset**

- [x] Start with **1/256 px and 4 ULPs**. One ULP is a step between adjacent representable reverse-Z depths. Keep candidates up to four steps behind the nearest reliable occluder, including exact ties. Preserve the 24-setting diagnostic as an independent comparison.
- [x] Clear the destination before each fresh visibility evaluation. Atomically OR one bit per character-local point if any main or outline sample survives. Give each character a word-aligned range and mask unused tail bits. Keep separate views and instances of the same model independent.
- [x] Allocate a disjoint output range per character sized to its source point count. Reuse the posed-centre offsets as range starts where valid. The full vanilla grid needs about 2.25 MB per view for 562,442 `u32` indices, plus the bitset, commands and any alignment. Only the written prefix of each range is valid.

**B · Compact in source order**

- [x] Assign consecutive words to consecutive lanes. Use `countOneBits` on each word and an exclusive prefix sum in workgroup memory. Out-of-range lanes contribute zero and participate in every barrier.
- [x] Enumerate each word's set bits from low to high. Write the original model-local point index at `range_start + prior_batch_total + lane_prefix + rank_in_word`. Carry the batch total across 4,096-point boundaries. Preserve source order across words and batches.

For example, visibility bits `1 0 1 1 0 0 1 0` in point order produce local indices `[0, 2, 3, 6]`. The four survivors need 24 shared indices and two instances.

**C · Emit the command in the same dispatch**

- [x] Give each workgroup a fixed command destination in the view's original binding run and draw order. Once the final count is available, one lane writes the complete 20-byte [indexed command](../../../crates/bevy_animated_pointclouds/src/voxel_commands.wesl). Use a buffer with storage and indirect usage. No separate dispatch or CPU readback is needed to turn this count into arguments.

| Field | Value | Reason |
| --- | --- | --- |
| `index_count` | `6 × survivors` | Two triangles per retained point. Write zero for an empty character to invalidate any previous draw. |
| `instance_count` | `2` | Main and outline use the same compacted list. |
| `first_index` / `base_vertex` | `0` / `0` | Read the shared index buffer from the beginning and preserve corner decoding. |
| `first_instance` | `character_slot × 2` | Preserve the [character and layer lookup](../../../crates/bevy_animated_pointclouds/src/render/instances.rs). |

The survivor count sizes **one draw**. E6's [command compaction](../../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs) also determines **how many draws** a binding run submits. Use fixed run lengths initially, including zero-index commands. If empty commands prove costly, evaluate a separate stable E6 pass over completed commands. Never rely on workgroup completion order or a workgroup barrier to synchronise an entire run.

**D · Validate before drawing**

- [x] Compare every compacted prefix and command against a CPU scan of the corresponding 7C.2c.1 candidate bits. Verify sorted unique indices, exact counts, capacity, draw order and unchanged neighbouring ranges. Use readback for diagnostics only.
- [x] Cover empty, full, sparse and alternating masks, partial words, 31/32/33 and 4,095/4,096/4,097 points, and the 16,384-point probe limit. Include sparse character slots, multiple views, repeated models and a non-empty to empty transition.
- [x] Repeat the 216-frame matrix twice. Require identical point identities and commands after accounting for slot allocation, with zero hardware winners lost. Record scratch memory and batch counts.

**Results · based on `238d073`.** The [projection shader](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/project.wgsl) directly tests 1/256 px and 4 ULPs alongside the original sweep, sharing the inset depth plane. The [compaction shader](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/compact.wgsl) writes the remap and fixed indexed commands in one dispatch. Each workgroup scans 128 word populations in 512 bytes of shared memory, subtracts the current population to obtain an exclusive offset and carries the total into the next batch. Lane zero emits the command even for an empty result.

**Verification.** Two 216-frame runs on the RTX 5070 Ti (Vulkan 617.42, 4× MSAA) each checked **23,705 commands and 10,380,042 remapped indices** against the CPU scan of candidate bit 9. Every one of the 10,166,492 hardware winners survived. Every command field, per-character prefix, padding bit and reserved range passed the [readback checks](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/compaction.rs). Commands repeated in draw order after mapping slots to entities. All strict counters matched the recorded CSV. The first run's 216 candidate files and 216 mask tables also matched the local 7C.2c.1 evidence byte for byte.

| View per run | Commands | Empty | Scan batches | Characters needing a second batch |
| --- | ---: | ---: | ---: | ---: |
| Full grids, both sizes | 13,832 | 0 | 13,988 | 156 |
| Partial grids, both sizes | 9,757 | 242 | 9,908 | 151 |
| Single characters and overlap controls | 116 | 0 | 116 | 0 |
| **All frames** | **23,705** | **242** | **24,012** | **307** |

The full grid needed **2.33 MB per view** for the 70,836-byte bitset, 2,249,768-byte remap and 5,320-byte command buffer. This excludes the shared job table (5,320 bytes), depth planes, existing assets and audit readbacks. Of 266 characters, 263 fit one batch and three required two. Across all scenes, 48.54% of lane slots had no input word. This measures padding, not GPU utilisation.

The [synthetic GPU test](../../../crates/bevy_voxel_anim/src/render/diagnostics/compaction/tests.rs) dispatched two independent views with complementary masks, sparse slots, guard words, set padding bits and reused outputs. All word and batch boundaries passed. The live probe still captures one view at a time. Formatting, default workspace check, both standard Clippy checks and strict feature Clippy passed. Workspace tests passed 340 with 43 ignored. The opt-in run passed five example tests and 63 plugin tests with 21 ignored, including the GPU test run separately below.

```powershell
cargo test --locked -p bevy_voxel_anim --features visibility-probe --lib compact_points_and_commands -- --ignored
cargo build --locked --features visibility-probe --example voxel_visibility
python tools/voxel-visibility/compare.py --output target/voxel-rendering/238d073/7c2c2/matrix --check-reference
```

The [probe guide](../../../tools/voxel-visibility/README.md#verify-compaction-and-draw-arguments) explains the local `compaction.csv`. Keep fixed slots and 128 lanes for the first redraw. Only partial grids had empty commands. Consider timing 64 lanes against 128 in 7C.2c.4 before adding a hierarchical scan or a separate pass to remove empty commands. No indirect draw consumed these buffers yet, so image parity and frame-time savings remain open.

**Review before 7C.2c.3** — Inspect compacted indices and GPU-written commands together. Keep the production renderer unchanged.

##### 7C.2c.3 — Redraw through the index remap

- [x] Order the indirect draw after compaction on the GPU. Preserve binding runs, shared index width, main and outline order, and existing fallbacks. Keep CPU readback out of the draw path.
- [x] In the [billboard shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl), preserve the low two corner bits. Use the compacted ordinal to fetch the original local point index for **both** pooled point data and posed centres, and for diagnostic owner IDs.

**7C.2c.3 results · based on `23b3d25`.** The [opt-in redraw](../../../tools/voxel-visibility/README.md#test-the-indirect-redraw) records compaction, indirect drawing and sample comparison before any readback. Both private hardware draws read the same compute-skinned centres. The control submits all points directly. The candidate uses the remap and fixed GPU command slots, including zero-index commands. This isolates compaction from the older vertex-versus-compute comparison.

```powershell
cargo build --locked --features visibility-probe --example voxel_visibility
python tools/voxel-visibility/compare.py --output target/voxel-rendering/23b3d25/7c2c3/final --redraw --check-reference
```

On the RTX 5070 Ti (Vulkan, driver 617.42, native multi-draw), both 216-frame passes matched the recorded reference. Each pass compared **1,103,155,200 sample positions** at 4× MSAA, including 79,229,175 occupied samples. **Zero owner, depth-bit or colour differences** between posed draws. The 23,705 commands included 242 empty slots. All ten cases used one binding run per frame. A unit test covered offsets across binding changes, index widths and empty slots. The original direct-only overlap probe also reproduced all 32 files byte for byte.

The redraw kept **10,380,042 of 50,249,216** point occurrences (79.34% fewer). The probe still draws the full control and collects diagnostics, so this percentage describes the candidate's geometry only.

Formatting, workspace check, both standard Clippy checks and strict probe Clippy passed. `cargo test --workspace --locked --jobs 1` passed 340 tests with 43 ignored. With the probe enabled, 64 plugin tests and five example tests passed. The synthetic GPU compaction test, three F12 checks and five Photographrwr checks passed separately.

The first repeat stopped on a memory allocation failure while a concurrent Rust build exhausted the Windows paging file. Run the matrix and workspace tests separately on this machine. The clean rerun used the same checks and thresholds.

**Review before 7C.2c.4** — Approved resolved image checks and empty views first. Keep Auto and the production draw paths unchanged.

##### 7C.2c.4 — Verify parity and measure the hybrid path

**A · Resolved image parity**

- [x] Compare hardware-resolved RGBA pixels alongside sample owners, depth and colour against the same unfiltered posed draws.
- [x] Check empty views between populated frames on reused targets and verify recovery.
- [x] Repeat the matrix at both resolutions, including exact ties, outline-only winners, motion and camera changes.

**7C.2c.4A results · based on `f488330`.** The [probe](../../../tools/voxel-visibility/README.md#test-the-indirect-redraw) kept both sets of 4× MSAA attachments and added one hardware resolve per draw to `Rgba8UnormSrgb`. A compute pass loaded both resolved textures without filtering and compared all four channels, including the background. The two draws used the same posed centres. Auto and the production renderer remain unchanged.

| Resolution | Frames per pass | Pixels compared | Non-clear control pixels | Outline-only point occurrences | Unequal pixels |
| --- | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 | 110 | 52,800,000 | 4,603,046 | 239,465 | 0 |
| 1920 × 1080 | 110 | 228,096,000 | 16,565,937 | 288,249 | 0 |
| **Total** | **220** | **280,896,000** | **21,168,983** | **527,714** | **0** |

Both passes on the RTX 5070 Ti (Vulkan, 617.42) also had zero differences in sample owner IDs, depth bits and colours between the two posed draws. The original 216 frames matched the recorded counters, including overlap, exact depth ties, playback and camera orbits. The outline column counts points that won only outline samples in the original hardware reference.

At each size two extra frames followed the foreground control. Moving both characters outside the frustum left zero billboard draws. Both reused targets cleared to transparent black. Restoring the foreground reproduced its original sample IDs byte for byte and the same redraw counters (31,425 and 100,867 non-clear pixels respectively). The reporter rejected injected counters for a one-pixel difference, a stale pixel, a spurious empty-view draw and a missing foreground.

```powershell
cargo build --locked --features visibility-probe --example voxel_visibility
python tools/voxel-visibility/compare.py --output target/voxel-rendering/f488330/7c2c4a/final --redraw --check-reference
```

After sharing the buffer allocation helper, the final build reproduced `redraw.csv`, `comparison.csv` and `compaction.csv` from the initial `matrix` run byte for byte.

Formatting, workspace check, both standard Clippy checks and strict probe Clippy passed. Workspace tests passed 340 with 43 ignored. The probe passed 64 plugin tests and five example tests. The synthetic GPU compaction test, three F12 tests and five Photographrwr tests also passed separately.

**Review before B** — This verifies the private hardware resolve on one adapter before viewer post-processing and UI. The diagnostic path deliberately performs extra draws and readbacks. Keep timing separate.

**B · Benchmark integration**

- [x] Keep the normal compute-indirect benchmark as the unfiltered control. Gate the candidate behind `visibility-probe` and an explicit benchmark switch.
- [x] Run the chosen 1/256 px, 4 ULP mask and 128-lane compaction without diagnostic passes or readbacks. Reuse storage and submit both layers into the ordinary opaque phase.
- [x] Verify the benchmark kernel against the probe, reject silent fallback and smoke-test both routes before timing.

**7C.2c.4B results · based on `59f9fb9`.** Use [the same-binary comparison](../../../tools/voxel-visibility/README.md#benchmark-the-compacted-draw) with `-BaselinePath compute-indirect -CandidatePath compact-indirect`. Both use the CPU-counted runs in the normal opaque phase. The candidate replaces the CPU argument upload with one reverse-Z depth plane, a per-character mask, stable compaction and GPU-written counts. It keeps the shared index prefix, posed centres and both instances. No comparison targets, reference passes, command readbacks or explicit GPU waits run in the benchmark.

The [benchmark shader](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/visible.wgsl) uses the inset footprint for occluders and the expanded footprint for possible contributors. Depth and visibility run every frame, even when paused skinning reuses its centres. At 800 × 600 the full grid requires about **10.01 MB** for the depth plane (7.68 MB), bitsets, remap, jobs and commands. This calculates the live payload from the reference counts. Retained capacity, camera uniforms, bindings and driver allocations are separate.

**Correctness.** With `--redraw`, the probe clears the chosen depth plane and bitsets after the 24-setting sweep and regenerates them with the benchmark shader. The independent masks validated all 10,380,042 compacted indices and 23,705 commands per pass. Both 220-frame passes had zero unequal resolved pixels. Separately, the [opaque phase test](../../../tests/voxel_submission.rs) compared actual 800 × 600 captures at three fixed camera positions, including one partial grid. Every paired image matched byte for byte.

**Quick smoke checks.** Debug build, headless, default vanilla roster, `running`, local transport 150–175°, 800 × 600, 4× MSAA, Vulkan, RTX 5070 Ti driver 617.42. Each row covered 250 playing and 250 paused frames, 35 transition frames with no missing submissions or fallback, 500 measured multi-draw calls, 250 skinning dispatches and 250 reuses.

| Grid | Unfiltered members | Candidate members | Verified compacted members |
| --- | ---: | ---: | ---: |
| Full | 133,000 | 133,000 | 133,000 |
| Partial | 86,295 | 86,352 | 86,352 |

Members count submitted character commands, including empty entries. Animated bounds and real-time sampling can change partial-grid membership. The 57-member difference was between independent runs. Use the full grid for the primary timing comparison. The report parser accepted both pairs and rejected synthetic missing, incomplete and unexpected compaction reports.

```powershell
cargo build --locked --features visibility-probe --bin animatrwr --example voxel_visibility
$exe = './target/debug/animatrwr.exe'
foreach ($grid in 'full', 'partial') {
    & $exe benchmark --headless --graphics medium --submission indirect --grid $grid
    & $exe benchmark --headless --graphics medium --submission indirect --grid $grid --compact-voxels
}
python tools/voxel-visibility/compare.py --output target/voxel-rendering/59f9fb9/7c2c4b/matrix --redraw --check-reference
cargo test --locked --features visibility-probe --test voxel_submission compacted_grid -- --ignored --test-threads=1
.\scripts\benchmark\Test-Report.ps1
```

**Automated checks.** Formatting, the workspace check, both standard Clippy checks and strict Clippy with `visibility-probe` passed. The default workspace suite passed 341 tests with 43 ignored. The feature build passed 65 plugin tests, five probe example tests, 26 CLI tests and three benchmark audit tests. Separate runs passed the synthetic GPU compaction and opaque grid tests, three F12 tests and five Photographrwr tests. Repeating the matrix on the final build reproduced `comparison.csv`, `compaction.csv` and `redraw.csv` byte for byte.

**Review before C** — The candidate is experimental and assumes one LAB BENCH camera, one posed pipeline and standard Vulkan 4× sample positions. The 512-job probe limit still applies. The ordinary viewer, captures and Auto keep their existing paths. Debug smoke checks establish submission coverage only. No performance conclusion yet.

**C · Performance**

- [x] Run matched Standard release comparisons with the same skinning and submission settings. Record frame medians, p95 and A/A variation.
- [x] Cross-check full-grid frame times in a separate windowed Standard series.
- [x] Measure visibility, compaction including argument writes, the opaque redraw and the overall GPU span in separate diagnostic runs.
- [x] Check empty commands, retained points and scratch memory separately. Compare the GPU costs with the frame results before deciding what to keep.

**7C.2c.4C results · based on `0e4c2f1`.** One release executable (SHA-256 prefix `46CDD6DB4204`) ran both paths. A used `compute-indirect` with the entire point list. B used `compact-indirect` with the same compute skinning and CPU-counted multi-draw runs. Both retained main and outline instances. GPU diagnostics and readbacks were disabled throughout the frame comparisons.

Vulkan, RTX 5070 Ti, driver 617.42, 800 × 600 at scale 1, 4× MSAA, en-GB, `game/vanilla` and its local `running` clip, local transport 150–175°, sticks off. The full grid contained 266 characters and 562,442 points. Each Standard series ran four A/A pairs and four A/B pairs in alternating order, with fresh processes, 120 warmup and 500 measured frames per playback state and ten grid cycles.

**Frame intervals.** A and B are the medians of the four A/B runs per side in ms. Each change is the median of the paired B − A differences, so it can differ from subtracting the columns. Noise is the largest absolute change in the matching A/A pairs. Positive changes are slower. The last column counts pairs where B was faster.

| Target and grid | State | Metric | A (ms) | B (ms) | Change (µs) | Change (%) | Noise (µs) | Faster |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Image full | Playing | Median | 1.3725 | 1.3810 | +13.5 | +0.99 | 112 | 1/4 |
| Image full | Playing | p95 | 1.8215 | 1.8425 | +2 | +0.13 | 139 | 2/4 |
| Image full | Paused | Median | 1.2880 | 1.3000 | +29 | +2.31 | 57 | 1/4 |
| Image full | Paused | p95 | 1.6850 | 1.7315 | +56 | +3.41 | 197 | 1/4 |
| Image partial | Playing | Median | 1.3385 | 1.3845 | +46 | +3.44 | 121 | 1/4 |
| Image partial | Playing | p95 | 1.7655 | 1.8590 | +66 | +3.71 | 179 | 1/4 |
| Image partial | Paused | Median | 1.2505 | 1.3115 | +60 | +4.90 | 72 | 0/4 |
| Image partial | Paused | p95 | 1.6765 | 1.7800 | +83.5 | +4.82 | 96 | 1/4 |
| Window full | Playing | Median | 1.6375 | 1.6785 | +20.5 | +1.25 | 23 | 1/4 |
| Window full | Playing | p95 | 2.1905 | 2.2415 | +63.5 | +2.92 | 36 | 1/4 |
| Window full | Paused | Median | 1.5150 | 1.5705 | +53 | +3.50 | 23 | 0/4 |
| Window full | Paused | p95 | 2.0495 | 2.1325 | +72 | +3.50 | 85 | 0/4 |

All 32 headless runs verified native compute-indirect submission with zero missing draws or fallbacks. Each measured 1,000 multi-draw calls, 500 skinning dispatches and 500 reuses. B covered every submitted member. Full-grid runs each counted 266,000 members. Partial-grid runs ranged from 172,658 to 172,691 as real-time sampling and animated bounds varied. All headless playing and paused changes fell within the matching noise bands. Treat partial grids and headless p95 as exploratory.

The 16 full-grid windowed processes used the same binary and workload with `AutoNoVsync`. All passed the same submission checks. The playing median stayed within noise. Playing p95 exceeded noise but changed direction once. The **paused median rose 53 µs** against 23 µs noise, slower in all four pairs (+16, +31, +75 and +114 µs). Paused p95 stayed within noise.

Warm grid entry also slowed in all 12 A/B pairs. Median paired changes for the five-frame entry were +0.547 ms (0.293 ms noise) on the headless full grid, +0.514 ms (0.382 ms) on the headless partial grid and **+0.578 ms** (0.358 ms) windowed. Windowed cold entry and exit remained within noise. Headless transitions are exploratory.

**GPU breakdown.** Separate headless Quick runs used a local release probe (`E9BB88E236B7`) with Bevy timestamps and pipeline statistics. Four pairs per grid alternated AB and BA. A copied frame ID matched asynchronous results to 248–250 of 250 source frames per state per run. Values are medians of run medians in µs. The GPU span starts before skinning, or before the render graph's camera work when reusing centres, and ends after the cameras before query resolution. It includes gaps between submissions. The opaque column covers the whole opaque pass. Visibility includes the clear, depth and mask dispatches. The last column uses paired differences.

| Grid | State | Skin A → B | Depth B | Mask B | Visibility total B | Compact + arguments B | Opaque A → B | GPU span A → B | Paired change |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Full | Playing | 18.1 → 17.2 | 81.9 | 74.5 | 170.1 | 7.6 | 422.7 → 27.4 | 904.5 → 738.8 | −167.4 µs (−18.5%) |
| Full | Paused | Reused | 81.9 | 74.8 | 170.2 | 7.4 | 415.7 → 30.2 | 562.4 → 357.4 | −204.9 µs (−36.4%) |
| Partial | Playing | 16.4 → 15.7 | 197.0 | 118.9 | 329.7 | 9.5 | 243.2 → 55.9 | 713.1 → 911.0 | +200.3 µs (+28.1%) |
| Partial | Paused | Reused | 203.0 | 119.9 | 336.5 | 9.5 | 248.2 → 58.9 | 395.0 → 555.1 | +160.3 µs (+40.6%) |

The GPU span fell in all four full-grid pairs and rose in all four partial-grid pairs in both states. In the closer view, visibility alone cost more than drawing all submitted voxels. The two views change both projected footprint and character count. These measurements do not isolate either factor or explain the extra windowed frame time. GPU spans and application frame intervals come from different runs and cannot be added or subtracted to infer CPU cost.

**Command readback.** Two additional Quick processes copied the candidate commands outside all timing runs. Each row totals 250 frames. Retention counts original point indices once, even though the draw uses two layers. Empty commands still occupy slots. For the 499 frames per grid with matching hardware counters, vertex invocations equalled eight times the retained point count in every frame.

| Grid | State | Input points | Retained | Retained (%) | Empty / submitted commands | Peak scratch |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Full | Playing | 140,610,500 | 13,401,503 | 9.53 | 0 / 66,500 | 10.01 MB |
| Full | Paused | 140,610,500 | 14,699,750 | 10.45 | 0 / 66,500 | 10.01 MB |
| Partial | Playing | 91,174,164 | 22,518,071 | 24.70 | 1,147 / 43,065 | 9.20 MB |
| Partial | Paused | 91,482,250 | 24,423,000 | 26.70 | 750 / 43,250 | 9.20 MB |

Peak scratch sums the actual retained depth and mask buffer, job table, remap and GPU command buffer (10,011,244 B full, 9,196,696 B partial). It excludes existing renderer buffers, temporary uniforms, diagnostics and driver overhead. The net VRAM change remains unmeasured.

**Reproduction.** Local reports are under `target/voxel-rendering/0e4c2f1/7c2c4c/{full,partial,window,diagnostics}`. Use a fresh directory. The ignored workspace under `experiments/voxel-rendering/0e4c2f1/7c2c4c/` holds `prepare.py`, the instrumented sources and `run.py`. The probe places the ending timestamp before Bevy resolves the queries. It reads commands only in separate count runs.

```powershell
cargo build --release --locked --features visibility-probe --bin animatrwr --jobs 7
if ($LASTEXITCODE) { throw 'Release build failed' }
$out = "target/voxel-rendering/0e4c2f1/7c2c4c-$(Get-Date -Format yyyyMMdd-HHmmss)"
$pair = @{
    Baseline = './target/release/animatrwr.exe'
    BaselinePath = 'compute-indirect'
    CandidatePath = 'compact-indirect'
    BaselineRevision = '0e4c2f1'
    BaselineBuild = 'cargo build --release --locked --features visibility-probe --bin animatrwr --jobs 7'
    Pairs = 4
    Preset = 'standard'
}
.\scripts\Compare-LabBench.ps1 @pair -Grid full -Output "$out/full"
.\scripts\Compare-LabBench.ps1 @pair -Grid partial -Output "$out/partial"
# Run separately with an idle desktop.
.\scripts\Compare-LabBench.ps1 @pair -Grid full -Windowed -Output "$out/window"
```

**Review before 7C.3** — Recommend keeping compaction experimental. The distant grid saves GPU work without a measurable frame-time win. The closer grid loses GPU time and windowed pause and warm entry regressed. Keep Auto unchanged. If revisiting this path, first profile CPU preparation and submission, then test reuse of the mask and commands for completely unchanged views. Check camera, pose, geometry, character rows, viewport and draw order before reusing results. Compaction itself cost under 10 µs in these medians. Fusing it with the mask may also reduce memory traffic but would leave the expensive depth projection in place. Defer fusion pending review. Surface opacity can proceed independently.

#### 7C.3 — Fade the winning surface

The [5.1 audit](#51--audit-voxel-data) found one non-opaque voxel across 822 installed models, in the excluded `soldier_invisible`. The installed vanilla `materials/soldier_skin.cg` sets `outColor.a = 1.0` in the active `soldier_skin_vp`. Its alpha flag for outlines is in a commented alternative. Treat surface opacity as an animatrwr effect. The current opaque pipeline already carries RGBA but does not blend it with the scene.

- [x] Prototype one character against a known background. Resolve its surface with normal depth testing in an isolated target, then composite the winning colour once per sample using its authored alpha times an effect mask. At zero opacity reveal the scene behind the character. Keep deeper voxels of that character hidden, including the back of a fading torso. Keep the fade out of the opaque scene depth buffer.
- [x] **Paint from boots to hat** — Move a horizontal boundary upwards through posed character-local Y. Fully reveal voxels below the soft transition band, fade across it and hide those above it. Use stable height limits across the clip. Reverse progress to fade out. Compare a bind-space mask if the paint should stay attached to moving limbs. Drive the mask from time without rewriting pooled points.
- [x] Fade outlines with the owning voxel, including outline-only samples. Inspect hands crossing the torso, hat brims and boots for black remnants. Verify 0%, 50% and 100% on thin and thick regions, then animate the sweep. Apply opacity before MSAA resolve with premultiplied colour and verify [straight-alpha PNG export](../../../src/plugins/photographrwr/output.rs) over light and dark backgrounds.
- [x] Test an opaque foreground obstacle and a second character behind the fading one. A single scene-wide winning ID loses the background needed for blending. Review per-character layers or ordered composition before supporting overlapping translucent characters. Keep the opaque fast path unchanged.

**Review** — Decide separately whether visibility reduces rendering cost and whether the surface effect looks right. Require the fully visible opaque reference to match, the invisible endpoint to leave the background intact and intermediate opacity to be independent of voxel thickness. Review captures before choosing production controls or a public API.

##### 7C.3 results · based on `93aaea3`

**[Open the local comparison](../../../target/voxel-rendering/93aaea3/7c3/review.html)** in a browser. Pause and scrub frames 10, 30 and 41 to inspect boots, moving hands and hat. Compare [posed height](../../../target/voxel-rendering/93aaea3/7c3/paint.webp), [bind height](../../../target/voxel-rendering/93aaea3/7c3/bind.webp), [uniform fade](../../../target/voxel-rendering/93aaea3/7c3/uniform.webp) and [scene depth](../../../target/voxel-rendering/93aaea3/7c3/scene.webp). Each preview uses 120 PNGs at 30 FPS. The loop lasts 3.999 s after WebP rounding and identical-frame merging.

**Prototype.** The [local experiment](../../../experiments/voxel-rendering/93aaea3/7c3) uses the existing two-instance hardware billboard draw. The fading cowboy and the opaque agent each have private 4× MSAA owner and reverse-Z depth attachments. A fullscreen fragment shader reads matching samples, compares depths and fetches the winning point from the pool. It applies `point alpha × effect mask` once, including on outline-only samples, with the outline colour's alpha as an additional multiplier. It composites premultiplied linear colour before hardware resolve. A transparent front voxel exposes the scene behind the character. Its own back surface never enters the blend. The effect writes no opaque scene depth.

The sweep moves a six-unit soft band from −10 to 68 and back at fixed heights across the clip. Posed local Y draws a level boundary through the current pose. Bind Y keeps paint attached to the limbs as they swing. A per-frame uniform controls progress without rewriting points. A teal rectangle with explicit foreground depth checks obstruction. The second character also moves from a rear fixture to an intersecting fixture for a separate depth check.

**Evidence.** RTX 5070 Ti, Vulkan 617.42. `game/vanilla` models and local animation library, `soldier_cowboy_pink` (1,923 points) running in front of `soldier_agent_female` (2,009 points). Front camera, 512 × 512, vertical FOV 38°, target `0,29,0`, distance 108. The [static reference](../../../target/voxel-rendering/93aaea3/7c3/original.png) is an unmodified Photographrwr export at time zero. The experiment uses the same straight-alpha PNG encoder.

| Check | Result |
| --- | --- |
| 100% | Cowboy matched the original Photographrwr PNG byte for byte. All 12 moving poses matched ordinary opaque draws, both alone and with a second character. The intersecting pair matched too. |
| 0% | All 12 moving poses were transparent black. Both scene fixtures matched the unmodified background including the foreground bar. |
| 50% | All 31,051 fully covered pixels at time zero had alpha 127, including 1,773 black pixels. Half opacity tracked half the original coverage within one byte across all 12 poses. No solid black remnants around the brim, boots or hands. |
| Authored alpha | Separate in-memory fixtures set source alpha to 192 or zero. The former produced 192 at full opacity and 96 at half opacity on fully covered pixels. Zero also removed outlines. Installed assets stayed unchanged. |
| Compositing | Recombining the half-opacity straight-alpha PNG in linear light over black and white differed from GPU output by at most one channel value out of 255. The half-opacity scene matched the linear midpoint of its two endpoints to the same tolerance. |
| Repeatability | All 360 PNGs for posed, uniform and scene sweeps repeated byte for byte. Four PNG output tests, workspace formatting and the isolated build check passed. No GPU validation errors. |

**Local rerun.** From the repository root, with the ignored experiment still present, use a fresh directory. The output also contains raw controls. Use `SHORT73=1` for stills, `ALPHA73=192` or `0` for the input-alpha fixtures, and `CROSS73=1` for the crossing agent.

```powershell
$x = 'experiments/voxel-rendering/93aaea3/7c3'
$out = "target/voxel-rendering/93aaea3/7c3-$(Get-Date -Format yyyyMMdd-HHmmss)"
cargo build --locked --manifest-path "$x/Cargo.toml" --target-dir target --features visibility-probe --example surface73 --jobs 5
if ($LASTEXITCODE) { throw 'Prototype build failed' }
& ./target/debug/examples/surface73.exe "$out"
if ($LASTEXITCODE) { throw 'Surface capture failed' }
& ./target/release/animatrwr.exe render shot soldier_cowboy_pink -a running -t 0 --target '0,29,0' --distance 108 --fov 38 --size 512x512 -o "$out/original.png"
foreach ($name in 'paint','bind','uniform','scene') {
    & ./scripts/Convert-Sequence.ps1 -InputDir "$out/$name" -Output "$out/$name.webp" -Fps 30 -Loop 0
}
```

**Initial visual review.** The user reported that the results look good so far. Posed height remains the recommended reveal. Keep the opaque fast path unchanged and decide whether to retain a runnable probe before defining production controls.

**Remaining questions.** The prototype uses one fading actor, one opaque actor on the same point page and an analytic blocker. It does not integrate arbitrary Bevy scene depth, measure runtime cost or order two translucent actors. For intersecting translucent characters, compare independent winners sorted per sample with the cheaper whole-character ordering for separated actors. A shared nearest ID discards the rear layer.

**Follow-up fade studies · working tree at `21d5f3e`.** The local prototype compared 2×, 2.5×, 3× and 5× character-height bands against the original six-unit sweep and uniform opacity. At 30 FPS, when the first boot pixel reached full opacity, the maximum alpha in the hat region was approximately 66%, 73%, 78% and 91% respectively. These are observations from the running cowboy, not general thresholds.

The [latest local preview](../../../renders/boots-to-hat-3x-eased-5s.webp) keeps the posed Y range fixed at 0–55 through the stride. The 165-unit band starts with its leading edge at −6 and finishes with its trailing edge at 61. The plane accelerates and decelerates for 250 ms at either end of each five-second sweep, with a fully opaque hold of 800 ms. The run cycle continues at normal speed. The 324 input frames produced a 10.8 s loop with transparent endpoints. Use `EASE5S73=1` with the local `surface73` example to reproduce it. The earlier [two-second comparison](../../../renders/boots-to-hat-3x-slow-compare.webp) isolates linear and eased motion at the same width. Keep these as review presets pending a decision on defaults.

#### 7C.4 — Try High in the viewer

**Question** — Can we navigate the grid and inspect individual characters with the same image as unfiltered compute/indirect? [7C.2c.4C](#7c2c4--verify-parity-and-measure-the-hybrid-path) retained 9.53% of submitted points during full-grid playback. GPU time fell 18.5% there but rose 28.1% closer in. Playing frame times did not reliably improve. Windowed pause and warm entry regressed. Start with explicit selection so we can investigate those differences.

- [x] **Selection.** Follow [Plan 27’s High profile](../plan_00027_point_cloud_render_strategies.md#opt-in-high). Start with `cargo dev --features visibility-probe -- view --graphics high` in a probe build. Reuse the [benchmark implementation](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs). The CPU determines character runs and command slots. Compute skins, tests visibility and writes the remap and each command’s index count. Hardware still draws main and outline instances. Defer combining this with 7A’s GPU-counted character list.
- [x] **Eligibility and fallback.** Check the adapter, indirect support, projection, viewport, 4× MSAA sample pattern, pipeline readiness and buffer limits before dispatch. Start with the verified Vulkan configuration. Replace assumptions that can panic or skip draws with a complete unfiltered path for unsupported interactive views. Conservatively retain uncertain near-plane cases or bypass the view. Keep strict benchmarks explicit about failures.
- [x] **View ownership.** Scope scratch, remaps and commands to the live camera. Handle resize, fullscreen, minimisation, empty views, model and package changes and repeated grid entry/exit. Use checked sizing before allocating the depth plane (16 bytes per pixel at 4× MSAA) plus masks and commands. Verify resources are released or safely reused. Keep F12 on its existing direct capture path even with a second camera active. Leave Photographrwr unchanged.
- [x] **Parity.** Compare against unfiltered Medium indirect at matched poses and camera positions. Include close zoom, near-plane crossings, oblique views, subpixel motion, overlapping characters, outline-only samples and the full and partial grids. Exercise fallback and capture during playback. Require no lost winners, unexplained pixel differences, missing frames or GPU validation errors.

**7C.4 results · Working tree based on `927d692`.** On an RTX 5070 Ti with Vulkan driver 617.42, the [offscreen viewer test](../../../tests/voxel_submission/interactive.rs) matched Medium indirect byte for byte on all ten RGBA captures. It checked the active draw path for each shot. The vanilla pink cowboy held `running` at 0.35 s through oblique, subpixel and near-plane changes. Disabling MSAA forced unfiltered indirect. Restoring 4× reactivated compaction. Two grid visits covered full and partial views of the 266-model catalogue. Targets included 800 × 600, 1,280 × 720 and 421 × 613.

- Built `cargo build --locked --features visibility-probe --example voxel_visibility` and ran `python tools/voxel-visibility/compare.py --output target/voxel-rendering/927d692/7c4/redraw --redraw`. Both runs audited 216 frames each. The selected settings kept every winner. Each run verified 23,705 commands and 10,380,042 remapped indices. All 220 resolved frames per run matched, including empty views. No GPU validation errors occurred.
- `cargo test --workspace --locked` passed 342 tests with 43 ignored. Adding `--features visibility-probe` passed 348 with 48 ignored. Formatting, locked workspace checks and strict Clippy passed, including Clippy with the probe enabled and the separate catalogue check.
- Ran the ignored GPU tests with `--features visibility-probe` and `-- --ignored --test-threads=1`. All four `--test voxel_submission` checks, five `--lib -p animatrwr f12_preserves` checks and five `--bin animatrwr photographrwr_` checks passed. F12 uses a separate direct camera during compaction.
- Scratch capacity is reused across view changes. Each dispatch clears visibility data and builds a fresh remap. Uncertain near-plane and oversized footprints are retained conservatively. Other adapters and sample patterns remain unverified. This stage made no performance comparison.

**Interactive review** — Run `cargo dev --features visibility-probe -- view soldier_cowboy_pink -a running --graphics high`. Check for `Voxel compaction active` after warm-up. Orbit and zoom through the cowboy, switch packages, fly through LAB BENCH, toggle fullscreen, resize, minimise and restore, return to single view and take an F12 shot. Review before adding diagnostics.

**User comparison · `c3ff190`** — Running the command above, the user saw roughly 400 FPS fall to 30 FPS as the cowboy filled most of the view (about 2.5 to 33.3 ms per frame). Repeating the zoom with `--graphics medium --submission indirect` maintained high FPS. Both requests use compute skinning and indirect drawing. This points to High’s extra visibility and compaction work. Verify the active paths and measure the [same camera sweep in release](../plan_00034_voxel_visibility_optimisation.md#stage-1--measure-the-work) before choosing a threshold. Interactive sign-off remains open.

**Controlled follow-up · `21a2a69` plus sweep changes.** The [release sweep](../plan_00034_voxel_visibility_optimisation.md#controlled-camera-sweep) reproduced the close-up slowdown. The worst median at 1080p fell from 35.76 ms to 1.90 ms with 16 px. Medium indirect used less measured GPU time at all 44 single-character stops. High saved GPU work on both full grids and regressed on both partial grids. Review a small-submission bypass first. The interactive clipping question remains open.

#### 7C.5 — Inspect live visibility

- [x] Add opt-in bottom-left statistics alongside FPS. For example, `Voxels: 53,602 retained / 562,442 submitted`. Count each original point once across the two instances. Use the same view and frame for both counts. Keep the existing scene total distinct from the submitted count after character culling.
- [x] Sample asynchronously at about 4 Hz. Skip a sample if the previous readback is pending. Discard stale results after view changes. Label bypass and fallback explicitly. Keep diagnostics off in normal timed runs and measure their overhead separately.
- [x] Start with retained-point and depth views. Investigate exact surface ownership and overdraw separately where additional passes are needed. Route controls through the existing viewer actions and localise labels in both locales. Keep diagnostics out of captures.

**Check** — Reconcile a paused grid with command readback, including empty commands and off-screen characters. Verify that enabling statistics does not change the rendered characters or stall playback.

**7C.5 results · Working tree based on `5b25735`.** In interactive High, [F7](../../../tools/voxel-visibility/README.md#live-visibility-diagnostics) cycles counts → retained point colours → camera depth → off. The existing FPS line keeps the original scene count. Preview colours use the unchanging model-local index. Depth compresses the distance of each drawn layer logarithmically, including the outline bias. Neither preview identifies winners hidden behind other points. Use the offline probe for exact ownership.

- The [live sampler](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/live.rs) asynchronously copies one 20-byte indirect command per submitted character (5,320 bytes for 266). It pairs each GPU command with the original member from the same frame and divides the index count by six. Empty commands contribute zero retained points. The copy runs at most every 250 ms with one request in flight. The normal path has no extra shader pass or synchronous poll.
- `cargo test --locked --features visibility-probe --test voxel_submission high_matches -- --ignored --test-threads=1` matched all 14 counts-only images against Medium indirect. Both diagnostic previews visibly changed the image and switching off restored the original bytes. The portrait camera culled characters even at the full-grid distance. The 1× MSAA control reported bypass. `cargo test --locked --features visibility-probe --lib f12_preserves_direct_capture_during_voxel_compaction -- --ignored --test-threads=1` matched paired F12 files across preview changes.
- The first trial showed that a fixed roster could keep the previous camera position’s reading after a jump. Invalidate that reading when the camera settles. Continuous movement still allows periodic samples. Resizing, replacing the scene or switching modes also invalidates outstanding results.

**Readback overhead.** Rebuilt `cargo build --release --locked --features visibility-probe --example visibility_sweep`. Ran `visibility_sweep --mode frames --cutoff 16 --distances 102,14 --samples 500 [--live] <fresh.csv>` at 800 × 600 on the same Vulkan RTX 5070 Ti as the [original sweep](../plan_00034_voxel_visibility_optimisation.md#controlled-camera-sweep). Three control pairs and three off/on pairs, reversing each second pair. Raw output under `target/voxel-visibility/5b25735/live02`. Every completed reading matched the separate GPU counters at the corresponding stop, including after the jump from 102 to 14 units.

| Paused view | Retained / submitted | Median paired interval change | Largest absolute control change | Paired p95 change |
| --- | ---: | ---: | ---: | ---: |
| Cowboy, 102 units | 735 / 1,923 | +1 µs | 69 µs | +9 µs |
| Cowboy, 14 units | 1,923 / 1,923 | +29 µs | 55 µs | −50 µs |
| Full grid | 51,213 / 562,442 | +8 µs | 99 µs | +15 µs |
| Partial grid | 84,963 / 364,367 | +55 µs | 210 µs | +3 µs |

Median and p95 changes were within the respective control ranges. The release comparison measures sampling and recording the readings. It excludes text layout, live playback and preview shading. The sweep waits for the GPU each frame, independently of the asynchronous sampler. Keep normal benchmarks free of diagnostics.

**Verification.** Workspace tests passed with the probe (353 passed, 48 ignored) and without (347 passed, 43 ignored). Ran the four ignored GPU submission tests separately. All passed. Added tests for stale callbacks, zero-count commands, malformed commands, thousands separators, F7 action gating and space for the second line below the playback dock.

**Partial-grid playback · `b0c685f`.** The user reported that pausing restored F7 counts. The paused sweep missed this. With the camera stationary and `running` playing, animated bounds took the submitted list from 118 to 121 characters and back. Comparing the entire ordered list each frame cleared valid readings on 108 of 120 observed frames. Keep both totals from the sampled command list until the next result arrives. A sampled draw entity survives frustum culling but despawns on model, package or grid replacement.

The [playing-grid regression test](../../../tests/voxel_submission/interactive.rs) now records **zero missing frames out of 120** after 60 warm-up frames, with nine distinct count pairs across the same 118–121 characters. All five GPU tests passed with `cargo test --locked --features visibility-probe --test voxel_submission -- --ignored --nocapture --test-threads=1`. Both live diagnostics unit tests, strict workspace Clippy with `visibility-probe` and formatting passed.

**Interactive review** — Launch `cargo dev --features visibility-probe -- view soldier_cowboy_pink -a running --graphics high`. Check F7 in single view and LAB BENCH, including a partially visible grid during playback, zoom and a resize. Check F1, the bottom-left labels, preview colours, near-bright depth, normal F12 and return to the original image.

#### 7C.6 — Reuse or bypass compaction

**Deferred by agreement.** The 16 px cutoff resolved the severe close-up regression. Remeasure after shader changes before investing in prediction thresholds or cache invalidation.

- [ ] **First priority · Adaptive bypass.** Vary camera distance at fixed roster and resolution. Compare unfiltered indirect, forced compaction and adaptive High. Estimate projected work before dispatch. For expensive views skip visibility and compaction and issue ordinary indirect draws. Use separate enter and exit thresholds to avoid oscillation.
- [ ] Profile CPU preparation and submission around warm entry and paused playback. Measure each optimisation separately. Use the [reuse and footprint checklist](#visibility-reuse-and-projected-footprint) for invalidation and camera cases.
- [ ] Then reuse the remap and commands for an unchanged view. Invalidate on a bypass transition, moving occluder, camera change, geometry replacement or buffer reallocation. Check against forced recomputation.

**Performance review** — Require pixel parity. Report cache hits, bypass frequency, GPU spans, frame times, warm entry and retained memory separately. Decide whether either optimisation earns its complexity. Keep Auto unchanged regardless of the experiment.

#### Pre-7C.7 — Promote voxel visibility

Make High a supported, explicit choice in ordinary builds. [Plan 27](../plan_00027_point_cloud_render_strategies.md#opt-in-high) owns the profile contract. Keep the existing compute skinning, CPU-counted indirect runs, conservative 16 px cutoff and both hardware billboard layers. Leave Auto, Low, Medium and experimental GPU-counted submission unchanged.

##### A · Separate the renderer from offline research

- [x] Use `8408af3` as the comparison point. Inventory the gates in both manifests, Rust targets and tooling. Trace the shared resources in [diagnostics](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/mod.rs) before moving code.
- [x] Build [per-view compaction](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs), status reporting and [live diagnostics](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/live.rs) into the plugin. Remove `visibility-probe` from the normal application and plugin paths. Keep offline ownership captures, sweep overrides and detailed counters in research targets. Retain a narrower tools-only feature only if those targets need it.
- [x] Verify that lower profiles require no extra GPU capabilities, visibility buffers or dispatches. Keep F7 off initially and read back counts only on request. Preserve the asynchronous sampler and its scene replacement checks.

**Inventory · `8408af3`.** Both manifests use `visibility-probe`. Its 74 Rust references span 21 files. The live and offline paths share projection, masks, compaction and indirect command layout. Only the ownership replay needs private targets and synchronous readback. The camera sweep additionally overrides the cutoff and can enable detailed counters. Keep the feature name for those two tools so existing commands still work.

**Separation · working tree based on `9d136dc`.** Standard builds now include compaction, reporting, F7 and the regression tests. The [offline probe](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/mod.rs) owns synchronous replay, private targets and [counter readback](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/sweep.rs). The shader contents are unchanged. Of 25 remaining Rust feature references, 10 cover offline tooling in the plugin and 15 guard the existing CLI and its tests until B. Keep using `--features visibility-probe` to select High from the CLI for now.

| Check | Evidence |
| --- | --- |
| Resource isolation | `cargo test --locked -p bevy_voxel_anim --lib startup_only_installs_requested_render_resources -- --ignored` passed. Only the compacted request installed the visibility dispatch resources across six configurations. Live sampling started off. No changes to lower-profile device requirements. |
| Live rendering | `cargo test --locked --test voxel_submission -- --ignored --nocapture --test-threads=1` passed all five tests without the feature. The animated partial grid produced nine distinct readings and zero missing frames out of 120. The separate F12 capture and GPU compaction tests passed. |
| Offline tooling | Built `voxel_visibility` and `visibility_sweep` with `--features visibility-probe`. All six `controls small --redraw` cases matched owner, depth, colour and resolved pixels. The `--mode counts --cutoff 16 --distances 102,14 --samples 2` sweep recorded all 12 counters without overflow. Both samples agreed at each stop. Local outputs under `target/voxel-visibility/pre-7c7a-20261219-181636/`. These are correctness checks only. |

**Checks.** `cargo test --workspace --locked` passed 350 tests with 49 ignored. Ran eight GPU tests from the ignored set separately, all passed. The plugin suite with `--features visibility-probe` passed 69 tests with 21 ignored. Formatting, locked all-target workspace checks, strict workspace Clippy with and without the feature, and standalone catalogue Clippy passed. Interactive sign-off and release timing comparisons remain in C.

##### B · Select High at runtime

- [x] Wire [graphics selection](../../../src/cli/graphics.rs) through the viewer, interactive LAB BENCH and timed benchmarks. Keep the plugin independent of CLI names. Honour viewer fallback and strict benchmark requests separately.
- [x] Accept `--graphics high` with automatic or explicit indirect submission. Report the actual path, including unsupported configurations and bypass. Keeping large points at 16 px is normal High behaviour. Reject direct and GPU-counted High. Leave F12 on direct capture without previews and Photographrwr on its existing profiles.
- [x] Migrate [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) and [report handling](../../../scripts/benchmark/Report.ps1) to the High spelling. Preserve existing comparison labels and old reports. Keep the old Medium indirect `--compact-voxels` invocation working during migration and review removal separately.

**Runtime selection · based on `a34d020`.** Standard `view` and `benchmark` builds accept `--graphics high` with automatic or explicit indirect submission. The viewer permits fallback. Timed runs require complete compaction through measured frames and transitions. The comparison script keeps the `compact-indirect` label and requests High by default. Use `-LegacyCompact` when comparing against a binary that requires the older flags. The remaining ten Rust references to `visibility-probe` support offline tools in the plugin.

**Checks.** The locked workspace suite passed 351 tests with 49 ignored. All five ignored `voxel_submission` tests and the F12 compaction test passed separately without features. Formatting, workspace all-target checks, strict workspace Clippy with and without the probe feature, standalone catalogue Clippy and `scripts/benchmark/Test-Report.ps1` passed.

**Release smoke check.** Ran `Compare-LabBench.ps1 -BaselinePath compute-indirect -CandidatePath compact-indirect -Pairs 1` headlessly with Quick. High on the full grid compacted 133,000 of 133,000 submitted members across measured frames. The partial grid with `-LegacyCompact` compacted 86,321 of 86,321. Both reported native indirect submission, 250 playing and 250 paused samples, zero fallback and zero missing reports. Local logs under `target/voxel-visibility/pre-7c7b-20261219-183200/` verify invocation and reporting only. Matched comparisons and interactive review remain in C.

##### C · Verify and review

**Interactive review after B.** The user reported `cargo dev` good after testing the standard build with `view soldier_cowboy_pink -a running --graphics high`. Individual interactions were not reported separately.

**Unsupported backend · `4a17ab4`.** With `WGPU_BACKEND=dx12`, `animatrwr benchmark --headless --graphics high --submission indirect` logged the Vulkan requirement and exited with code 1 without publishing timings. The final message reported a 30 s readiness timeout.

**Follow-up · Strict High benchmark startup**

- [ ] Reject a permanently unsupported backend or insufficient device limits as soon as the renderer knows the reason. Report the specific requirement, exit non-zero and publish no timings. Keep the readiness timeout for temporary pipeline preparation and preserve interactive fallback. Verify with a cold Vulkan start and a forced unsupported configuration. Retain the [1× MSAA negative control](#d3--measure-and-decide) now that DX12 is supported.

**Follow-up · F7 pipeline preparation and logging**

- [ ] Keep [lazy compilation](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) initially. Off and Counts share a pipeline. Point colours and Depth each request another variant on first use. Distinguish queued or compiling variants from unsupported MSAA and compilation failures.
- [ ] Log routine preparation at `DEBUG`. Keep genuine fallback reasons at `INFO` and surface compilation failures with their cause. Cycle F7 twice from a cold start and verify that a stable base pipeline reuses all three variants.
- [ ] If first-use delays are distracting, compare prewarming all three variants on High startup with lazy compilation. Measure startup cost and first-switch latency before adopting it. Leave lower profiles untouched.

- [x] Run locked workspace checks, formatting, tests and strict Clippy on a standard build. Exercise the standalone plugin and build both offline examples. Run the ignored GPU submission and F12 tests without feature flags, including the playing partial grid. Check unsupported configurations and strict benchmark failure reporting.
- [x] Compare High against Medium indirect for image parity and against the probe build for regressions. Cover the cowboy zoom, full and partial grids, playing and paused. Check GPU allocations on lower profiles. Follow the [LAB BENCH workflow](../../skills/benchmark-lab-bench/SKILL.md) for matched release timings. Record the active path and any limitations.
- [x] Update the README, renderer guide, visibility tools and affected skills. Record the user’s `cargo dev -- view soldier_cowboy_pink -a running --graphics high` review. Check F7 through all modes, partial-grid playback, resizing, scene changes and F12.

**Image parity · `8408af3` vs `4a17ab4`.** Ran both [viewer comparisons](../../../tests/voxel_submission/interactive.rs) on each revision, enabling `visibility-probe` only for the earlier build. The playback test resets the clip clock eight updates before capture and advances normally at 16 ms per update, independent of readback delays. Each build matched Medium indirect byte for byte in 14 paused and 14 playing captures. These cover the pink cowboy at the 16 px boundary and extreme zoom, near clipping, three viewport sizes, full and partial grid views, scene changes and a 1× MSAA bypass followed by recovery.

The two temporary test harnesses saved the High RGBA frames before comparison. **All 31 hashes matched across revisions**, including point colours, depth and restored normal colours. Both previews differed from each other and the ordinary image. The F12 tests separately checked unfiltered direct capture with changing live previews and moving poses. Rebuildable evidence is under `target/voxel-visibility/pre-7c7c-4a17ab4/` with hashes in `image-parity.csv`.

**Automated verification.** Passed `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` (351 passed, 50 ignored), strict Clippy for the workspace and standalone catalogue, and `scripts/benchmark/Test-Report.ps1`. An overlapping snapshot build displaced a library during a doctest. The full suite passed on a sequential rerun. Run snapshot builds separately from workspace checks when sharing a target directory.

- `cargo test --locked -p bevy_voxel_anim --lib` passed 67 tests. Ran the ignored `startup_only_installs_requested_render_resources` and `compact_points_and_commands` tests separately. Only the compacted request installed the hybrid resources and live diagnostics in the six startup configurations. This checks resource registration, without estimating driver allocations.
- `cargo test --locked --test voxel_submission -- --ignored --test-threads=1` passed all six tests. Over 120 monitored frames, the playing partial grid varied from 118 to 121 members with nine distinct readings and no missing samples. `cargo test --locked -p animatrwr --lib f12_preserves -- --ignored --test-threads=1` passed all five tests. Repeated Bevy app setup logged the known global logger message.
- `cargo build --locked --features visibility-probe --example voxel_visibility --example visibility_sweep` passed. Only offline replay, sweep controls and detailed counters require the feature.

**Matched release timings.** Five headless series under the same evidence directory. Each used `Compare-LabBench.ps1 -Preset standard -Pairs 3` with alternating A/A and A/B pairs. RTX 5070 Ti, Vulkan 617.42, 800 × 600, 4× MSAA, en-GB, vanilla `running`, 266 models, 562,442 points, local transport 150–175°, sticks off. All 60 processes reported native compute-indirect, 500 playing dispatches, 500 paused reuses and no fallback or missing reports. All 33 compacted runs covered every submitted member.

- `build-*` compares `8408af3` with `visibility-probe` (SHA-256 prefix `150C29FE`) against standard `4a17ab4` (`E6B2109D`). Both used `cargo build --release --locked --bin animatrwr` with the feature added only to the baseline. Pass `-RenderPath compact-indirect -LegacyCompact` to request the same path on each.
- `path-*` compares Medium indirect against High in standard `4a17ab4` with `-BaselinePath compute-indirect -CandidatePath compact-indirect`. Repeated the full grid after the first series showed slower playback. Use `-Grid partial` for the closer camera.

Times in ms. A and B show medians across the three A/B runs per side. Deltas are the median paired B − A. Noise is the largest absolute paired A/A change. Positive means slower.

| Series | State | A | B | Delta | Change | Noise | B faster | p95 delta |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Build · full | Playing | 1.484 | 1.507 | +0.023 | +1.55% | 0.079 | 1/3 | +0.044 |
| Build · full | Paused | 1.406 | 1.378 | −0.061 | −4.24% | 0.028 | 3/3 | −0.104 |
| Build · partial | Playing | 1.485 | 1.445 | +0.029 | +2.07% | 0.041 | 1/3 | +0.018 |
| Build · partial | Paused | 1.347 | 1.345 | −0.010 | −0.74% | 0.126 | 2/3 | −0.128 |
| Path · full | Playing | 1.367 | 1.418 | +0.077 | +5.51% | 0.048 | 0/3 | +0.090 |
| Path · full | Paused | 1.258 | 1.315 | +0.064 | +5.12% | 0.093 | 1/3 | +0.124 |
| Path · full repeat | Playing | 1.387 | 1.442 | +0.064 | +4.64% | 0.033 | 1/3 | −0.033 |
| Path · full repeat | Paused | 1.311 | 1.360 | +0.049 | +3.74% | 0.114 | 0/3 | +0.017 |
| Path · partial | Playing | 1.416 | 1.475 | +0.086 | +6.07% | 0.083 | 1/3 | +0.403 |
| Path · partial | Paused | 1.306 | 1.367 | +0.061 | +4.67% | 0.091 | 1/3 | +0.041 |

**Recommendation.** Retain explicit High. Promoting the same renderer showed no clear playback regression. High took longer than Medium indirect in five of six full-grid playback pairs. Both paused path differences fell within noise. Treat partial grids, p95 and transitions as exploratory. No windowed comparisons were run, so these intervals cannot predict displayed FPS.

**Promotion checkpoint · Signed off.** Retain High as an explicit choice in standard builds, Auto on vertex/direct and the 16 px cutoff. Keep [adaptive bypass and caching](#7c6--reuse-or-bypass-compaction) deferred. The strict startup follow-up can proceed independently of surface opacity.

#### Pre-7C.7D — Investigate DX12 compatibility for High

Can DX12 use the existing compaction shaders without losing a visible sample? At Checkpoint C the [eligibility check](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) admitted only Vulkan because that is where we validated 4× MSAA coverage. The RTX 5070 Ti reported native indirect draws and first-instance support under DX12 in C. That run stopped before compaction, so it established neither image parity nor performance.

##### D.1 · Establish the backend controls

- [x] Use `639c934` as the signed-off reference. Run Medium indirect on the same adapter with `WGPU_BACKEND=vulkan` and `WGPU_BACKEND=dx12` in separate processes. Verify the actual backend, driver, 4× MSAA, device limits and active path in each log. Keep Auto, lower profiles and the 16 px cutoff unchanged.
- [x] In an isolated trial, admit DX12 alongside Vulkan in the backend check and report the actual backend in the activation log. Retain every other eligibility check. Start with identical shaders and tolerances. Distinguish missing capabilities from shader compilation failures and temporary pipeline preparation.

**Control · `639c934`.** The signed-off release (`E6B2109D`) ran `benchmark --headless --graphics medium --submission indirect` with both backends on the RTX 5070 Ti at 800 × 600, 4× MSAA. Vulkan (617.42) and DX12 (32.0.16.1742) both reported native indirect execution, first instance, counted draws, 1,024 workgroup invocations and 134,217,727 maximum centres. The respective storage buffer limits per shader stage were 524,288 and 262,144. Each Quick run covered 250 playing and 250 paused samples with zero missing or fallback reports. Logs under `target/voxel-visibility/pre-7c7d-b459a45/`.

**Trial.** Exported `639c934` to `src-trial/` under the evidence directory and named the release binary `dx12_trial` to protect the reference. The trial accepted either backend, logged adapter eligibility and distinguished 1× MSAA, queued compilation and pipeline errors. No shader, tolerance or device limit changed. Shared workgroup storage was 49,152 bytes on Vulkan and 32,768 bytes on DX12 against a 512-byte requirement. Both strict `benchmark --headless --graphics high --submission indirect` smoke runs went from pending to active on the requested backend. Each compacted all 133,000 submitted members without fallback. These runs establish readiness only.

##### D.2 · Verify coverage and image parity

- [x] Check the four hardcoded [sample positions](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/projection.wgsl) against hardware coverage on each backend. Run the [ownership and redraw probe](../../../tools/voxel-visibility/README.md#test-the-indirect-redraw) on small controls first, then the full matrix. Inspect subpixel edges, shared diagonals, reverse-Z ties and outline-only samples. Record any probe-specific capability limits separately.
- [x] Require **zero missing hardware winners** on each backend. Extra retained points cost work but preserve the image. If coverage differs, isolate sample locations, rounding and depth precision before changing the 1/256 px margin or four-ULP tolerance. Keep the offline 127 px audit distinct from the live 16 px path.
- [x] Repeat [C’s 31 captures](#c--verify-and-review) on each backend. Require byte-identical High and Medium indirect images on the same backend for the 14 paused and 14 playing views. Check both F7 previews and restoration, playing partial-grid counts, 1× MSAA bypass and recovery, and direct F12 capture. Compare the two Medium controls first when investigating any cross-backend pixel difference.

**Sample calibration.** A local wgpu test (`sample_grid.rs`) swept right and bottom edges in steps of 1/256 px on a 256 × 2 target, reading fragment sample masks before resolve. Each lane switched on once per axis. Both backends gave `(96,32) (224,96) (32,160) (160,224)` in shader order. These measurements apply to the tested adapter and driver.

**Offline redraw.** For each backend, ran `voxel_visibility controls small <output> --redraw` then `python tools/voxel-visibility/compare.py --redraw --output <output>`. Each repeated matrix covered 216 ownership frames and 220 redraws at 800 × 600 and 1920 × 1080. The strict compute estimate disagreed with hardware around edges and depth ties. The conservative 1/256 px and four-ULP mask retained every required point. At the offline 127 px limit all 23,705 commands per pass produced **zero differences in owner, depth, colour or resolved pixel** relative to that backend’s full hardware draw.

| Per pass | Strict edge / ordering differences | Hardware winners | Conservative survivors | Missing | Extra | Outline-only contributors |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 1,581 / 48 | 10,166,492 | 10,380,042 | 0 | 213,550 | 527,714 |
| DX12 | 1,306 / 16 | 10,166,490 | 10,380,042 | 0 | 213,552 | 527,710 |

**Live 16 px path.** The isolated [viewer tests](../../../tests/voxel_submission/interactive.rs) saved the 31 High frames and both sets of 28 Medium controls. High matched its own backend’s Medium control byte for byte for every playing and paused view. Across backends, five grid views differed by one pixel each in both Medium and High. All three preview and restoration frames agreed. All 31 Vulkan High frames still matched C. The 1× MSAA view bypassed compaction, then returned to 4× successfully.

Both backends showed nine distinct F7 readings over 120 playing partial-grid frames with no gaps. Repeating the full diagnostic cycle reproduced both preview images and normal colours. Only the first cycle queued the two additional variants. All five `f12_preserves` tests passed on each backend.

**Separate DX12 finding.** `gpu_visibility_matches_moving_grid_and_secondary_cameras` failed at shot 1 when switching 119 partial-grid members from direct to GPU-counted submission. The same failure occurred twice on the unchanged reference and twice in the trial. This test uses Medium `gpu-indirect`. High uses CPU-counted indirect runs. The High comparison, ordinary Medium indirect and F12 checks passed independently.

- [ ] Investigate DX12 GPU-counted submission separately. With `WGPU_BACKEND=dx12` run `cargo test --locked --test voxel_submission gpu_visibility_matches_moving_grid_and_secondary_cameras -- --ignored --test-threads=1 --nocapture`. An additional instrumented rerun found 100,275 changed pixels at 800 × 600. Of 101,478 foreground pixels, 100,172 became background. Compare the GPU count, command buffer, per-view offsets and actual draw execution against Vulkan. Check a single camera before attributing the loss to secondary views. Avoid DX12 `gpu-indirect` pending diagnosis.

##### D.3 · Measure and decide

- [x] After parity passes, follow the [LAB BENCH workflow](../../skills/benchmark-lab-bench/SKILL.md). Use one release binary and separate Standard series per backend and grid. Compare Medium indirect against High with three A/A and three A/B pairs per series. Record playing and paused medians, p95, noise, actual compaction and fallback. Keep the runner’s adapter checks intact. Treat DX12 headless results as exploratory until calibrated.
- [x] Verify viewer fallback and strict benchmark rejection on an unsupported configuration. Review cold startup and repeated F7 cycles. Record tested hardware, any gaps in coverage and remaining portability risks.

**Headless Standard · `639c934` with the isolated trial.** Used `Compare-LabBench.ps1 -Baseline target/release/dx12_trial.exe -BaselinePath compute-indirect -CandidatePath compact-indirect -Preset standard -Pairs 3` with separate `-Grid full` and `-Grid partial` series per backend. Logs in `path-<backend>-<grid>/` under the D.1 evidence directory. Binary SHA-256 prefix `77F88644`. Same vanilla workload as C. All 48 runs used native indirect submission with 500 dispatches, 500 reuses, no missing reports or fallback. All 12 High runs compacted every submitted member.

Times in ms. Each path shows the median of its three A/B run medians and p95s. Change is the median paired difference in frame medians (High − Medium). Noise is the largest absolute A/A difference in medians.

| Backend · grid | State | Medium median / p95 | High median / p95 | Change | Noise | High faster |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · full | Playing | 1.278 / 1.537 | 1.364 / 1.798 | +0.074 | 0.040 | 0/3 |
| Vulkan · full | Paused | 1.186 / 1.443 | 1.304 / 1.706 | +0.118 | 0.016 | 0/3 |
| Vulkan · partial | Playing | 1.375 / 2.076 | 1.326 / 1.733 | −0.063 | 0.018 | 2/3 |
| Vulkan · partial | Paused | 1.230 / 1.700 | 1.326 / 1.916 | +0.056 | 0.083 | 1/3 |
| DX12 · full | Playing | 1.590 / 2.087 | 1.683 / 2.220 | +0.102 | 0.374 | 0/3 |
| DX12 · full | Paused | 1.452 / 1.916 | 1.558 / 2.131 | +0.117 | 0.094 | 0/3 |
| DX12 · partial | Playing | 1.544 / 1.866 | 1.669 / 2.013 | +0.114 | 0.017 | 0/3 |
| DX12 · partial | Paused | 1.425 / 1.740 | 1.522 / 1.885 | +0.086 | 0.025 | 0/3 |

High took longer in all DX12 pairs. Full-grid playing differences fell within A/A noise. DX12 headless timing remains uncalibrated. Partial-grid results and p95s are exploratory on both backends. No windowed timing runs.

**Negative control.** Forced 1× MSAA on the DX12 trial’s headless benchmark camera. The renderer reported the 4× requirement, then the strict run returned an error after the 30 s readiness timeout without publishing timings. This remains a useful case for early rejection even if DX12 becomes eligible.

**Recommendation.** Permit opt-in High on DX12 with the same 4× MSAA, viewport, storage and compute checks as Vulkan. Preserve the 16 px rule, existing shader and Auto. Only one NVIDIA adapter and driver were tested. Repeat the coverage matrix on other hardware before making broader claims. The separate GPU-counted failure needs its own investigation.

**Checkpoint D · Approved.** Support High on both backends. Prefer Vulkan by default and allow explicit DX12 selection. Keep GPU-counted submission separate.

- [x] Admit both backends under the same limits. Report the active backend and update the CLI, [profile contract](../plan_00027_point_cloud_render_strategies.md#opt-in-high) and user guidance.
- [x] Verify the default selection and `WGPU_BACKEND=dx12` in separate processes. Repeat the High image, F12 and strict headless smoke checks on the shipping code.

**Adapter selection.** Bevy 0.20.1 reads `WGPU_BACKEND` in `bevy_render/src/settings.rs`. In `wgpu-core` 30.0.2, `src/instance.rs` registers Vulkan before DX12 and uses a stable sort by device type. Vulkan therefore wins equal rankings. Keep the normal adapter request so a suitable DX12 device can win when Vulkan is unavailable or on a lower-ranked GPU. The plugin checks the host's device without selecting a second one.

**Verification · working tree on `b459a45`.** Formatting, locked workspace all-target checks and both strict Clippy checks passed. `cargo test --workspace --locked` passed 352 tests with 50 ignored, including a new backend and device-limit test among the passes.

On the RTX 5070 Ti, ran `cargo test --locked --test voxel_submission -- --ignored --test-threads=1` and `cargo test --locked --lib f12_preserves -- --ignored --test-threads=1`. Default Vulkan passed six submission and five capture checks. DX12 passed five of each with `--skip gpu_visibility_matches_moving_grid_and_secondary_cameras` on the submission suite due to the separate [GPU-counted issue](#d2--verify-coverage-and-image-parity).

Both debug `benchmark --headless --graphics high` Quick smoke runs selected native compute-indirect with 4× MSAA at 800 × 600. The default reported Vulkan and the override reported Dx12. Each compacted all 133,000 submitted members across 250 playing and 250 paused samples with zero fallback or missing reports. Logs under `target/voxel-visibility/pre-7c7d-b459a45/production/`. Use the release trial above for timing evidence.

#### 7C.7 — Preview surface opacity in the viewer

7C.7A–C started from `7c1e9d4` on `feature/surface-opacity` with **one character** and retained ordinary opaque drawing when the effect was off. 7C.7D investigates independent surfaces for every visible character in High. Leave F12, CLI exports and timed benchmarks unchanged during the trial.

| Step | Review question |
| --- | --- |
| [7C.7A](#7c7a--preserve-the-reference-and-choose-a-render-pass) | Where can we composite against Bevy scene depth before MSAA resolve? |
| [7C.7B](#7c7b--fade-one-character) | Do thin limbs, thick torsos and outlines fade consistently? |
| [7C.7C](#7c7c--preview-and-reverse-the-effect) | Can we inspect the fade independently of playback? |
| [7C.7D](#7c7d--verify-high-and-measure-cost) | Can High resolve overlapping characters correctly without tracking which ones are fading? |
| [7C.7E](#7c7e--near-camera-surface-fade) | Can the camera pass through a character without revealing its interior? |

##### 7C.7A — Preserve the reference and choose a render pass

- [x] Check the ignored [7C.3 prototype and fixtures](#7c3-results--based-on-93aaea3). Reproduce the running cowboy at 512 × 512, the rear agent and the foreground blocker. Record inputs, commands and expected output for 0%, 50% and 100%. Identify missing evidence before replacing it. Decide what needs tracking for a fresh checkout.
- [x] Trace the [opaque draw](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) through Bevy's main pass. Locate the last point with usable multisampled scene colour and depth. Check load, store and resolve operations, depth access and sample counts. Compare hardware depth testing with sampling scene depth in a separate pass. Avoid reading and writing the same attachment simultaneously.
- [x] Sketch per-view resource ownership, attachment sizes and the point where the character leaves the ordinary opaque draw list. Specify how to keep drawing normally until every required pipeline and attachment is ready.

###### Reference replay · `476c75e`

Rebuilt the [original experiment](../../../experiments/voxel-rendering/93aaea3/7c3) and current Photographrwr on the RTX 5070 Ti, Vulkan 617.42. All fixtures were present. The new opaque shot matched both the old Photographrwr PNG and the prototype. **940 prototype PNGs and 64 raw RGBA buffers matched byte for byte** across the default run, crossing agent, two authored alpha controls and 324-frame eased sweep. Reran the numerical checks against the fresh captures and the earlier sweep and WebP controls. No new WebP encoding was needed.

Use vanilla `running`, 512 × 512, 4× MSAA, camera at (0, 29, 108) facing −Z, 38° vertical FOV, near 0.1, far 1,000. Cowboy at the origin, playback time zero for stills. The agent uses clip time 0.35 at (−12, 0, −43), or (−8, −1, 6) for the crossing case. A teal blocker occupies pixels [140, 282) × [379, 408) at reverse-Z depth 0.9. This blocker is synthetic. Live Bevy depth remains to be tested.

| Reference | Acceptance for the viewer |
| --- | --- |
| [0%](../../../target/voxel-rendering/7c1e9d4/7c7a/final/scene0.png) | Scene equals the absent-character control. The isolated character is transparent black. |
| [50%](../../../target/voxel-rendering/7c1e9d4/7c7a/final/scene50.png) | All 31,051 fully covered pixels had alpha 127, including 1,773 black outline pixels. Half coverage stayed within one byte over 12 poses. Scene colour matched the linear midpoint within one encoded channel value. |
| [100%](../../../target/voxel-rendering/7c1e9d4/7c7a/final/scene100.png) | Opaque draws match the isolated and combined controls, including the [crossing agent](../../../target/voxel-rendering/7c1e9d4/7c7a/crossing/scene50.png). Blocker unchanged at all three settings. |
| Authored alpha | Source 192 gave 96 at half opacity and 192 at full opacity. Source zero removed the outline too. |

From the workspace root, use a fresh output directory. A shared Cargo target initially reused a plugin without `VisibilityProbe.fade`. The package override below forced a distinct build of the historical plugin while keeping the shared dependencies.

```powershell
$env:WGPU_BACKEND = 'vulkan'
$x = 'experiments/voxel-rendering/93aaea3/7c3'
$out = 'target/voxel-rendering/7c1e9d4/7c7a'
cargo build --locked --bin animatrwr
if ($LASTEXITCODE) { throw 'Viewer build failed' }
& ./target/debug/animatrwr.exe render shot soldier_cowboy_pink -a running -t 0 --target '0,29,0' --distance 108 --fov 38 --size 512x512 -o "$out/original.png"
if ($LASTEXITCODE) { throw 'Opaque control failed' }
cargo build --locked --manifest-path "$x/Cargo.toml" --target-dir target --config profile.dev.package.bevy_voxel_anim.opt-level=2 --features visibility-probe --example surface73 --jobs 5
if ($LASTEXITCODE) { throw 'Reference build failed' }
$exe = './target/debug/examples/surface73.exe'
& $exe "$out/final"
```

Use fresh processes for the remaining runs. Set `SHORT73=1` with `CROSS73=1`, `ALPHA73=0` or `ALPHA73=192` individually. Use `EASE5S73=1` alone for the five-second preset. The [original verifier](../../../experiments/voxel-rendering/93aaea3/7c3/verify.py) hardcodes the old directory. Point the raw and PNG checks at the new directory and keep its comparison sweep and WebP inputs at the old location.

###### Keeping the reference

The [preserved replay patch](../ref/7c7a/surface73.patch) applies to `927d692` on main. The six-file patch is 37.5 kB. It contains the example and renderer changes, without installed assets or generated frames. The following restore matched all 195 build inputs after line-ending normalisation. The renders above used the original local sources. The two scratch Python helpers are outside the patch.

```powershell
$patch = '.agent/plans/ref/7c7a/surface73.patch'
$out = 'target/voxel-rendering/7c1e9d4/fresh-replay'
New-Item -ItemType Directory -Path $out | Out-Null
$root = "$out/replay"
git -c core.autocrlf=false archive --format=zip -o "$out/base.zip" 927d692 Cargo.toml Cargo.lock build.rs assets src tools crates examples
Expand-Archive -LiteralPath "$out/base.zip" -DestinationPath $root
git -c core.autocrlf=false apply --directory=$root --check $patch
if ($LASTEXITCODE) { throw 'Reference patch did not apply' }
git -c core.autocrlf=false apply --directory=$root $patch
# Use $root as $x in the reference build. Keep captures in a fresh directory.
```

SHA-256 fingerprints for the local replay and installed vanilla inputs

```text
surface73.patch           b85b2c7b0e787936b8a399e3aa928e474daa1c5d0aabe1948cdc7b61dcd6bf37
soldier_cowboy_pink.xml   fa18d6f432acaf5dd2c67b44461d52cb710c64e61c770c047479f69d628be21d
soldier_agent_female.xml  983467bf72091b4629b80201c62a9d6c13f5d110f252632540294bb3d0051cab
soldier_animations.xml    23f7486195fc4cb532b56bc89e6dbd64bcc3488c02cc79195b024fa7e141e5b5
original.png              9e4d8c75c9a698c19f395f683b6e2f8703f6f0fdcc2326c799f780b2c6de2775
```

###### Where to composite in Bevy 0.20.1

The [billboard pipeline](../../../crates/bevy_animated_pointclouds/src/render/pipeline.rs) writes reverse-Z depth with `GreaterEqual`. The [draw command](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) submits surface and outline together in `Opaque3d`. Blending each voxel there would accumulate opacity through a torso. The prototype instead selects one winner per sample, but it renders the background itself and reads back synchronously. Only the winner selection and colour rules carry over.

| Pinned source under each crate's `src/` | Consequence for 7C.7B |
| --- | --- |
| `bevy_core_pipeline/core_3d/mod.rs` lines 144–166 and both `main_*_pass_3d_node.rs` files | `Core3dSystems::MainPass` chains opaque then transparent. Opaque draws alpha masks and the skybox too. Transparent can skip an empty phase. Schedule our own system between them, even with no transparent items. |
| `bevy_render/view/mod.rs` lines 907–925 and `texture/texture_attachment.rs` lines 41–58 | At 4×, opaque already resolves colour **and stores the multisampled attachment**. A second `get_color_attachment()` loads those samples and resolves again. Composite into those samples before this second resolve. A single-sample post-process has lost the coverage information. |
| `bevy_camera/components.rs` lines 29–36, `bevy_core_pipeline/core_3d/mod.rs` lines 667–731 and `bevy_render/texture/texture_attachment.rs` lines 322–345 | Scene depth defaults to attachment use. Bevy creates `Depth32Float` at the camera sample count. Opaque stores it and the next stored attachment loads it. Reuse it with depth writes disabled. |
| `bevy_pbr/transmission/mod.rs` lines 48–55 and `atmosphere/mod.rs` lines 197–200 | Other systems can run in the same gap. Order explicitly before the transmissive pass for the initial opaque-only fixture. Defer atmosphere, transmission and interleaved transparent geometry until their ordering is tested. |

**Proposed pass order for one live camera**

```mermaid
flowchart TD
    R{All resources ready for this view?}
    R -->|No| N[Ordinary opaque path including character]
    R -->|Yes| O[Opaque scene excluding fading character]
    O --> W[Draw character into private 4x owner and depth]
    W --> C[Load scene samples and depth-test one winner per sample]
    C --> B[Blend once and resolve colour again]
    N --> T[Bevy transparent phase and post-processing]
    B --> T
```

1. **Prepare once per view.** Start with a full 4× perspective view and compute/direct, without compaction. Keep the character visible to [skinning](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) and in the [cached opaque phase](../../../crates/bevy_animated_pointclouds/src/render/queue.rs). After skinning preparation, decide readiness in `RenderGraphSystems::Begin` before [indirect run construction](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs). Require a matching camera, device generation, target format and dimensions, both pipelines, valid point page, character row, pose, indices, bind groups and attachments. Keep that decision fixed for the frame.
2. **Route exactly one draw.** Only when ready, skip the selected draw in that camera's direct command. Key by view and draw entity, never by voxel count as in the fixture. Preserve the other cameras and count the private submission once in [render diagnostics](../../../crates/bevy_animated_pointclouds/src/render/status.rs). If the actor is the only character, an empty opaque list is valid. Limit the prototype to supported paths and retain normal drawing on pending or unsupported frames.
3. **Resolve self-occlusion.** Clear a private multisampled `R32Uint` owner and `Depth32Float` depth pair to zero. Reuse the unfiltered two-instance geometry, outline bias and depth comparison. Store both textures for sampling without resolving them. Reserve owner zero for empty space. With one known character the ID needs only point index and layer. Check format and 4× support. Reuse allocations per view, invalidate on resize or device change, release on removal or disable.
4. **Composite in the main pass.** In a second pass load Bevy's colour and depth. Draw a fullscreen triangle instanced once per sample. Read the private ID and depth for that instance and use a one-bit output mask to select the matching scene sample. See the [DX12 comparison](#7c7b3--composite-against-scene-depth). Discard empty samples. Emit the winning depth as `frag_depth` with `GreaterEqual` and depth writes disabled. Use premultiplied source-over blending on linear values. Hardware reads destination colour through blending. Neither active scene attachment is sampled by the shader. Keep the original outline depth for testing and the unbiased centre for later distance fades. Test exact depth ties because an equal-depth winner drawn last can change the original draw order.

| Scene depth option | Benefit | Cost or limitation |
| --- | --- | --- |
| **Hardware comparison first** | Works with the default depth attachment and avoids a scene copy. | Writing fragment depth can limit early rejection. Verify depth ties and fullscreen cost. |
| Sample scene depth explicitly | Compare before fetching material data and inspect depth differences. | Request `TEXTURE_BINDING` before depth allocation, verify multisample support and omit the scene depth attachment in this pass. Adds a sample load and changes host camera requirements. |

The private pair costs **32 bytes per pixel** at 4× before allocation overhead. That is 8 MiB at 512 × 512, 63.3 MiB at 1920 × 1080 and 253.1 MiB at 3840 × 2160 per active view. No private background or scene colour copy is planned. Measure the additional resolve and bandwidth separately. A scissor can reduce fragment work but cannot shrink the allocated textures.

###### Architecture review

**Approved requirement.** Follow the [surface opacity contract](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Each translucent cloud instance resolves its own nearest surface per sample, then those winners blend in depth order over the opaque scene. Keep one viewport-sized 32-bit owner/depth pair for the single fading actor in 7C.7B. Never collapse overlapping ghosts into a single winner. [Plan 35](plan_00035_surface_storage.md) takes sparse independent tile layers forward for multiple clouds, with optional grouping where coverage is disjoint.

**Signed off · `f8e0081` working tree.** The user approved all three decisions. Live rendering and performance checks begin in 7C.7B.

- [x] Use hardware scene depth testing with depth writes disabled during composition.
- [x] Keep ordinary opaque drawing while the effect is disabled, pending or unsupported.
- [x] Preserve the [historical replay patch](../ref/7c7a/surface73.patch) and keep generated images local. Verified its SHA-256 and restored all 195 build inputs from a fresh export of `927d692`.

##### 7C.7B — Fade one character

**Scope** — Prove the [approved pass order](#where-to-composite-in-bevy-0201) on one full-viewport 4× MSAA camera using Medium compute/direct and unfiltered billboards. Drive opacity from a controlled test fixture. Keep interactive controls for [7C.7C](#7c7c--preview-and-reverse-the-effect), High integration for [7C.7D](#7c7d--verify-high-and-measure-cost) and overlapping translucent clouds for [Plan 35](plan_00035_surface_storage.md). Leave F12, CLI exports and timed benchmarks unchanged.

**MSAA decision** — Keep 7C.7 fixed at four samples per pixel. Require matching 4× scene and private attachments. Use ordinary opaque rendering for other sample counts. Defer configurable sample counts, extra shader variants and CLI settings to the [future MSAA comparison](#compare-2x-and-4x-msaa).

| Step | Deliverable | Status |
| --- | --- | --- |
| [7C.7B.1](#7c7b1--prepare-per-view-attachments) | Allocate and reuse one owner/depth pair | Complete |
| [7C.7B.2](#7c7b2--capture-the-winning-surface) | Verify private ownership and self-occlusion | Complete |
| [7C.7B.3](#7c7b3--composite-against-scene-depth) | Route one draw and blend its surface into the live view | Complete |
| [7C.7B.4](#7c7b4--verify-image-parity) | Compare opacity endpoints, outlines and occlusion | Complete |
| [7C.7B.5](#7c7b5--verify-recovery-and-cost) | Exercise fallback and measure the baseline | Complete · Approved for single-view trial |

###### 7C.7B.1 — Prepare per-view attachments

- [x] Pass a private test request through extraction with the target camera, selected draw and uniform opacity. Distinguish disabled from enabled at zero opacity. Keep the viewer and its input bindings outside the reusable renderer.
- [x] Check the view, physical dimensions, sample count, format support, texture usages and device limits before allocation. Use checked size arithmetic. Leave zero-sized, unsupported and unrelated views on their ordinary path.
- [x] Prepare one viewport-sized `R32Uint` owner and `Depth32Float` depth pair per eligible view. Both require four samples, render attachment and texture binding usage. Reuse matching allocations. Invalidate stale bindings on resize or device replacement and release ownership on disable or camera removal.
- [x] Test eligibility and size calculations, then exercise allocation, reuse, resize and release in a headless view. Confirm 8 MiB of logical payload at 512 × 512 and no new allocation when disabled. No draw is diverted in this step.

**Exit** — The fixture can prepare the pair without changing the opaque image or submission counts.

**Results · working tree based on `a970251`.** The [private request and attachments](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) are scoped to compute/direct. Only the [headless fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests.rs) sends requests. The [7C.3 fade](#7c3--fade-the-winning-surface) supplies the visual reference. This step leaves both textures unwritten and all draws opaque.

- The paused arm rendered byte-identical 512 × 512 images with the request absent, at zero opacity and at 50%. Each view still submitted one compute/direct draw in one call. No private textures existed when disabled. Enabling a second camera gave it a separate pair.
- Each pair uses **8 MiB** of logical texture data at 512 × 512. Changing opacity reused both texture IDs. Switching to 384 × 256 replaced both when Bevy reported the new physical size. Disabling MSAA, removing the request or despawning the camera released the pair. Reinitialising the resource with a second device cleared the map.
- Five focused checks passed on each backend with `WGPU_BACKEND=vulkan` and `WGPU_BACKEND=dx12` using `cargo test --locked --workspace --lib -- render::surface render::startup_only_installs_requested_render_resources --include-ignored --test-threads=1`. Workspace formatting, locked all-target checks, both strict Clippy checks and `cargo test --workspace --locked` passed (354 passed, 52 ignored).

- `cargo check --locked -p bevy_voxel_anim --tests` passed independently. The five `photographrwr_` and five `f12_preserves` ignored tests passed on Vulkan with `--test-threads=1`. Repeated app startup logged duplicate global logger registration messages.

###### 7C.7B.2 — Capture the winning surface

- [x] Specialise a private ownership pipeline from the [billboard pipeline](../../../crates/bevy_animated_pointclouds/src/render/pipeline.rs). Reuse the posed centres, camera bindings, shared indices, two instances and existing outline bias. Select by camera and draw identity, including two characters sharing a model.
- [x] Clear both private attachments to zero. Store the nearest point and main/outline bit per sample with reverse-Z `GreaterEqual` and depth writes enabled. Reserve ID zero for empty space, validate encoding bounds and retain the unbiased point centre for later fades.
- [x] Capture the private pair alongside the ordinary image in the fixture only. Inspect per-sample IDs and depth at silhouette edges, the hat brim and a hand crossing the torso. Confirm that even a zero-alpha winner hides deeper points from the same character. Keep readbacks out of the live path.

**Exit** — The private draw identifies the correct winner independently of opacity. The ordinary view remains intact while composition is unavailable.

**Results · working tree based on `a334b61`.** The [ownership pass](../../../crates/bevy_animated_pointclouds/src/render/surface/ownership.rs) runs after opaque rendering and before transmission and transparency. Only the test fixture requests this extra draw. Its single character uses `1 + 2 × local point + layer`, with main 0 and outline 1. ID zero and depth zero mean empty. In 7C.7B.3 subtract one before decoding and fetch the unbiased posed centre through the selected character’s slot and local point.

The [headless tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/owners.rs) read all four samples per pixel. On both Vulkan and DX12 the 512 × 512 cowboy produced **113,006 main and 13,388 outline samples**. Every pixel matched the coverage of the 7C.3 opaque reference within one alpha byte. For each nonempty sample the ID resolved to a posed point whose projected depth matched within 0.00000001, including the 2.5 unit outline bias. The ordinary camera image stayed byte-identical. These checks cover ownership. Colour blending follows in 7C.7B.3.

| Pixel (x, y) | Sample IDs in lane order | Reverse-Z depths |
| --- | --- | --- |
| Hat brim (260, 94) | 3623, 3623, 3621, 3623 | 0.0010779613 except lane 2 at 0.0010780969 |
| Hand over torso (266, 215) | 3341 in all four lanes | 0.0010866666 |
| Silhouette (270, 59) | 3842, 0, 3842, 3844 | 0.0009926074, 0, 0.0009926074, 0.0009924927 |

Two copies of the same arm model selected independently. A transparent front point won over two opaque points on the optical axis. Changing the request from full to zero opacity preserved every ID and depth. Switching the selected draw cleared the previous silhouette. The [readback shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback.wgsl) runs only in tests.

Set `RWR_DIR` to the installation root and repeat with `WGPU_BACKEND` set to `vulkan` and `dx12`. The optional reference comes from [7C.7A](#keeping-the-reference).

```powershell
$env:RWR_SURFACE_REFERENCE = (Resolve-Path 'target/voxel-rendering/7c1e9d4/7c7a/final/reference.rgba').Path
cargo test --locked --workspace --lib -- render::surface render::startup_only_installs_requested_render_resources --include-ignored --test-threads=1 --nocapture
```

Eight focused checks passed on each backend. Workspace formatting, locked all-target checks, both strict Clippy checks and the `voxel_visibility` example check passed. The workspace suite passed 355 tests with 54 ignored. All ten explicitly run Photographrwr and F12 tests passed. Repeating the 7C.7A `render shot` command with `--graphics medium` produced a [cowboy PNG](../../../target/voxel-rendering/a334b61/7c7b2/cowboy.png) byte-identical to the original.

###### 7C.7B.3 — Composite against scene depth

- [x] Freeze one readiness decision per view and frame after skinning preparation. Require the current camera, draw, device, buffers, attachments, bindings and both compiled pipelines. Only then skip that character in the affected [opaque draw](../../../crates/bevy_animated_pointclouds/src/render/draw.rs). Keep its skinning inputs and cached phase entry. Count the private submission exactly once.
- [x] Schedule private capture and composition after Bevy’s opaque pass and before transmission and transparency. Handle an otherwise empty scene. Load the stored multisampled colour and depth, leaving the opaque background available behind the character.
- [x] Compare `sample_index` with explicit sample masks for fullscreen composition. Discard empty samples, emit the winning `frag_depth` and compare with `GreaterEqual` without writing scene depth. Test equal-depth ties explicitly. Avoid sampling active scene attachments.
- [x] Multiply authored point alpha by the effect mask and, for outline winners, outline alpha. Blend premultiplied linear colour once per sample and resolve again. Keep zero-opacity output colour and depth identical to the absent-character reference.

**Exit** — A single character can fade over a live opaque scene without doubled colours, missing draws or interior bleed-through.

**Results · working tree based on `72bee0c`.** [Ownership](../../../crates/bevy_animated_pointclouds/src/render/surface/ownership.rs) checks the view, selected phase entry, prepared skinning inputs and both pipelines before the opaque pass. Only a ready view diverts its selected character. The audit counts one voxel geometry draw. The [composite](../../../crates/bevy_animated_pointclouds/src/render/surface/composite.rs) adds one fullscreen draw and a second colour resolve. The private request remains confined to the test fixtures.

**DX12 comparison.** With blending and `sample_index`, 1,605 pixels in the 512 × 512 full-opacity cowboy differed from the ordinary DX12 draw. One hat edge yielded grey 118 instead of 174, consistent with averaging encoded channels. Disabling blending removed the difference. Changing to straight alpha, adding another resolve or combining `sample_index` with a mask did not. The underlying driver or API cause is unconfirmed.

The [shader](../../../crates/bevy_animated_pointclouds/src/surface_composite.wesl) now draws four instances of the same fullscreen triangle. Each reads one private sample and writes only the matching scene sample through `sample_mask`. Both Vulkan and DX12 matched their own ordinary full-opacity cowboy byte for byte. No additional textures or backend-specific pipelines were needed.

The ten focused checks passed on each backend using the [7C.7B.2 command](#7c7b2--capture-the-winning-surface). The [blend tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/composite.rs) verified these cases.

- At 50%, red over opaque blue produced the linear midpoint, within one byte of sRGB `(188, 0, 188)`. The surface won an exact depth tie. A nearer opaque character stayed blue. All stored scene depth samples remained bit-identical across opacity changes.
- Point alpha 192 at 50% yielded alpha 96. An outline with alpha 128 yielded 48. Mixed edges matched a linear four-sample reference within one byte. A fully transparent front point still hid its own interior. At zero opacity the cleared image matched the absent character exactly.

Formatting, locked workspace all-target checks, both strict Clippy checks and the `voxel_visibility` example check passed. The workspace suite passed 355 tests with 56 ignored. All ten explicitly run Photographrwr and F12 tests passed. Repeating the 7C.7A Medium shot produced a [cowboy PNG](../../../target/voxel-rendering/72bee0c/7c7b3/cowboy.png) byte-identical to the original. These checks cover a fixed pose and synthetic controls. Moving scenes and timing follow separately.

###### 7C.7B.4 — Verify image parity

- [x] Recreate the [7C.7A reference](#reference-replay--476c75e) camera, pose times and fixtures on Vulkan and DX12 where available. Match each backend against its own ordinary draw. Use a real opaque Bevy obstacle alongside the historical synthetic blocker.
- [x] Compare 0% with the actor absent and 100% with the opaque fixture. Require exact colour matches for equivalent controls. At 50%, compare against the linear midpoint over black, white and the rear agent. Report maximum channel error and inspect differences beyond the original one-byte result.
- [x] Repeat the 12 moving poses, crossing agent and authored alpha 0 and 192 controls. Inspect outline-only samples, boots, brim, hands and torso. Check scene depth stays unchanged during composition and that foreground geometry still wins. Save matched evidence under `target/voxel-rendering/<revision>/7c7b/`.

**Exit** — Explain every mismatch before accepting the images. Verify that thickness never increases the contribution of a single cloud.

**Results · working tree based on `f8f2f3d`.** The [headless replay](../../../crates/bevy_voxel_anim/src/render/surface/tests/parity.rs) uses the 7C.7A camera and verified vanilla inputs. It samples `running` at playback times 0/30 through 11/30 seconds, applying the clip’s 1.6× speed. On the RTX 5070 Ti all **519 raw RGBA pairs** matched byte for byte between Vulkan and DX12, including the optional motion sequences. The renderer itself is unchanged.

| Check | Result on both backends |
| --- | --- |
| 12 poses × five backgrounds | All 60 zero-opacity images matched the absent actor. All 60 full-opacity images matched the ordinary draw. Stored scene depth matched bit for bit at 0%, 50% and 100%. |
| Half opacity | Peak channel difference from the linear midpoint was one level on transparent, black, white and crossing-agent scenes. The rear agent reached two levels on 148 mixed pixels across the 12 poses. |
| Thickness and outlines | All 370,494 fully covered pixel observations across the isolated poses had alpha 127 at half opacity. The first pose included 1,773 solid outline pixels. Authored alpha 192 yielded 96 and 192 at half and full opacity. Zero yielded transparent black throughout. |
| Foreground | An unlit Bevy rectangle covered the same 4,118 pixels as the synthetic blocker at reverse-Z depth 0.9. Turning off tone mapping and dithering on the test camera preserved the original teal. The mesh stayed opaque at every setting. |

**Rounding investigation.** The midpoint calculation decodes two resolved sRGB8 images. The live pass blends against stored scene samples and writes sRGB8 again before resolving. All 148 two-level differences occurred in red at 3-to-1 sample boundaries. The only observed combinations of absent, full, expected half and actual half were `34/241/178/180` (60 pixels), `217/241/229/231` (62) and `119/255/202/204` (26). Resolving the observed solid half-colours for those sample combinations reproduces each within one level. The test permits two levels only at mixed owners in the two-character fixtures. Alpha and single-character comparisons retain a one-level limit.

The historical synthetic pass blended before storing the background. Its stills matched the new scene and crossing endpoints exactly. At 50% the historical and live images differed by at most two levels over the agents and one over white. The black, isolated and authored-alpha stills matched exactly. All 12 isolated poses matched the historical full and half alpha coverage. Frame inspection showed no internal build-up, trails or foreground leaks around the brim, hands, torso and boots.

**Local archive · 20 December 2026.** Vulkan and DX12 independently produced 519 captures each (245 pose controls, 270 motion frames and four alpha controls). Each resolved 512 × 512 RGBA8 image occupied 1 MiB. All 519 corresponding pairs matched byte for byte. The [lossless ZIP](../../../experiments/voxel-rendering/f8f2f3d/7c7b/surface-opacity.zip) retains all 1,038 original files under their backend names, including repeated frames. It also contains both SHA-256 manifests and render contexts. Full extraction reproduced every digest before removal of the loose RGBA files. All 147 preview PNGs and both WebPs remain unchanged.

The ZIP occupies 10.22 MiB (10,711,572 bytes), down from 1,038 MiB of raw captures. This archive is local and Git-ignored. Its SHA-256 is `3d2ef61ce4d2b431b0a402d83a638a967551d989d5d63af2e7be97cc23371aa3`. The [Vulkan](../../../experiments/voxel-rendering/f8f2f3d/7c7b/Vulkan.json) and [DX12](../../../experiments/voxel-rendering/f8f2f3d/7c7b/Dx12.json) manifests beside it allow [hash-first comparisons](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) without extraction.

To inspect the originals, restore into a fresh directory and check both sets.

```powershell
$archive = 'experiments/voxel-rendering/f8f2f3d/7c7b/surface-opacity.zip'
$restore = 'target/voxel-rendering/f8f2f3d/7c7b-restored'
if (Test-Path -LiteralPath $restore) { throw 'Choose a fresh restore directory' }
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne '3d2ef61ce4d2b431b0a402d83a638a967551d989d5d63af2e7be97cc23371aa3') { throw 'Unexpected archive' }
Expand-Archive -LiteralPath $archive -DestinationPath $restore
foreach ($backend in 'Vulkan', 'Dx12') {
    python -B .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py compare-captures "$restore/$backend.json" "$restore/$backend" --context "$restore/$backend.context.json"
    if ($LASTEXITCODE) { throw "Restore verification failed on $backend" }
}
```

**Replay.** Set `RWR_DIR` as in 7C.7B.2. Omit `RWR_SURFACE_OUTPUT` for assertions alone. For evidence, choose a fresh absolute output directory per run. Both backends can share its root.

```powershell
$env:RWR_SURFACE_OUTPUT = Join-Path $PWD 'target/voxel-rendering/f8f2f3d/7c7b-replay'
foreach ($backend in 'vulkan', 'dx12') {
    $env:WGPU_BACKEND = $backend
    cargo test --locked --workspace --lib -- render::surface render::startup_only_installs_requested_render_resources --include-ignored --skip render::surface::tests::cost --test-threads=1 --nocapture
    if ($LASTEXITCODE) { throw "Surface replay failed on $backend" }
}
```

Local lossless WebPs made with FFmpeg and `Convert-Sequence.ps1` show the [rear and crossing scenes](../../../target/voxel-rendering/f8f2f3d/7c7b/fade.webp) side by side at 30 FPS for 4.5 s and the [half-opacity poses over black and white](../../../target/voxel-rendering/f8f2f3d/7c7b/poses.webp) slowed to 10 FPS for inspection. The twelve focused checks passed per backend. Workspace formatting, locked all-target checks, both strict Clippy checks, 355 workspace tests (58 ignored) and ten separately run capture tests passed. Timing remains for 7C.7B.5.

###### 7C.7B.5 — Verify recovery and cost

- [x] Exercise cold pipeline preparation, missing bindings, unsupported MSAA, resize, minimisation, camera removal, model replacement and repeated enable/disable cycles. Confirm opaque fallback and automatic recovery without stale IDs, duplicate draws or a disappearing actor.
- [x] Verify the selected camera alone diverts the draw. Check an independent camera, F12 and an ordinary Photographrwr export. Run focused renderer tests, workspace formatting, locked checks and strict Clippy checks.
- [x] Use a release fixture to compare disabled, fully visible and half-opacity cases at matched settings. Record attachment allocations, steady and peak bytes, private draw and composite costs, the additional resolve and frame-time variation. Keep readback outside timings. Separate measured values from estimates and carry this baseline into 7C.7D.

**Recovery · working tree based on `4acd090`.** The [headless recovery tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/recovery.rs) check that the first frame with cold private pipelines still submits one ordinary draw. Withholding posed bindings specifically during the route decision restores the ordinary image byte for byte. Restoring them brings the same faded image back without another request. Five disable/enable cycles, replacing the model while its old draw is still requested, changing MSAA and resizing all preserve the expected route. The camera releases both attachments when disabled or removed. The independent camera and F12 capture marker retain ordinary rendering.

**Minimisation scope.** Tested an inactive camera and a zero-sized target headlessly. Neither retained the pair. Restoring the same unmodified image without a resize event left Bevy’s cached dimensions at zero. Recreating the image delivers the event and restores the original fade. Check native window minimise/restore in the viewer at 7C.7C. A host switching back to an unchanged offscreen target must also refresh camera sizing.

**Verification.** Fifteen focused checks passed per backend on Vulkan and DX12. Formatting, locked workspace all-target checks, both strict Clippy checks and 355 workspace tests passed (63 ignored). All ten separately run Photographrwr and F12 tests passed. The [ordinary Medium export](../../../target/voxel-rendering/4acd090/7c7b5/cowboy.png) matched the original 7C.7A PNG by SHA-256. Compare [the moving fade](../../../target/voxel-rendering/f8f2f3d/7c7b/fade.webp) and [the black and white controls](../../../target/voxel-rendering/f8f2f3d/7c7b/poses.webp) from 7C.7B.4.

**Release baseline for 7C.7D.** The [fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/cost.rs) uses one unfiltered vanilla pink cowboy paused at `running` time zero with the 7C.7A camera, 4× MSAA and Medium compute/direct. Only target size and aspect change between resolutions. No presentation, UI, screenshots or readback during wall timing. Each update verified the route and one voxel geometry draw. Full opacity still runs both private passes. The normal LAB BENCH command cannot request a fade yet.

Set `RWR_DIR` to the installation root. After building, run the comparison in four fresh processes with the GPU otherwise idle. Keep the [local reports](../../../target/voxel-rendering/4acd090/7c7b5) separate from the earlier image checks.

```powershell
cargo test --release --locked -p bevy_voxel_anim --lib --no-run
if ($LASTEXITCODE) { throw 'Release fixture build failed' }
foreach ($backend in 'vulkan', 'dx12', 'dx12', 'vulkan') {
    $env:WGPU_BACKEND = $backend
    cargo test --release --locked -p bevy_voxel_anim --lib -- render::surface::tests::cost --ignored --test-threads=1 --nocapture
    if ($LASTEXITCODE) { throw "Surface timing failed on $backend" }
}
```

**Wall time per headless update (ms).** Six orders per process balance each mode in each position. Warm up 120 updates per mode, then sample 360. Cells show median of block medians / median of block p95s across 12 blocks. Paired changes use the disabled block from the same round, so they can differ from subtracting the columns.

| RTX 5070 Ti | Disabled | Full | Half | Paired change full / half | Slower rounds full / half |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan 512 × 512 | 0.668 / 0.786 | 0.680 / 0.802 | 0.709 / 0.859 | +0.027 / +0.024 | 9 / 11 |
| Vulkan 1920 × 1080 | 0.684 / 0.831 | 0.715 / 0.863 | 0.675 / 0.826 | +0.031 / +0.013 | 11 / 7 |
| DX12 512 × 512 | 0.769 / 0.927 | 0.811 / 0.979 | 0.803 / 0.946 | +0.038 / +0.034 | 12 / 12 |
| DX12 1920 × 1080 | 0.768 / 0.924 | 0.811 / 0.973 | 0.812 / 0.988 | +0.048 / +0.047 | 12 / 12 |

**GPU timestamps (µs).** A separate Bevy diagnostics run collected 360 fresh measurements per enabled mode and size per process. The ranges cover both full and half opacity across repeats. The ownership pass replaces the ordinary character draw. The composite already includes its resolve. An additional empty load/store pass estimates resolve cost in isolation, including pass overhead and possible cache reuse. Do not add that column to the preceding ones.

| Backend and target | Ownership median / p95 | Composite median / p95 | Isolated resolve median / p95 |
| --- | ---: | ---: | ---: |
| Vulkan 512 × 512 | 14.8 / 15.1 | 13.3 / 13.3 | 4.9 / 5.1 |
| Vulkan 1920 × 1080 | 38.9 / 39.4 | 54.5 / 55.0 | 11.3 / 11.5 |
| DX12 512 × 512 | 13.3–13.6 / 14.3 | 14.1–14.3 / 14.3–14.6 | 5.1 / 5.1 |
| DX12 1920 × 1080 | 35.3 / 35.6 | 55.3 / 55.8 | 12.0 / 12.3 |

The two active passes together took about 91–93 µs at 1080p. That is their gross GPU time. The smaller wall-time deltas include overlap and normal timing noise. Vulkan half-opacity at 1080p was especially variable. These results do not predict displayed FPS or High’s cost.

**Allocation evidence.** The frame fixture observed zero pairs while disabled and one stable pair per enabled block. Switching directly between full and half reused both IDs. Each resolution used five distinct pairs over six rounds per process as the effect was repeatedly disabled and enabled. Each pair stores 32 bytes per pixel across two four-sample 32-bit textures. The logical steady and fixed-size peak payload is 8 MiB at 512 × 512 or 63.28 MiB at 1080p, plus a 16-byte parameter buffer. An enabled resize that creates the replacement before releasing the old pair can temporarily hold 71.28 MiB combined. These are calculated payloads. Driver allocation, alignment, deferred GPU releases and physical VRAM peaks were not measured.

**Review before 7C.7C approved** — Keep the renderer and expose the effect through a reusable plugin component. The viewer owns timing, presets and controls. Start with Medium compute/direct in single view. Keep F12, CLI exports and timed runs unchanged.

##### 7C.7C — Preview and reverse the effect

- [x] **7C.7C.1 — Plugin API and shader.** Target one character per camera. Apply uniform opacity or a smooth band to the winner's posed local Y, including outlines. Reuse compute skinning and immutable points. Test endpoints, intermediate coverage, invalid requests and ordinary rendering with the component removed.
- [x] **7C.7C.2 — Viewer state and timing.** Start off. Scrub either mode and reverse mid-transition without jumping, even with playback paused. Compare the [two- and five-second presets](#7c3--fade-the-winning-surface). Default to five seconds, easing for 250 ms at each end. For the cowboy use Y limits 0–55, a 3× band and six units of padding.
- [x] **7C.7C.3 — Controls.** Open a Feathers panel with F8 or a Special button. Include mode, manual slider, fade in/out, duration, width, padding, easing and Off/reset. Share keyboard and widget actions and update both locales.
- [x] **7C.7C.4 — Recovery.** Reset on model changes. Test view switches, resize, minimise/restore, resource release and fallback. Leave automatic reveals for a separate opt-in experiment respecting reduced motion.
- [x] **7C.7C.5 — User review.** Inspect endpoints, reversal, moving and paused poses with `cargo dev -- view soldier_cowboy_pink -a running --graphics medium`. Check native window minimise/restore with the panel open. Agree on tuning before High integration.

###### 7C.7C.1 — Plugin verification

Working tree based on `edf2eaa`. Attach [`VoxelSurfaceOpacity`](../../../crates/bevy_voxel_anim/src/components.rs) to a full-viewport 4× MSAA compute/direct camera and supply the character root. Remove it for ordinary drawing. The host supplies progress. The [composite](../../../crates/bevy_animated_pointclouds/src/surface_composite.wesl) reuses the posed centre buffer and distinguishes its range from the immutable point page. The parameter block grew from 16 to 32 bytes. No extra textures or point copies. The cowboy preset uses a width of 165 local units and moves the leading edge from −6 to 226.

On the RTX 5070 Ti, the [7C.7B replay command](#7c7b4--verify-image-parity) passed 17 focused checks per backend on Vulkan and DX12. The new [arm test](../../../crates/bevy_voxel_anim/src/render/surface/tests/composite.rs) translated the root, bent the arm and checked the two endpoints and expected alpha from all four winning samples at halfway, including outlines. The [uniform fade controls](#7c7b4--verify-image-parity) matched 519/519 hashes per backend with `compare-captures`. [Local logs, contexts and reports](../../../experiments/voxel-rendering/edf2eaa/7c7c1) retain the results. Temporary candidate images were discarded. The original manifests omit some settings and source hashes.

`cargo fmt --all --check`, locked workspace all-target checks, both strict Clippy checks, `cargo test --workspace --locked` and `cargo doc -p bevy_voxel_anim --no-deps --locked` passed. No viewer controls or timing changes yet. The 7C.7B.5 cost measurements predate the new bindings.

###### 7C.7C.2 — Viewer timing verification

Working tree based on `e5f1304`. The [viewer preview](../../../src/plugins/viewer/opacity.rs) starts off. It accepts `OpacityAction` messages for the selected character or embedded demo in single view on Medium compute/direct. From Off, Fade In starts hidden and Fade Out starts visible. Scrubbing holds the requested opacity or sweep progress. Reversing follows the same curve back. Off removes the camera component and restores the five-second sweep with fixed Y limits 0–55, 165 units of width and six units of padding.

The [timing tests](../../../src/plugins/viewer/opacity/tests.rs) compare both presets in 25 ms steps. After the first 250 ms of acceleration, a two-second reveal reaches 7.14% and a five-second reveal reaches 2.63%. Both reach 50% halfway through and decelerate over the last 250 ms. The slider uses the inverse curve so changing duration or easing preserves the displayed fraction. A paused embedded character reached half progress after 2.5 s of real time on the viewer camera alone.

All six `cargo test --locked -p animatrwr --lib plugins::viewer::opacity` tests passed. `cargo test --workspace --locked` passed 362 tests with 64 ignored. Formatting, the locked workspace all-target check, both strict Clippy checks and `cargo doc -p animatrwr --no-deps --locked` passed. These tests exercise viewer state and camera components without GPU readback. F8 and visual review follow in 7C.7C.3–5.

###### 7C.7C.3 — Viewer controls

Working tree based on `feca10a`. In single view with Medium compute/direct requested, F8 and the Special button share one [Enhanced Input action](../../../src/plugins/viewer/input.rs). The [Feathers panel](../../../src/plugins/viewer/ui/tools/menu/opacity.rs) opens on the right with focus on Reveal. Tab moves between controls. Arrow keys adjust the selected slider. Closing with F8, Esc or Close leaves the preview running. Off / reset restores normal drawing and all defaults.

| Control | Range | Keyboard step |
| --- | --- | --- |
| Reveal | 0–100% | 1 percentage point |
| Duration | 1–10 s | 0.5 s |
| Easing at each end | 0–500 ms | 25 ms |
| Sweep width | 0.5–5× reference height | 0.1× |
| Sweep padding | 0–20 local units | 1 unit |

Uniform disables both sweep settings. The [windowless tests](../../../src/plugins/viewer/ui/tools/menu/opacity/tests.rs) exercise F8, Special, both locales, F1 help, camera state, mode changes, automatic progress, reversal, reset and dismissal. They also check exclusion from LAB BENCH and other render paths. Device fallback, window recovery and visual review remain for 7C.7C.4–5.

`cargo test -p animatrwr --lib --locked ui::tools::menu::opacity` passed all three panel tests. `cargo test --workspace --locked` passed 365 tests with 64 ignored. Formatting, the locked workspace all-target check, both strict Clippy checks and `cargo doc -p animatrwr --no-deps --locked` passed. The user confirmed the controls worked in `cargo dev` on 20 December 2026.

###### 7C.7C.4 — Preview recovery

Working tree based on `0ae0377`. A [viewer regression test](../../../src/plugins/viewer/ui/tools/menu/opacity/tests.rs) reproduced a two-second duration surviving a model switch before the first fade. The [preview](../../../src/plugins/viewer/opacity.rs) now remembers which character owns the settings independently of the camera effect. A replacement clears the previous settings and any queued input for that character. Pausing keeps the held fraction. Switching models or entering LAB BENCH resets the preview. Returning to single view leaves the new character fully visible. Automatic reveals remain deferred.

The [GPU recovery tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/recovery.rs) and [attachment lifetime test](../../../crates/bevy_voxel_anim/src/render/surface/tests.rs) passed on Vulkan and DX12. Simulating unavailable surface formats by setting the device limit for these attachments to zero released the pair and reproduced the ordinary image byte for byte. Restoring support reproduced the same held sweep. The checks also cover missing bindings, an inactive camera, a zero-sized target, resize, unsupported MSAA, frozen capture, replacement and repeated removal. They verify release of renderer-owned resources. Physical VRAM reclamation was not measured.

The open panel held the same slider and 35% sweep through 800 × 600 → 960 × 540 → zero-sized target → 800 × 600 on the RTX 5070 Ti with both backends. This test uses the embedded demo and recreates the offscreen image on restore. It simulates minimisation without opening a native window. Six GPU tests passed per backend.

```powershell
cargo test --locked -p animatrwr --lib opacity
foreach ($backend in 'vulkan', 'dx12') {
    $env:WGPU_BACKEND = $backend
    cargo test --locked --workspace --lib -- render::surface::tests::recovery render::surface::tests::headless_surface_lifetime --ignored --test-threads=1
    cargo test --locked -p animatrwr --lib open_opacity_panel -- --ignored --test-threads=1
}
```

All 11 focused viewer tests passed. `cargo test --workspace --locked` passed 367 tests with 66 ignored by default. Formatting, the locked workspace all-target check and both strict Clippy checks passed.

##### 7C.7D — Verify High and measure cost

**Approved direction · A → C.** Start with hardware rasterisation and depth testing inside each character, followed by compute composition across characters. Later compare fully tiled compute rasterisation against the same reference. [Plan 35](plan_00035_surface_storage.md) owns the storage experiments. Keep current High as the opaque baseline and Medium compute/direct as the single-character fade reference.

- [x] **7C.7D.1 · Reference.** Give two instances independent full-viewport 4× MSAA owner/depth pairs. Use the [two-ghost cases](plan_00035_surface_storage.md#stage-2--establish-the-overlap-reference) to establish expected winners and colours independently of GPU composition. Include intersecting limbs, outline-only samples and a wall between the characters.
- [x] **7C.7D.2 · Compute composition.** For each sample, reject each winner behind Bevy's opaque depth, evaluate its point alpha and effect, then blend the surviving winners in depth order in linear colour. Preserve the four samples through composition. A zero-alpha winner reveals the next character while hiding its own interior. Verify against D.1 before packing surfaces.
- [x] **7C.7D.3 · Hardware atlas.** Pack projected character bounds into independent regions of shared owner/depth attachments. Compare sample ownership, depth and colour against D.1–2. Exercise clipping, outline padding, resize and capacity limits.
- [x] **7C.7D.4 · All visible instances.** Route every character surviving view culling through the trial, with an opacity multiplier of 1 by default. No CPU list of fading characters. Avoid duplicate opaque draws and cross-character rejection by High's shared visibility pass. Preserve instance identity across indirect runs and shared poses.
- [x] **7C.7D.5 · Optimisation.** Measure single-winner samples and early termination at full opacity. Compare unfiltered input with safe within-character compaction. Use atlas occupancy and overlap to guide [sparse tiled storage](plan_00035_surface_storage.md#stage-3--prototype-sparse-tiled-independent-surfaces). Keep the exact reference available.
- [x] **7C.7D.6 · Review.** Compare current High, Medium indirect and the trial on Vulkan and DX12 at matched release settings. Record opaque parity, overlapping fades, passes, GPU time and peak memory for single view and grids. Check warm-up, bypass, view switches, model replacement, resize and F12. Share evidence with [Plan 33](plan_00033_screen_space_outlines.md#stage-2--capture-a-reusable-surface) and [Plan 25](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency).

**Review points** — Review the two-character result after D.2 before introducing the atlas. Review cost and correctness after D.6 before changing High defaults or implementing the fully compute-based path.

###### 7C.7D.1 results

Based on `72092df`. The [headless fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap.rs) uses two synchronised 256 × 256 views, each with its own 4× MSAA owner/depth pair. Render layers isolate two instances of the same paused arm asset. Both cameras see the opaque green wall. Hardware selects each instance's surface. The CPU uses the recorded sample depths to calculate expected linear colour over the wall. Equal depths favour the later instance in the fixed input order.

On the RTX 5070 Ti, Vulkan and DX12 both found **98 pixels** where the nearest red or blue surface changed between samples, **7,259 samples** with two outlines and **5,700 samples** with two thin tips. The crossing count requires a depth difference above 0.000001 to exclude near ties. This threshold only selects test evidence. Two half-opacity surfaces contributed 50% front, 25% rear and 25% wall. Moving the wall between them removed the rear contribution without changing either private raster. Reversing the camera reversed instance order.

Run in separate processes with `WGPU_BACKEND=vulkan` and `WGPU_BACKEND=dx12` using `cargo test --locked -p bevy_voxel_anim --lib surface::tests::overlap -- --include-ignored --test-threads=1 --nocapture`. Both tests passed on each backend. The plugin library suite passed 73 tests with 37 ignored. All 11 headless surface checks independent of installed content and timing passed separately. Workspace formatting and strict all-target plugin Clippy passed.

This fixture uses Medium compute/direct for ownership. D.2 still needs to verify GPU composition against the reference. No change to live High, compaction or viewer controls.

###### 7C.7D.2 results

Based on `750105d`. The [headless trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.rs) sets the existing single-view effects to zero so the hardware still captures both private surfaces and leaves the wall visible. The [compute shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl) reads both winners, Bevy's opaque depth, pooled point colours and posed centres. It produces a premultiplied overlay per sample. A masked fullscreen draw blends that overlay into the stored scene colour before hardware resolve. This avoids sampling the attachment-only MSAA colour texture.

**Results · RTX 5070 Ti.** Vulkan and DX12 each checked 3,407,872 samples across ten arm cases and three vanilla poses at 256 × 256 with 4× MSAA. All owner IDs and depths matched the independent readback exactly. The largest absolute linear RGBA difference was 0.00000030. Cases include zero and partial point alpha, outline alpha, depth ties, camera reversal, an intervening wall and opposite height sweeps on the pink cowboy and female agent.

Arm images differed from the CPU prediction by at most one sRGB level. In the last vanilla pose 16 green values differed by three levels on each backend. Only green carries the wall colour. Those values matched within one level when the reference rounded the destination blend factor to 8 bits. This is consistent with quantisation, without establishing the hardware's exact arithmetic. Keep the linear comparison independent and require the additional green check for differences above two levels.

**Review captures.** The three raw RGBA8 images matched byte for byte across backends. The wall is deliberately green to expose residual transmission. The agent moves from behind the cowboy to in front while fading away. The cowboy fades in.

| Pose | SHA-256 of raw RGBA8 on both backends |
| --- | --- |
| [Agent behind](../../../target/voxel-rendering/750105d/7c7d2/agent-behind.png) | `3CD6D5894714093E22F25ACEBBB9C2345E8796BD776A07108252D8447BB45209` |
| [Crossing](../../../target/voxel-rendering/750105d/7c7d2/crossing.png) | `9472262E3A87185AB5AD6A62C2096DEDACDB9FB322C8AD31817C60B41F3B96C3` |
| [Agent ahead](../../../target/voxel-rendering/750105d/7c7d2/agent-ahead.png) | `EA0BFCC877FA1756F00CF0A751E156B66C36AB28B24C5B9CC1FE5726400275F3` |

Repeat the D.1 command with `RWR_DIR` pointing at the installed game. Set `RWR_SURFACE_OUTPUT` to a fresh absolute directory for optional `<backend>/overlap/*.rgba` files. All four overlap tests passed on both backends. The plugin suite passed 73 tests with 39 ignored by default. Eleven additional headless surface tests, workspace formatting and strict all-target plugin Clippy passed.

**Review approved.** Carry the two-instance reference and diagnostic readback into D.3. The viewer still uses the existing renderer. Performance, atlas packing, compacted indices and mixed point layouts remain unverified.

###### 7C.7D.3 results

Based on `6c0a8d1`. The [atlas fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/atlas.rs) projects posed bone bounds with the wider billboard extent, adds a one-pixel guard and clips to the viewport. A near-plane crossing reserves the full view for that instance. The smaller of two horizontal and vertical layouts wins. Capacity overflow keeps both dense pairs for one ordered composition.

**Keep the original projection.** Adjusting clip XY in a separate vertex shader changed the agent's winning ID from 2511 to 2593 at pixel 20137, sample 3. Instead, translate the hardware viewport by whole pixels and scissor each allocation. This reuses the [original indexed draw](../../../crates/bevy_animated_pointclouds/src/render/surface/ownership.rs) twice in one ownership pass. The [compositor](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl) maps each sample into both rectangles, treating coordinates outside each rectangle as empty.

**Verification.** Repeated the D.2 commands on the RTX 5070 Ti. Six overlap tests passed on each of Vulkan and DX12. Dense and packed paths matched every owner ID and depth bit, met the same CPU linear RGBA checks and produced byte-identical resolved images. All six vanilla outputs matched the three approved hashes above. Extra cases covered wider clipped outlines, 256 × 256 → 192 × 137 → 256 × 256, the near plane, checked arithmetic and forced capacity failure. Workspace formatting, strict all-target plugin Clippy, 74 plugin tests and 11 additional headless surface checks passed.

See [Plan 35 for storage measurements](plan_00035_surface_storage.md#two-instance-atlas-results). The atlas is test-only and allocated per trial. The reference textures remain live for comparison. D.4 needs an allocation policy for many instances, including an exact overflow path and stable ordering across pages. The experiment makes no claim about live GPU memory or frame rate.

###### 7C.7D.4 results

Based on `a2bbd98`. The [headless High trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) checks every indirect member against the camera's opaque phase and character row before taking the complete view. It bypasses shared compaction and duplicate opaque draws. Hardware rasterises the full points of each visible instance using the existing posed centres. Each instance supplies its own effect, defaulting to multiplier 1. The route never tests opacity.

**Grid finding.** The D.3 integer viewport shift changed three pixels on the distant vanilla grid on Vulkan, with a maximum channel difference of 123. Drawing each instance at its original viewport coordinates removed all three differences. The retained reference packs disjoint screen rectangles together and reuses one screen-aligned pair across passes. The [compute shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) gathers independent winners before clearing each page, rejects winners behind scene depth and orders the remaining contributions per sample. Ties follow the original draw order. See [Plan 35](plan_00035_surface_storage.md#screen-aligned-pages) for storage and occupancy.

**RTX 5070 Ti · Vulkan and DX12 · 256 × 256 · 4× MSAA.** Both opaque fixtures matched their ordinary compacted High images byte for byte on each backend. Reversing page execution preserved mixed-opacity output exactly.

- Four overlapping arms used three indirect runs and four pages. Two shared a pose and model. The centre sample gave premultiplied RGBA `(0.5, 0.125, 0.25, 0.875)` with three half-opacity winners and a fourth at zero. Checked equal depths, an offscreen fifth instance and removal of the front arm by culling.
- All 266 vanilla characters in a fixed 19 × 14 grid at the start of `running` used three pages. The mixed case gave every other character half opacity. Only 24.5% of the reserved sample records contained a winner.

Repeated the D.1 overlap command with `RWR_DIR` set. All nine tests passed on each backend. Workspace formatting, strict all-target plugin Clippy, 75 plugin library tests and 11 additional headless surface checks passed.

**Limits.** This is a single-view, original-colour correctness fixture. The test harness runs composition after the headless frame and reads it back. It rejects oversized scratch allocations. Live High, Auto and F12 remain unchanged. D.5 should retain this reference while measuring single-winner frequency and safe compaction. D.6 owns release timings, live integration checks and fallback review.

###### 7C.7D.5 results

Based on `85fd40c`. The [trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) now runs D.4 and the candidate on the same frame. High's existing visibility and compaction kernels work on one screen-aligned page at a time. Rectangles on a page are disjoint and each page starts with clear depth, so an overlapping character cannot mask another. Each scissored draw uses its own indirect command and the original point remap. Keep the 16 px cutoff.

The [compositor](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) avoids linked-list writes for a single winner. For overlap it starts the far-to-near blend at the nearest exactly opaque winner, preserving later depth ties and all translucent layers in front. This saves blends only. Every candidate still needs a depth check and overlaps still need ordering.

**Work counts · RTX 5070 Ti · 256 × 256 · 4× MSAA.** Vulkan and DX12 agreed. Single winners count covered samples after the scene-depth test. A point survives if either its main or outline layer might contribute.

| Case | Points drawn / input | Single / covered samples | Blends skipped / reference |
| --- | ---: | ---: | ---: |
| 266 models, opaque | 45,333 / 562,442 | 41,783 / 41,784 | 1 / 41,785 |
| Same grid, alternating half opacity | 45,333 / 562,442 | 41,783 / 41,784 | 0 / 41,785 |
| Four close arms, opaque | 116 / 116 | 47,143 / 104,315 | 141,037 / 245,352 |
| Four close arms, mixed translucent | 116 / 116 | 47,143 / 104,315 | 0 / 245,352 |
| Distant arms, opaque middle | 44 / 116 | 219 / 2,299 | 3,871 / 8,250 |
| Distant arms, middle one float step below 1 | 44 / 116 | 219 / 2,299 | 0 / 8,250 |

The [audit](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) matched every occupied sample's original point/layer ID, depth, colour and alpha. Coverage and linear RGBA matched bit for bit after composition. At the centre of the distant arms, the opaque middle hid two rear contributions while preserving the half-opacity front. At `1.0_f32.next_down()` the rear green contribution remained visible numerically.

**Verification.** With `RWR_DIR` set, repeated the D.1 overlap command on Vulkan and DX12. All nine tests passed on each. Workspace formatting, strict all-target plugin Clippy, 75 library tests and 11 additional headless surface checks passed. The viewer and live High path are unchanged.

**D.6 handover.** Use release builds with the reference replay, readback and counters disabled for timing. Measure the cost of page clears, temporary remaps, individual scissored draws and the full-view rectangle scan. The 91.9% reduction in submitted grid points is relative to the unfiltered D.4 trial at this resolution. It establishes neither a speedup nor an advantage over current High. [Plan 35's tile counts](plan_00035_surface_storage.md#tile-estimates-from-the-hardware-reference) favour testing a candidate directory with clipped storage before paying for whole tile layers.

###### 7C.7D.6 results

Based on `bd5a684`. [Release comparison](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) with the D.5 cameras and installed vanilla assets.

- [x] Separate the optimised trial from reference replay, diagnostic counters and readback. Run it inside Bevy's camera schedule after the main pass. Cache the projected rectangles for stationary poses only.
- [x] Measure matched Medium indirect, High and trial costs on Vulkan and DX12.
- [x] Compare resolved images, independent overlaps, transitions and capture isolation.
- [x] Share results with Plans 25, 33 and 35.
- [x] Agree on the next experiment before changing any defaults. D.6 accepted as the fixed reference for Plan 35 Stage 3A.

**Correctness.** On both backends the scheduled trial matched Medium indirect and High byte for byte on all six opaque views per backend. Half opacity changed every case. The separate D.1–5 cases confirmed independent overlapping layers, scene-depth rejection, zero-alpha self-occlusion and stable ties. The trial now declines unsupported MSAA. Tested switching from 4× to off and back, switching cameras, replacing the cowboy draw, restoring the original image and resizing between 256² and 512². This is a fixed-layout test fixture. It does not implement live scene invalidation or route F12 into the trial.

**Checks.** Passed `cargo fmt --all --check`, strict locked all-target plugin Clippy and 75 default plugin tests. Per backend, 17 ignored surface tests covered ownership, recovery and overlap, plus two new `visible::review` correctness checks and five existing `f12_preserves` tests on the normal capture paths. Used separate test-profile GPU checks for correctness and 108 release processes for the accepted timing series. No viewer or CLI behaviour changed.

**Recommendation for review.** Keep the trial as a correctness reference. Current High wins every comparison with the opaque trial. At 512² on the full grid, the trial takes 4.6× High’s measured GPU time on Vulkan and 4.7× on DX12. Switching to half opacity on alternating characters changes little. The expense comes largely from preparing and traversing independent surfaces even when every winner is opaque.

On the 512² full grid, gather and rectangle scanning together account for about 73% of measured GPU time on both backends. The 266 scissored draws and attachment clears together take only 0.075–0.082 ms. Reducing the view to 42 characters brings gather down to about 0.1 ms. For one cowboy, visibility and remapping alone account for over 80% at 512². The experiment does not establish the cause of the larger DX12 wall intervals.

Try [batched gathering and a tile directory](plan_00035_surface_storage.md#stage-3--prototype-sparse-tiled-independent-surfaces) independently before replacing hardware rasterisation. Preserve compact clipped storage. [Plan 25](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) and [Plan 33](plan_00033_screen_space_outlines.md#stage-2--capture-a-reusable-surface) share the same sample reference.

**Method.** RTX 5070 Ti, RGBA8 sRGB, 4× MSAA, 16 px cutoff. Pause `running` at zero on the pink cowboy (camera Z 100) and the 19 × 14 vanilla grid (Z 1,250 or 375). The partial view keeps 42 of 266 characters. The trial starts from warmed High and diverts one complete camera. All three paths use the same posed centres. Charge the trial for visibility, remaps, owner/depth clears, rasterisation, gathering, ordering, blending and the second resolve. Exclude CPU rectangle layout and persistent allocation setup. Rebuild page remaps, individual gather bindings and winners every frame.

Build the test executable with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run`. Run its `review::surface_cost --ignored --test-threads=1 --nocapture` with `RWR_DIR` pointing at the installation. Use a fresh process for each combination. Exclude the first partial series, which overlapped GPU regression checks. Use its isolated repeat under `isolated/`. Logs stay under `target/d6-surface-bd5a684/`.

| Setting | Values |
| --- | --- |
| `WGPU_BACKEND` | `vulkan`, `dx12` |
| `RWR_SURFACE_PATH` | `medium` (compute indirect), `high` (compacted indirect), `trial` |
| `RWR_SURFACE_GRID` | unset for cowboy, `1` for full grid, `partial` for closer grid |
| `RWR_SURFACE_GPU` | unset for wall time and subsequent allocator sampling, `1` for GPU timestamps |

Rotate path order over three rounds. Each process tests 256² then 512². At each size the trial also repeats at half opacity for every other character, starting with the first. Warm 60 updates then measure 120. Report the median of three medians and the median of three p95s. GPU time sums same-frame opaque and additional voxel spans, excluding unrelated engine work. Wall time measures headless `App::update` throughput with queries disabled. GPU and CPU can overlap. Neither metric predicts displayed FPS.

**Pass accounting.** Medium indirect submits the grid in the main opaque pass. High adds a scratch clear and two compute passes (depth and mask dispatches together, then scan and remap). The trial repeats those steps per page, adds a cleared scissored owner/depth pass and a gather pass per page, then one compute scan across all rectangles and one fullscreen sample-masked blend. One page handles the cowboy or closer grid. The full grid needs three at 256² and two at 512². Across pages each visible character still needs its own indexed draw and gather dispatch.

**GPU time in ms · median (p95).** Scene labels give backend, visible characters and square viewport size. Mixed opacity uses the trial alone. Medium indirect and current High are opaque controls.

| Scene | Medium indirect | High | Trial opaque | Trial mixed |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · 1 · 256² | 0.006 (0.006) | 0.159 (0.160) | 0.206 (0.210) | 0.207 (0.210) |
| DX12 · 1 · 256² | 0.007 (0.007) | 0.194 (0.197) | 0.236 (0.239) | 0.236 (0.238) |
| Vulkan · 1 · 512² | 0.011 (0.011) | 0.486 (0.489) | 0.587 (0.675) | 0.618 (0.788) |
| DX12 · 1 · 512² | 0.012 (0.013) | 0.653 (0.662) | 0.757 (0.845) | 0.783 (0.941) |
| Vulkan · 266 · 256² | 0.497 (0.498) | 0.183 (0.185) | 0.856 (0.980) | 0.843 (0.973) |
| DX12 · 266 · 256² | 0.498 (0.499) | 0.219 (0.227) | 1.019 (1.037) | 1.020 (1.039) |
| Vulkan · 266 · 512² | 0.313 (0.315) | 0.284 (0.287) | 1.310 (1.319) | 1.360 (1.410) |
| DX12 · 266 · 512² | 0.314 (0.316) | 0.323 (0.326) | 1.515 (1.534) | 1.527 (1.536) |
| Vulkan · 42 · 256² | 0.045 (0.046) | 0.086 (0.088) | 0.217 (0.226) | 0.218 (0.228) |
| DX12 · 42 · 256² | 0.045 (0.046) | 0.098 (0.100) | 0.220 (0.252) | 0.218 (0.239) |
| Vulkan · 42 · 512² | 0.077 (0.078) | 0.219 (0.223) | 0.457 (0.519) | 0.443 (0.525) |
| DX12 · 42 · 512² | 0.074 (0.077) | 0.264 (0.270) | 0.617 (0.661) | 0.616 (0.662) |

<details>
<summary>GPU breakdown, wall time and memory</summary>

**Opaque trial GPU spans in ms.** Sum page medians per column. These need not add up to the median of same-frame totals above. Compaction includes scratch clear and temporary point remaps. Raster includes attachment clears and scissored draws. Gather includes the individual dispatches. Blend includes resolve.

| Scene | Compact | Raster | Gather | Rectangle scan | Blend |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · 1 · 256² | 0.157 | 0.009 | 0.009 | 0.019 | 0.012 |
| DX12 · 1 · 256² | 0.193 | 0.012 | 0.004 | 0.012 | 0.015 |
| Vulkan · 1 · 512² | 0.482 | 0.012 | 0.017 | 0.045 | 0.030 |
| DX12 · 1 · 512² | 0.650 | 0.015 | 0.009 | 0.049 | 0.034 |
| Vulkan · 266 · 256² | 0.208 | 0.042 | 0.472 | 0.120 | 0.013 |
| DX12 · 266 · 256² | 0.234 | 0.056 | 0.503 | 0.205 | 0.015 |
| Vulkan · 266 · 512² | 0.251 | 0.075 | 0.573 | 0.377 | 0.034 |
| DX12 · 266 · 512² | 0.290 | 0.082 | 0.498 | 0.612 | 0.034 |
| Vulkan · 42 · 256² | 0.075 | 0.018 | 0.077 | 0.033 | 0.013 |
| DX12 · 42 · 256² | 0.083 | 0.022 | 0.063 | 0.036 | 0.015 |
| Vulkan · 42 · 512² | 0.196 | 0.032 | 0.101 | 0.093 | 0.033 |
| DX12 · 42 · 512² | 0.238 | 0.035 | 0.092 | 0.216 | 0.037 |

**Wall time and memory.** Each cell lists Medium indirect / High / opaque trial / mixed trial. Sample wgpu’s `total_allocated_bytes` after each of 16 additional updates per round. Report the highest observed allocation across rounds in decimal MB. This includes the headless app, in-flight buffers, any storage retained from warm-up and the trial’s 32-byte output stride. It does not measure driver residency, CPU working set or an absolute peak between samples.

| Scene | Median ms | p95 ms | Peak allocated MB |
| --- | ---: | ---: | ---: |
| Vulkan · 1 · 256² | 0.59 / 0.65 / 0.71 / 0.71 | 0.79 / 0.75 / 0.89 / 0.90 | 52.9 / 54.0 / 66.4 / 66.4 |
| DX12 · 1 · 256² | 0.79 / 0.85 / 0.94 / 0.95 | 1.11 / 1.14 / 1.24 / 1.37 | 78.9 / 80.5 / 100.1 / 100.0 |
| Vulkan · 1 · 512² | 0.61 / 0.67 / 0.72 / 0.72 | 0.78 / 0.85 / 0.98 / 0.93 | 61.5 / 66.7 / 117.5 / 122.6 |
| DX12 · 1 · 512² | 0.78 / 0.86 / 0.99 / 0.97 | 1.07 / 1.17 / 1.36 / 1.42 | 77.1 / 84.5 / 141.6 / 141.4 |
| Vulkan · 266 · 256² | 0.83 / 0.88 / 2.46 / 2.51 | 1.06 / 1.11 / 3.18 / 3.13 | 67.1 / 70.5 / 93.5 / 93.5 |
| DX12 · 266 · 256² | 1.02 / 1.08 / 5.13 / 4.76 | 1.33 / 1.42 / 6.66 / 5.94 | 92.1 / 95.9 / 167.4 / 165.8 |
| Vulkan · 266 · 512² | 0.84 / 0.87 / 2.44 / 2.65 | 1.07 / 1.09 / 3.03 / 3.24 | 75.8 / 82.3 / 142.4 / 142.4 |
| DX12 · 266 · 512² | 1.01 / 1.09 / 4.57 / 4.58 | 1.38 / 1.53 / 5.51 / 5.46 | 90.6 / 98.0 / 203.7 / 201.9 |
| Vulkan · 42 · 256² | 0.80 / 0.83 / 1.11 / 1.12 | 1.02 / 1.12 / 1.53 / 1.44 | 67.1 / 70.5 / 85.0 / 85.0 |
| DX12 · 42 · 256² | 0.98 / 1.04 / 1.66 / 1.63 | 1.35 / 1.47 / 2.38 / 2.25 | 92.1 / 95.9 / 124.2 / 123.5 |
| Vulkan · 42 · 512² | 0.79 / 0.83 / 1.11 / 1.10 | 1.05 / 1.09 / 1.46 / 1.41 | 75.8 / 82.2 / 135.2 / 135.2 |
| DX12 · 42 · 512² | 0.96 / 1.05 / 1.63 / 1.67 | 1.31 / 1.46 / 2.34 / 2.33 | 90.6 / 98.0 / 162.3 / 162.0 |

</details>

**Camera colour follow-up.** The [stock Bevy control](plan_00035_surface_storage.md#sampleable-camera-colour) reproduced the DX12 sRGB discrepancy without voxel draws. Medium and High now use [native blending into a linear camera target](../plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Keep D.6 timings tied to their original format. Track the [DX12 GPU-counted submission issue](#d2--verify-coverage-and-image-parity) independently.

**[Plan 35 · Checkpoint B](plan_00035_surface_storage.md#5d--review) approved.** Use direct hardware winner draws into independent sparse storage for further trials, with A for single characters, B2 for grids, 4× MSAA and 32-bit ownership. Prioritise [8-byte winners](plan_00035_surface_storage.md#7a--layout-and-decode) before increasing memory budgets. Compare against the 16-byte path with [bounded verification and sparse replay](plan_00035_surface_storage.md#6c--recovery). Keep allocation internal and viewer defaults unchanged. [Mixed transparent mesh ordering](plan_00037_unified_transparency.md) remains unresolved.

##### 7C.7E — Near-camera surface fade

[Plan 39](plan_00039_compute_camera_fade.md#39a--retain-the-existing-fade) records the approved rollout across profiles. High and Ultra can each fade one partial actor natively. Low and experimental GPU-built indirect draws use [ordered dithering](plan_00039_compute_camera_fade.md#39b--add-ordered-dithering). See [Plan 41](../plan_00041_smooth_gpu_indirect_and_model_fades.md) for further work.

**Decision · Option D, uniform capsule fade.** Compute one proximity factor for each character and camera. Fade the entire character and its outlines together. Preserve close inspection in single view and unrestricted flight in LAB BENCH. Keep the existing near plane, movement limits and independent 16 px visibility cutoff.

**Why change course?** The [Plan 25 flight](plan_00025_compute_rasterisation.md#stage-5-results) tested the previous per-voxel approach at 2, 5 and 8 units. A pink patch reappeared over the panda after the foreground had cleared. A capsule keeps the factor stable when clipping changes which voxel wins. Retain the old calculation only as a comparison. Skip the centre-only trial and leave per-voxel effects such as the height sweep available independently.

- [x] **Define the capsule.** Start with a stable vertical segment in character-local space, from the lower body towards the head. Derive endpoints from the reference body dimensions once and transform with the character root. Keep swinging limbs and frame-by-frame bounds out of the calculation. Check the fit on short, tall, crouched and non-humanoid models before choosing defaults.
- [x] **Evaluate once per view.** Find the closest point on the finite segment to the camera, clamping to either endpoint beyond the segment. A zero-length segment reduces to a sphere. Let `d` be the world-space distance to this closest point. Trial `smoothstep(12.5, 25, d)` with an invisible capsule of radius 12.5 and a 12.5-unit transition beyond it. At 12.5, 18.75 and 25 units the factor is 0%, 50% and 100%. Measure from the centre line without subtracting the radius again. These are tuning values.
- [x] **Reuse uniform surface opacity.** Keep the factor per view so a second camera can see the same character at full opacity. Resolve self-occlusion as usual, then multiply the winning surface’s existing alpha by the factor once in linear composition. Apply the same factor to its outline. Preserve authored alpha, manual fades and the boots-to-hat sweep. Do not also apply the old proximity curve.
- [x] **Route before drawing.** At zero, skip the character’s colour, depth, outline and occluder work for that view. During the transition keep it out of opaque depth and [High visibility occluders](../plan_00034_voxel_visibility_optimisation.md). At one, restore the normal route for its existing material and effects. Check the rear character remains independent and nearer walls still occlude the pair.
- [x] **Verify the camera path.** Replay the [Plan 25 comparison](plan_00025_compute_rasterisation.md#stage-5-follow-up--capsule-fade) first. Then approach the feet, torso and head, pass through and back out, skim the side and hold still while the model runs. Compare Medium and High with compaction active and bypassed. Check two cameras, visibility changes and the cost of skipping hidden draws. Leave F12, CLI exports and timed benchmarks unchanged during the trial.

**Trial · `a308fa7` plus working changes.** Run `cargo dev -- view soldier_cowboy_pink -a running --graphics high --near-camera-fade` and switch to LAB BENCH with `X`. For Medium use `--graphics medium` with direct or indirect submission. The opt-in camera marker leaves other cameras, exports and timed runs alone. Unsupported views keep ordinary drawing.

**Fit.** A read-only check of vanilla model XML found a 55-unit bind height on the cowboy and panda, 45 on `dog_1`, 27.5 on the elf and 14 on the brown chick. Use the bind extents’ X/Z midpoint and inset each end by 4 units along Y. The cowboy axis spans Y 4.5–51.5. The highest joint in `crouch still` is only Y 37, so the fade can start in empty space above a crouch. Conversely a long muzzle or outstretched arm can extend beyond the hidden region. Keep these limits in the visual review before choosing defaults.

**Routing.** Only an opted-in viewer camera requests the factor. At full strength the normal draw or existing manual effect survives. At partial strength the private surface keeps the winning point’s alpha, sweep and outline, multiplied by proximity once. At zero the renderer skips the draw, including opaque depth and High occluder membership. Shared pose work can remain for other views. The camera reuses one attachment pair for successive partial surfaces, ordered by distance. LAB BENCH spaces characters 65 units apart. Separate nearby characters whose surfaces intersect would still need per-sample ordering.

**Original 8–20 unit checks.** [Plan 25’s 90-frame comparison](plan_00025_compute_rasterisation.md#stage-5-follow-up--capsule-fade) cleared the foreground patch. The [live renderer test](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs) then compared 20 captures per path at 192 × 192 with 4× MSAA. All 20 hashes agreed across Vulkan and DX12 on Medium direct, Medium indirect and High. The 14-unit shot matched a manual half fade. The 5-unit shot matched hiding the cowboy. A nearer opaque wall won the depth test. Both views retained their own visibility, including during High’s multi-view bypass. The feet, torso, head and side checks passed. Sixteen running poses held the same midpoint factor.

**Reproduce.** Run `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib` (200 passed). Pass its test executable to `tools/gpu-benchmark/supervise.py` with `--case camera-direct`, `camera-indirect` or `camera-high`, `--backend vulkan` or `dx12`, `--peak-mib 3072 --resize-mib 256 --reserve-mib 2048 --deadline 120`, a fresh output path and `--ignored --nocapture --test-threads=1 camera_capsule_routes`. Set `RWR_DIR` to the vanilla installation root. All six guards recovered. Logs are under `target/compute-rasterisation/a308fa7/routes03-*`. A first fixture tried to move the panda before its transform existed. The corrected fixture waits for spawn completion. `cargo test --locked -p animatrwr --bin animatrwr` passed 31 tests and `cargo fmt --all --check` passed.

**Original 8–20 unit cost.** Skipping the sole transparent draw also drops the ownership pass, composite and 1.125 MiB attachment pair at this test size. Median of three 30-update blocks per condition, with eight warm-up updates and device completion each frame. Each cell gives manual zero opacity → skipped in milliseconds per update. The fixed camera, small target and variation rule out a general speed claim.

| Backend | Medium direct | Medium indirect | High |
| --- | ---: | ---: | ---: |
| Vulkan | 0.828 → 0.799 | 0.826 → 0.863 | 1.092 → 1.042 |
| DX12 | 1.027 → 0.939 | 1.156 → 0.976 | 1.451 → 1.604 |

**Range trial · 12.5–25 units.** The 18.75-unit view matched a manual half fade. All 20 captures matched between Medium direct, Medium indirect and High on both APIs, including the fully hidden and opaque boundaries. See `target/compute-rasterisation/a308fa7/tuned-*-camera-*/` and the [range comparison](../../../target/compute-rasterisation/a308fa7/fade-ranges.webp) with 8–20 on the left and 12.5–25 on the right.

**Visual review · 23 December 2026.** The user preferred the 12.5–25 unit range. The [Plan 39 shared range](plan_00039_compute_camera_fade.md#shared-1530-unit-range) later superseded this trial. [Plan 40](plan_00040_viewer_settings.md) added distance controls. The user approved [enabling fading by default](plan_00039_compute_camera_fade.md#39d--enable-the-viewer-default) on 28 December 2026.

##### 7C.7F — Standard outlines for High

**Target from [Plan 27 · 2.5B](../plan_00027_point_cloud_render_strategies.md#25b--give-high-standard-contours).** High keeps compute skinning, visibility compaction and CPU-counted indirect draws. Standard is its minimum outline style. [Plan 33](plan_00033_screen_space_outlines.md#stage-10-results) measured frozen surfaces before High compaction. Prove this combination on live hardware draws. Keep Classic High as the historical control during migration.

**Why capture a surface?** [Compaction](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) answers whether a point might contribute. Its masks can conservatively retain whole footprints and do not tell the filter which character won each MSAA sample. Use hardware depth and coverage for that decision. Share the filter and final composition with Ultra, keeping their inputs independent of how the winner was selected.

- [ ] **Reference.** Replay the pink cowboy over the panda, adjacent characters sharing a model, the wall, a single actor and a moving grid. Keep the current two-layer High captures and unfiltered main-only hardware samples. Compare coverage, point identity and depth before applying any outlines.
- [x] **Main-only draw.** Start with the current conservative remap. In [indirect commands](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs), keep the even first instance that selects the character row in [the shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) and set the instance count to one. Check every command writer, retained command cache and unfiltered fallback. Suppress the ordinary colour draw for this view. Never overlay Standard on a Classic outline.
- [ ] **Hardware winners.** Prototype a private 4× multisampled integer ID and depth pair for the view. Clear empty IDs, draw main squares and resolve each sample against Bevy’s opaque scene depth. Preserve the original point identity through remapping, the draw owner, palette and stable depth ties. Check equal depths across pages and indirect runs. Compare with the [hardware reference](plan_00033_screen_space_outlines.md#stage-2-results).
- [x] **Shared filter.** Adapt each hardware winner to the owner, body colour and depth used by [Standard](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl). Start with full-view dispatch. Ultra’s empty-block test reads compute tile headers that High lacks. Disable that test for this producer and consider a hardware occupancy mask only after parity. Check scene depth at the destination of exterior ink. Present exactly once before transmission and transparency.
- [ ] **Visibility and effects.** Compare filtered and unfiltered main draws with identical contours, including the 16 px bypass, F7 diagnostics, thin edges, animated widths and close clipping. Keep conservative bounds for the exterior margin. Only then consider dropping Classic outline tests from compaction. Exclude fading actors from opaque winners and occluders. Use independent surfaces and the same Standard style for proximity fades. Test hidden actors and overlapping rear ink.
- [ ] **Cost and recovery.** Verify ordinary and feature-enabled builds on Vulkan and DX12. Check 4× format support, memory admission, resize peaks, camera removal and recovery. Measure hardware capture, conversion, contour and presentation costs separately. If the view cannot deliver Standard, follow [profile fallback](../plan_00027_point_cloud_render_strategies.md#25c--qualify-effects-and-fallback). Strict High requires both compaction and Standard.

**2.5B evidence.** The [paired profile results](../plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829) cover Vulkan and DX12. Hardware uses one R32Uint attachment for the one-based character and local point index, one for packed linear colour and a Depth32Float attachment. The 4× MSAA capture and 8-byte filtered samples require about 36.6 MiB at 800 × 600 before allocator rounding. Keep the separate Classic control. Exact per-sample ID and depth comparisons across tied runs and isolated pass costs remain open.

**Review** — Require the same Standard silhouette during compaction, conservative retention and unfiltered fallback. Compare total frame time and peak storage with Classic High and compute Ultra. Review any disagreement in sample ownership before tuning the filter.

### Stage 8 — Verify and decide

- [ ] Compare the [outline references](../../../docs/outline-baseline/README.md), fixed-pose [Photographrwr](../../skills/photographrwr/SKILL.md) PNGs and F12 captures. Inspect transparency, silhouettes, internal contours, joint motion and depth ordering. Explain any pixel differences.
- [ ] Check the single viewer, full and partial grids, all rotation methods, skinning bypass, bone colours, sticks, cross-fades, embedded fallback and independent plugin use. Verify resource cleanup and absence of GPU validation errors.
- [ ] Repeat matched Standard runs at least three times per finalist and baseline, alternating order. Report playing and paused median and p95, cold entry, warm transitions, memory and run-to-run variation. Use [headless timings](plan_00014_headless_benchmarking.md) only after calibration against the windowed workload.
- [ ] Run workspace formatting, locked checks, tests and strict Clippy. Document API impacts on mesh construction, materials, cache statistics and capture readiness.

**Checkpoint C** — Confirm the promoted High path still passes its checks. Decide separately whether to revisit reuse or bypass and retain interactive opacity. Record supported devices, limitations, skipped experiments and reasons. Review any change to Auto separately. Carry the reference images and findings into Plans 33 and 25.

## Future research outside the initial comparison

### Compare 2x and 4x MSAA

**Deferred until the 4× path is stable.** Could 2× reduce memory and frame time while retaining readable outlines and stable motion? The RTX 5070 Ti Vulkan driver reported 2× and 4× support for sampled `R32Uint` and `Depth32Float` attachments. This was a format query only. Verify actual wgpu pipelines on each backend before drawing conclusions.

- [ ] Prototype matched 2× scene, owner, depth and composite passes. Keep the existing matched 4× path as the control. Start with Medium, then validate High’s sample locations, depth storage and visibility loops on Vulkan and DX12. Check each compacted image against its own unfiltered reference at the same sample count.
- [ ] Compare close-ups, distant grids, slow camera movement and playback at the same poses and resolutions. Inspect thin limbs, hat brims, internal outlines, shimmer and 50% opacity over contrasting backgrounds. Review 2× and 4× side by side in motion.
- [ ] Run matched release comparisons with the same camera, workload and 16 px cutoff. Record median and p95 frame times, GPU pass timings where available, retained points and memory. At 1080p the private pair would fall from 63.3 MiB to 31.6 MiB. Measure actual savings and run-to-run variation before recommending a viewer option or default change.

Compare [analytical coverage](plan_00025_compute_rasterisation.md#stage-4e--analytical-coverage-for-screen-aligned-billboards) separately so changes to sampling and rasterisation can be evaluated independently.

### Visibility reuse and projected footprint

**Scope if [7C.6](#7c6--reuse-or-bypass-compaction) resumes.** Remeasure after any intervening shader changes. Start with whole-view bypass, then try unchanged-view reuse. Compare each experiment separately with both unfiltered and current compacted draws. Keep the full-resolution hardware draw and both layers throughout.

**Why the closer view costs more.** The [partial camera](../../../src/plugins/viewer/camera.rs) moves to 30% of the full offset. At the grid centre a square projects about 3.33× wider and covers 11.11× the area. This is an example at one depth. The [visibility kernel](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/visible.wgsl) visits bounding pixels and four sample locations per pixel for each layer. Depth must cover the footprint. The mask can exit at the first surviving sample.

| Playing at 800 × 600 | Full | Partial |
| --- | ---: | ---: |
| Unfiltered opaque vertex invocations | 4,499,536 | 2,914,936 |
| Unfiltered opaque fragment invocations | 230,940 | 1,027,109 |
| Candidate depth / mask | 81.9 / 74.5 µs | 197.0 / 118.9 µs |

Hardware counters are medians of four run medians from the existing A-side timestamp logs. The 4.45× fragment increase alongside 35% fewer vertices supports the footprint hypothesis. Compute loop iterations, atomic collisions, memory bandwidth and lane divergence remain unmeasured.

**1 · Avoid expensive footprints.**

- [ ] Measure pixel bounds, actual sample visits and early exits per layer against projected width. First try a whole-view bypass when predicted visibility cost exceeds drawing everything. Measure the crossover and use separate enter and exit thresholds. For a mixed path, draw large bypassed points unfiltered in original order. Omitting them as occluders can retain extra work but must never hide a winner.

**2 · Reuse an unchanged view.**

- [ ] Cache the completed remap and indirect commands per view. On a hit, skip job upload, clear, depth, mask, scan and argument writes. Still issue the opaque draw. Keep the buffers valid and verify submission counters. A pause alone cannot establish a hit.
- [ ] Start with exact input equality or reliable change generations. Cover camera and projection, viewport and sample pattern, visible set and order, geometry, posed centres, transforms, both widths, depth bias, slot and offset assignments, pipeline settings and buffer lifetimes. Invalidate on resize, reallocation, view removal or device recreation. Include opaque scene depth if it later participates. Avoid reading GPU data back to decide.
- [ ] One moving occluder can uncover a stationary character. Invalidate the entire affected view first. Test paused and static playback, camera drags, a moving foreground actor, slot reuse, empty views and two cameras. Later consider retaining static depth separately, combining it with fresh moving depth and retesting affected masks. Verify hits, misses, invalidation costs and pixel parity against forced recomputation.

**Later experiments · [Plan 34](../plan_00034_voxel_visibility_optimisation.md#progress)**

- [ ] Compare analytic rectangle interiors with exact edge tests along the boundary. Preserve clipping, depth bias, diagonal rules and sample positions. Try testing main then outline in one mask invocation, returning after either survives. Both layers still contribute to depth. Measure divergence and occupancy.
- [ ] Compare [coarse conservative depth and tile ownership](plan_00025_compute_rasterisation.md#coarse-visibility-and-atomic-contention). Keep fusion with compaction separate. A 7–10 µs scan leaves little direct saving compared with depth traversal.

Require zero missing hardware winners and matching resolved images, including outline-only samples, ties, subpixel motion and layer boundaries. Report extra points retained, GPU costs per stage, end-to-end medians and p95. Separate counters from timing. Use the existing full and partial cameras plus a fixed roster at several distances to isolate footprint from character count.

**C + D + E · Gap merging with a bounding-range fallback** — Deferred. Merge small gaps (C), enforce a maximum write count (E) and, if still over budget, issue one write from the first through the last dirty row (D). This simpler alternative can resend large clean regions when one extra range crosses the threshold. Compare it against 6C.4 on clustered and widely separated edits if planner overhead warrants revisiting it. These letters refer to character upload strategies, separate from the renderer options above.

### Parallel CPU and GPU pose evaluation

**Current priority** — At what population does Bevy’s `par_iter_mut()` improve frame time for independently animated characters? Keep the [accepted compute rasterisation strategy](plan_00025_compute_rasterisation.md#8d-review-setup) fixed. Revisit GPU pose evaluation only after the CPU comparison. [7B.2](#7b2--skin-once-and-reuse-both-layers) already applies matrices to voxel centres on the GPU. The [CPU sampler](../../../crates/bevy_voxel_anim/src/animation.rs) still constructs those matrices.

**Evidence at `cdfb357`** — `cargo tree --locked -p animatrwr -e features -i bevy_ecs` and the same check for `bevy_tasks` showed no `multi_threaded` feature, including with `--features bevy_voxel_anim/experimental-compute-skinning`. [Bevy 0.20.1's parallel query implementation](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_ecs/src/query/par_iter.rs#L78-L155) iterates sequentially in that configuration. The [original CPU profile](#cpu-and-frozen-pose-controls) measured 137–145 µs playing and 129–130 µs paused for 267 skeletons. Those timings predate the renderer changes. Paused players still reach pose evaluation even when the [pose table](../../../crates/bevy_voxel_anim/src/poses.rs) skips the upload.

#### Establish the CPU reference

Start with [Plan 25’s 8D.3.5 cost breakdown](plan_00025_compute_rasterisation.md#8d35--profile-binning-and-cpu-poses). At `e0d501f` both `animatrwr` and the standalone plugin test build still resolved `bevy_ecs` and `bevy_tasks` without `multi_threaded`. The synthetic 5,000-actor pose interval includes 85,000 extra matrix conversions. Measure genuine sampling separately. Do not cache the fixture’s four repeating phases as a shortcut.

**A · Serial controls.** [Plan 25’s 8D review](plan_00025_compute_rasterisation.md#8d-review-results) measured 5.51–5.61 ms of CPU posing at 5,000 actors and 1080p. The diagnostic replay attributed about 3.11 ms to sampling and 2.60 ms to synthetic pose conversion. Keep the two costs separate when estimating gameplay gains.

- [x] Recheck `bevy_ecs` and `bevy_tasks` features for both the host and test build.
- [x] Record actual worker counts. Compare the current serial loop with the same loop under `bevy/multi_threaded` so scheduler changes are visible. Use the threaded serial build as B’s control.
- [x] Measure one character, the synchronised LAB BENCH grid and [staggered clips and speeds](#d2-results--based-on-e992a54) on real rigs. Include 266, 1,000 and 5,000 independent poses. Use [8D’s 50 and 5,000 actor cases](plan_00025_compute_rasterisation.md#8d-review-results) at the same 10 million points as separate stress controls. Record cold and warm guide costs, sampling, synthetic conversion, draw preparation, bounds and uploads.

##### Serial control setup

At `e694bb8`, `cargo tree --locked -p <package> -e features -i <dependency>` shows that both `animatrwr` and `bevy_voxel_anim` resolve Bevy 0.20.1 without `multi_threaded` for `bevy_ecs` and `bevy_tasks`. Enabling only `bevy/multi_threaded` adds it to both. The standalone test flags `visibility-probe,bevy/statically-linked-dxc` give the same feature result. Both variants keep the serial animation loop.

The installed `packages check game/vanilla` now reports **274 accepted characters, 560 clips and zero rejections**. Use all 274 for the synchronised grid. Preserve 266 as a separate independent population drawn from the current sorted roster. Treat the older 266-character measurements as historical.

**Reproduce the controls.** Build the host with `cargo build --release --locked --bin animatrwr`. Build the tests with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run --features visibility-probe,bevy/statically-linked-dxc`. Save each binary before repeating both commands with the additional feature `bevy/multi_threaded`. In the descriptions below, both builds still evaluate poses serially.

- Point `RWR_DIR` at the installation and `RWR_POSE_ROSTER` at the [sorted vanilla model filenames](../ref/plan_00018_pose_roster.txt) relative to `media/packages/vanilla/models`. This snapshot excludes `soldier_invisible.xml`. Recheck the package if assets change. Run each test binary with `--ignored --nocapture --test-threads=1 profile_serial_poses profile_serial_stress`.
- [Live systems](../../../crates/bevy_voxel_anim/src/rotation/pose_controls.rs) run on a CPU-only ECS world at fixed 1/60 s steps. Use the pink cowboy and the full grid on `running`, then cycle the roster with eight looping clips, staggered times and eleven speeds from 0.75× to 1.25×. Time animation, bounds and CPU pose buffer staging separately. Include cached system invocation overhead. This excludes renderer extraction and device transfer.
- [Synthetic control](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/poses.rs) repeats 8D’s four phases with independent clocks. Time the original interleaved loop, draw preparation and bounds. Use a separate replay to split sampling from adaptation and require byte-identical skin matrices. Refer to [8D](plan_00025_compute_rasterisation.md#8d-review-results) for GPU timings.
- For both CPU tests, warm 12 frames and measure 96 per case. Hash the first four frames outside timing. Measure the first key in the installed library that actually populates a local transport guide separately, with fresh and reused caches on identical inputs.

##### Serial control results

**Decision for B.** Use the `bevy/multi_threaded` build with its original serial animation loop as the primary control. Keep the current default build as a secondary reference. The feature changes host scheduling and enables Bevy’s pipelined renderer. Comparing parallel queries only against the original build would conflate those effects. No production features or playback systems changed in A.

Based on `e694bb8` plus the ignored test harness. Core Ultra 7 265KF, 20 logical processors. Under the default Bevy task pool plugin the release test binaries reported compute / async compute / I/O pool sizes of **1 / 1 / 1** in single-threaded mode and **12 / 4 / 4** with multithreading. The former runs on the caller. These are pool sizes observed in the test processes. Neither serial query distributed its actors across workers.

**[CPU controls](../ref/plan_00018_pose_serial.csv).** Four A/A pairs followed by four alternating A/B pairs in fresh processes. Values in µs are medians of four per-run statistics from A/B. Noise is the largest absolute A/A difference in pose medians. Bounds and staging use the threaded serial build.

| Workload | Actors | Default pose median / p95 | Threaded pose median / p95 | Noise | Bounds | Staging |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Pink cowboy | 1 | 0.6 / 0.8 | 0.6 / 0.8 | 0.1 | 0.2 | 0.1 |
| Synchronised | 274 | 130.4 / 175.8 | 130.9 / 171.8 | 1.1 | 14.8 | 5.4 |
| Independent | 266 | 141.3 / 171.6 | 141.6 / 158.1 | 4.9 | 14.2 | 5.3 |
| Independent | 1,000 | 534.2 / 651.1 | 537.5 / 625.5 | 19.0 | 57.7 | 29.8 |
| Independent | 5,000 | 2,728.4 / 3,274.4 | 2,728.7 / 3,048.6 | 23.2 | 348.3 | 277.0 |

- Every paired median pose difference stayed within A/A noise. At 5,000 actors the threaded serial median including bounds and staging was 3.37 ms. At one actor the timer resolution and system invocation overhead are material.
- The cowboy’s `walking` key at 0 s populated one transport guide. In the threaded build a cold sample took 155.8 µs and a warm sample 0.48 µs (32 fresh samplers per run, 32 repeat samples per sampler). Preserve warm guides across frames in B and measure the cost of duplicating guides across workers.
- With 10 million synthetic points, 50 / 5,000 actor interleaved pose medians were 0.061 / 5.547 ms on the threaded serial build. Split sampling took 0.037 / 3.020 ms and adaptation 0.024 / 2.550 ms. Draw preparation cost 0.018 / 1.272 ms and bounds 0.003 / 0.312 ms. Measure the adapter separately in B. Gameplay characters skip those extra matrix conversions.

**[Full-grid comparison](../ref/plan_00018_pose_grid.csv).** Run [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) with `-Supervised -RenderPath vertex-direct -Grid full -Pairs 4 -Preset quick -PeakMiB 3072 -ResizeMiB 256 -ReserveMiB 2048`, the two saved binaries and package `game/vanilla`. Vulkan, RTX 5070 Ti, driver 617.42, 800 × 600 image, 4× MSAA, 577,013 points. All 16 processes recovered, with peak board growth of 228 MiB. This checks the current host on Low. The compute rasteriser remains a standalone research path.

| State | Default median / p95 (ms) | Threaded median / p95 (ms) | Paired median change | Max A/A change | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playing | 1.942 / 2.605 | 1.891 / 2.302 | −0.094 ms | 0.019 ms | 4/4 |
| Paused | 1.854 / 2.498 | 1.805 / 2.197 | −0.046 ms | 0.037 ms | 3/4 |

Paired changes use the median of within-pair differences. Only playing improved consistently. Treat paused results as mixed and headless p95 as exploratory, especially with the changed roster. The frame interval includes the effects of renderer scheduling and backpressure.

**Verification.** All 16 CPU processes produced the same seven four-frame matrix hashes across builds. Split and interleaved synthetic matrices agreed byte for byte on every frame. Both release library suites passed 265 regular tests with 176 ignored. Formatting passed and release Clippy reported the existing 45 warnings. Local logs and saved executables are under `target/cpu-poses/e694bb8/`.

#### Parallel evaluation across characters

**B · Bevy first.** Change only the evaluation of independent characters. Keep pose reuse, draw preparation and rendering identical between runs.

- [x] Compare the serial query with `Query::par_iter_mut()` in [`animate_skeletons`](../../../crates/bevy_voxel_anim/src/animation.rs). Replace the single mutable `Local<PoseSampler>` in the prototype with independent worker scratch. Check [transport guide](../../../crates/bevy_voxel_anim/src/rotation/transport.rs) duplication, invalidation and memory. Avoid locking the sampler in the hot loop.
- [x] Preserve per-entity clocks and transitions. Collect completions during evaluation and publish `AnimationFinished` once per event in serial order after joining. Include collection and publication in timings.
- [x] For the standalone slice harness use Bevy compute tasks on disjoint output ranges. Preserve actor indices and identical inputs. Report these results separately from ECS query timings. Verify multiple workers execute work and vary batch size and worker count to locate the serial crossover.

##### Parallel prototype

Based on `66d3853`. Both systems use [the same per-character playback step](../../../crates/bevy_voxel_anim/src/animation.rs). Only the [test prototype](../../../crates/bevy_voxel_anim/src/animation/parallel.rs) uses `par_iter_mut()`. Bevy can initialise a batch multiple times on one thread. A persistent `Parallel` stores one sampler and completion queue per participating thread. Keep the existing guide lookup and check rotation settings even for idle workers.

Join before publishing completions. When at least one character finishes, collect by entity and revisit the same query in serial order. `completions_follow_query_order` passed across two ECS tables, including the following frame with no repeated messages. The timed system includes the publication path. The regular performance workloads use looping clips.

##### Parallel evaluation results

**Recommendation for C.** Keep production serial. Carry Bevy automatic batching into verification with the 12-thread compute pool. Retain 16-character batches as a comparison for large populations and the synthetic stress test. Check the cost of reading the new matrices in [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) first. The results do not support a single actor-count cutoff yet.

**Reproduce.** Use [A’s threaded library build and vanilla roster](#serial-control-setup) with `visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded`. Set `RWR_POSE_WORKERS` to the pool size and `RWR_POSE_BATCH` to `serial`, `auto` or the fixed batch size. Start a fresh test executable with `--ignored --nocapture --test-threads=1 profile_pose_queries profile_pose_slices` each time. ECS auto uses Bevy’s default strategy. The slice harness divides the actor count by the pool size, rounding up.

- One serial reference plus four blocks of ten configurations and a second serial control per block gave **45 processes**. Run serial at 12 workers, automatic at 1, 4, 8 and 12, fixed 64 at 4, 8 and 12, and fixed 16 and 256 at 12. Rotate the parallel configurations and reverse alternate blocks. Each serial pair ran together at the start or end of its block.
- The [130 comparisons](../ref/plan_00018_pose_parallel.csv) report medians of four run statistics after 12 warm-up frames and 96 timed frames. Each p95 uses the 92nd sorted sample. `first_us` includes system initialisation. `paired_us` is the median pose difference from the serial run in the same block. `serial_noise_us` is the largest absolute difference between paired serial medians. `faster` and `total_faster` count paired wins. Keep the slow third serial run in the results.
- The table compares serial with 12-thread automatic batching in **µs**. Total covers pose evaluation, serial bounds and CPU upload staging, measured together. GPU work, rendering and presentation are outside this test.

| ECS workload | Pose median | Pose p95 | Total median | Total p95 |
| --- | ---: | ---: | ---: | ---: |
| Single | 0.6 → 3.4 | 0.8 → 19.8 | 0.9 → 3.8 | 1.2 → 21.2 |
| 32 independent | 17 → 16 | 19 → 97 | 20 → 20 | 23 → 103 |
| 64 independent | 37 → 23 | 38 → 74 | 42 → 31 | 43 → 88 |
| 128 independent | 75 → 32 | 78 → 71 | 84 → 49 | 88 → 93 |
| 266 independent | 143 → 47 | 160 → 138 | 162 → 83 | 181 → 227 |
| 274 synchronised | 134 → 49 | 177 → 99 | 154 → 85 | 201 → 179 |
| 1,000 independent | 542 → 166 | 761 → 293 | 631 → 740 | 864 → 833 |
| 5,000 independent | 2,749 → 615 | 3,309 → 828 | 3,385 → 2,465 | 4,368 → 2,862 |

**Where the savings went.** At 64 actors the pose median improved in every block, but its p95 nearly doubled. At 1,000 the total median regressed in all four blocks. Bounds time rose from 57 to 534 µs after parallel evaluation while staging stayed near 32–33 µs. At 5,000 bounds rose from 341 to 1,548 µs, yet total time fell 27% and p95 fell 34%. The 16-character batches reduced pose time further to 496 µs but total time remained 2,491 µs. Test whether moving matrix reads between cores contributes by comparing the existing serial bounds traversal with computing per-character bounds on the posing worker. Keep child updates and staging identical. Cache locality is a hypothesis.

**Events and guide memory.** In a separate test 250 of 1,000 players finished during cross-fades every frame. Every run checked the entities, order and names across all 108 frames. Median evaluation including publication fell from 545 to 169 µs with automatic batching and 125 µs with batches of 16. At 5,000 independent actors automatic batching used a median of nine active threads. Fixed batches of 16 reached 13 including the caller. One-thread auto retained seven guides (78,776 bytes). Both 12-thread variants peaked at 91 (1,024,088 bytes). Counts include idle caches and vector capacity, excluding allocator and thread bookkeeping. Switching to shortest arc cleared all cached guides. Even a single actor accumulated up to three copies across frames.

**Separate slice results.** The 10-million-point fixture splits a reusable output slice into disjoint ranges and preserves global actor indices. Timings include synthetic adaptation. At 50 actors serial → 12-thread auto took 50 → 30 µs. At 5,000 actors serial → 12-thread fixed 16 took 5,022 → 745 µs (p95 5,834 → 827 µs). Separate median draw preparation rose from 1,233 to 2,016 µs and bounds from 422 to 586 µs. These stress costs include work absent from gameplay rigs.

**Verification.** All 13 four-frame hashes matched across the 45 processes, including all seven Stage A references. Both slice cases also matched the original interleaved matrices byte for byte on every frame. Release tests passed 266 with 178 ignored. Formatting and the default release all-targets package check passed. Release Clippy reported 45 warnings, the same count as A. Logs are local under `target/cpu-poses/66d3853/`. Full playback parity, frame timings and GPU checks remain in C.

##### Bounds on the posing worker

- [x] Compare serial, parallel and parallel with local bounds in both Stage B and plugin order. Keep final child padding after transform propagation.
- [x] Check matrix, staged row and padded bounds parity. Track guide duplication through warm-up and playback.
- [x] Compare combined timing and p95. Review staging and transport work before selecting a Stage C candidate.

**Result.** Keep the combined prototype for C, with batches of 16 for large independent populations and automatic batching as a comparison. Keep small scenes serial. Compare production scheduling and end-to-end frames before adoption.

The [plugin schedule](../../../crates/bevy_voxel_anim/src/schedule.rs) stages matrices in `Update` before calculating bounds in `PostUpdate`. Stage B’s original CPU harness did those two steps in reverse. In the [new test](../../../crates/bevy_voxel_anim/src/rotation/pose_controls/bounds_trial.rs), `fused` calculates the local box immediately after posing on the same worker. Both paths use the [same child update](../../../crates/bevy_voxel_anim/src/bounds.rs) for padding, transforms, insertion and removal. Production still uses the serial systems.

**Reproduce.** Use B’s release build and roster with `RWR_POSE_WORKERS=12`. Run `--ignored --nocapture --test-threads=1 profile_bounds_handoff` once per fresh process. Set `RWR_POSE_BATCH` to `serial`, `auto` or `16` and `RWR_POSE_BOUNDS` to `separate` or `fused` (parallel only). Each process exercises both `plugin` and `prior` order on seven populations. This isolates system calls without the rest of Bevy’s schedule.

- [Eight matched blocks](../ref/plan_00018_pose_bounds.csv) at `66d3853` plus the prototype. Each includes both parallel strategies with and without fused bounds and two serial controls. Reverse and rotate order, warm 12 frames and measure 96. The first four blocks showed a shift in serial timings at the end of block four. Repeat four blocks and keep both series. Local logs under `target/cpu-poses/66d3853/handoff/` include one extra reference and five untimed verification processes.
- **The cost follows the first serial matrix reader.** In blocks 1–4, at 1,000 actors with automatic batching, bounds first took 545 µs followed by 29 µs staging. Staging first took 515 µs followed by 61 µs bounds. In blocks 5–8 staging first took only 58 µs and bounds 71 µs. Thread placement and cache traffic are plausible explanations. Neither was instrumented.
- **Correctness.** Set `RWR_POSE_VERIFY=1` only for the separate verification runs. All five configurations and both orders matched four-frame Stage B skin hashes and each other’s staged pose rows and padded child boxes over all 108 frames. This includes changing child scale and toggling skinning bypass. Check late pose, model or bypass changes between schedules before adopting a cached box.

Combined CPU time with 16-character batches in plugin order, in µs. Each cell compares separate → fused medians across four runs. The last column counts paired wins on total median across all eight. Each p95 is the median of per-run p95s.

| Actors | Blocks 1–4 | Blocks 5–8 | p95 blocks 1–4 | p95 blocks 5–8 | Wins |
| --- | ---: | ---: | ---: | ---: | ---: |
| 274 synchronised | 119 → 89 | 82 → 74 | 251 → 176 | 107 → 103 | 7/8 |
| 1,000 independent | 675 → 606 | 252 → 217 | 795 → 792 | 327 → 290 | 8/8 |
| 5,000 independent | 2,383 → 1,985 | 1,595 → 1,290 | 2,795 → 2,398 | 1,893 → 1,560 | 8/8 |

The paired median saving was 38 µs at 1,000 and 383 µs at 5,000, above the largest paired serial A/A differences of 3 and 176 µs. Automatic batching also improved in all eight comparisons at both counts. Single-character serial won every time. At 64 actors parallel medians improved but p95 varied. No general cutoff yet.

**Further CPU work, in priority order.**

1. [Disjoint pose staging](#parallel-pose-staging) measured with a persistent slot-to-entity map. Reserve worker-local rows with an ordered merge as an alternative. Log core placement or repeat under controlled affinity before attributing the two timing patterns to CPU topology.
2. [Transport guides](../../../crates/bevy_voxel_anim/src/rotation/transport.rs) already build concurrently on cache misses. Seven distinct guides on one thread became up to 91 retained copies in B. At 5,000 actors with fused batches of 16, 90–91 were typically resident after warm-up and 91 by the end. Prioritise cold starts and clip changes. Prepare each distinct active guide once in parallel and share immutable results, keeping exact key, bind, loop, duration and rotation invalidation. Keep sequential transport and phase unwrapping within a guide. Avoid nested jobs and locks per stick.
3. If profiling warrants it, parallelise independent [draw validation and character packing](../../../crates/bevy_animated_pointclouds/src/render/extract.rs) with ordered publication of table and bind-group requests. Measure the cost of collecting and merging first.

**Checks.** After extracting the untimed parity helper, all five configurations reproduced the original full-run hashes. The release plugin suite passed 266 tests with 179 ignored. Formatting and the default all-targets release package check passed. Release Clippy reported the same 45 warnings as B.

##### Parallel pose staging

- [x] Compare the current uploader with a persistent slot-to-entity map, first serially, then by disjoint slot ranges. Include map maintenance and synchronisation.
- [x] Check sparse slots, recycling, growth, reset, bypass, paused assets and change notifications. Verify staged bytes and padded boxes against the serial control.
- [x] Measure playing and paused populations in plugin order. Review staging and combined CPU median and p95 before selecting a candidate.

The [prototype](../../../crates/bevy_voxel_anim/src/poses/staging.rs) retains slot owners across updates, refreshes changed leases and verifies entity generation and slot membership on each lookup. One system sizes the shared buffer, lends non-overlapping slices to Bevy compute tasks and reports a modification only on growth or changed rows. The held-pose case still compares all live rows. No production scheduling changes.

**Results · `6cb7de3` plus staging prototype.** Carry 64-row chunks into Stage C for the large populations. Keep the current uploader for the normal grid and smaller scenes. Keep 16 rows as a p95 comparison. Leave production unchanged until matched frame tests establish a cutoff.

**Reproduce.** Use the [threaded release fixture](#parallel-evaluation-results) and `--ignored --nocapture --test-threads=1 profile_bounds_handoff`. Set `RWR_POSE_WORKERS=12`, `RWR_POSE_BATCH=16` and `RWR_POSE_BOUNDS=fused` throughout. The pose batch size stays fixed. Set `RWR_POSE_STAGING` to `current` for the existing uploader, `0` for serial mapped lookup or `16`, `64` or `256` for the number of 1,088-byte pose rows per parallel task. With this variable set both playing and paused scenes use [plugin order](../../../crates/bevy_voxel_anim/src/schedule.rs). Unset it to reproduce the original bounds comparison.

- [Timing and parity evidence](../ref/plan_00018_pose_staging.csv) covers seven populations, two playback states and five uploaders. Eight rotated, order-balanced blocks each ran the four alternatives and two copies of the existing uploader in fresh processes. Include the entire map update, task scheduling, row comparisons, changed copies and join. Paused actors still evaluate a held pose. Keep 12 warm-up and 96 measured frames per case. Logs under `target/cpu-poses/6cb7de3/staging/` include one extra reference.
- Values below are medians of eight per-run statistics in µs, current → 64 rows. Total measures pose evaluation with local bounds, CPU staging and final child boxes together. No GPU transfer, rendering or presentation was timed. Wins compare total medians within each block.

| Actors | State | Staging | Total | Total p95 | Wins |
| --- | --- | ---: | ---: | ---: | ---: |
| 274 synchronised | Playing | 21 → 23 | 80 → 88 | 172 → 159 | 1/8 |
| 1,000 independent | Playing | 414 → 42 | 603 → 195 | 723 → 446 | 7/8 |
| 1,000 independent | Paused | 593 → 40 | 770 → 182 | 925 → 319 | 8/8 |
| 5,000 independent | Playing | 1,422 → 96 | 2,072 → 626 | 2,449 → 1,225 | 8/8 |
| 5,000 independent | Paused | 1,753 → 95 | 2,414 → 618 | 2,654 → 1,172 | 8/8 |

**Interpretation.** At 5,000 playing actors the paired median saving of 1,441 µs exceeded the largest A/A difference of 831 µs. Serial mapped lookup alone saved only 54 µs. The 16- and 256-row variants took 722 and 645 µs total. With 16 rows p95 was lower at 1,151 µs. Differences between chunk sizes are too small relative to control variation to claim a universal optimum. At 1,000 playing actors the 403 µs paired saving remained within the 426 µs A/A variation. The 64-row variant won at most three of eight playing comparisons in every population up to 274. Repeat near the crossover under stable CPU placement before deciding on a runtime policy.

**Verification.** With `RWR_POSE_VERIFY=1`, all five uploaders matched each other over 108 frames for both states, including scale changes and skinning bypass. Playing cases also matched the earlier matrix and child-box references. An independent test checks sparse and recycled leases, reset, changed rows and zero modification events on unchanged assets. The first timed series and its reversed repeat used the same binary. After moving the order check outside the frame loop, all 70 cases and both original system orders reproduced their hashes. Formatting, 267 regular release tests and the default release all-targets package check passed. Release Clippy retained the 45 existing warnings.

##### Shared transport guides

- [x] Compare worker-local caches, a per-frame read-only guide snapshot and immediate sharing of cold misses. Keep completed guides immutable.
- [x] Verify skin matrices, staged rows and padded bounds. Exercise changing clips, source keys, looping, bind direction and range invalidation.
- [x] Measure cold evaluation, warm frames, clip changes, duplicate builds, retained payload and cache churn. Review the trade-offs before C.

**Approved.** Carry immediate sharing into Stage C alongside the worker-local control. The benefit is less memory and lower latency on misses. Warm playback on its own showed no clear median improvement. Keep production serial.

**Sharing and immutability answer different questions.** A [guide](../../../crates/bevy_voxel_anim/src/rotation/transport.rs) records a stick’s path, cumulative rotations and phase branch choices. It is read-only after construction. Characters with matching paths and bind directions can sample it at different times and speeds, including on opposite sides of a cross-fade. They still own their poses, clocks and events. The [prototype](../../../crates/bevy_voxel_anim/src/rotation/transport/shared.rs) varies when a new guide becomes visible.

| Policy | During evaluation | After workers join |
| --- | --- | --- |
| Local | Each worker builds and keeps its own copies. | Up to 32 guides per worker. |
| Snapshot | Workers read the same frozen index. Each builds missing guides privately and can reuse them within that frame. | Merge and deduplicate into a 32-guide snapshot for the next frame. |
| Live | Same frozen hits. A miss registers a per-key `OnceLock` under a short mutex. One worker builds outside the mutex. Others needing that key can wait and share the result immediately. | Publish the same immutable guides and discard the temporary directory. |

Both shared policies avoid locking on a warm hit. A fully prebuilt immutable library would also avoid waits on first use, at the cost of predicting demand, preparing unused paths and replacing affected entries on reload. That variant was not measured. The live directory holds 32 pending keys. Eviction can cause duplicate builds within a frame under heavier pressure. Cache order can vary with scheduling. Retest contention, rebuilds and stale references before adoption.

**Reproduce.** At `6f09268` plus the test prototype, use [B’s release fixture](#parallel-evaluation-results) with `RWR_POSE_WORKERS=12`, `RWR_POSE_BATCH=16` and `RWR_POSE_GUIDES=local|snapshot|live`. Run `--ignored --nocapture --test-threads=1 profile_guide_sharing` in fresh processes. Use fused bounds, current staging on the 274-character grid and 64-row staging for 1,000 and 5,000 independent actors. Six blocks cover all policy permutations, each with an adjacent second local control. Include 12 warm-up and 96 measured frames. Logs under `target/cpu-poses/6f09268/guides/` include a separate reference and verification runs.

The [switch stress case](../../../crates/bevy_voxel_anim/src/rotation/pose_controls/bounds_trial.rs) holds 1,000 actors on five clips at a time. Every 12 frames switch to the next five of 40 vanilla clips that trigger transport on the cowboy, cycling back to the first group. This deliberately stresses cold misses and eviction. Clip selection and assignment happen outside the clock. The [results](../ref/plan_00018_pose_guides.csv) use µs and bytes. Counts include warm-up. Peak retained payload measures guide structs and owned vector capacities after publication, excluding temporary copies, directories, allocation overhead and reference counts.

| Measurement | Local | Snapshot | Live |
| --- | ---: | ---: | ---: |
| 5,000 actors · builds / final resident | 91 / 91 | 66 / 7 | 7 / 7 |
| 5,000 actors · maximum retained payload | 999 KiB | 77 KiB | 77 KiB |
| 5,000 actors · first pose update incl. system setup | 1,587 | 1,409 | 891 |
| 5,000 actors · warm pose median | 358 | 355 | 359 |
| 5,000 actors · combined CPU median | 563 | 553 | 557 |
| Switch stress · builds / final resident | 992 / 416 | 736 / 32 | 85 / 32 |
| Switch stress · median pose time on switch frames | 960 | 869 | 316 |
| Switch stress · combined CPU p95 | 1,000 | 850 | 434 |

Live won all six switch-frame comparisons. The paired median pose saving was 638 µs against 330 µs maximum A/A variation. With 5,000 independently playing actors, the first pose update saved 635 µs paired against 295 µs variation. Warm median differences stayed within A/A variation for all three ordinary populations. These are CPU system timings. Full-frame measurements remain in C.

**Verification.** Set `RWR_POSE_VERIFY=1` to check all 108 frames. Both shared policies matched the local staged rows and padded boxes in all four workloads. The ordinary populations also reproduced the earlier references. A unit test changes key content, looping, bind direction, duration and angle range. It exercises cache validity directly. Live asset reload still needs the Stage C integration check. All 268 regular release tests, formatting and the default release all-targets package check passed. Release Clippy reported the same 45 warnings.

#### Verify pose parity and frame cost

**C · Review before adoption.**

Keep production unchanged. Verify the real ECS candidate independently of the standalone rasteriser. The latter samples synthetic actor slices and has its own upload path. Use the same renderer settings, worker budget and guide policy for each paired trial.

- [x] Compare particle positions, bone matrices, bounds, player state and completion events against serial playback. Include mixed rigs, different clocks, pause, seeking, reverse, loop changes, cross-fades, asset reload and rotation changes. Check repeated runs for deterministic ordering.
- [x] Verify [8D images and winners](../ref/plan_00025_review_hashes.csv) on Vulkan and DX12.
- [x] Use [matched release runs](plan_00014_headless_benchmarking.md#stage-4--automate-matched-ab-comparisons) and [8F controls](plan_00025_compute_rasterisation.md#8f--verify-and-review) for shortlisted variants. Compare CPU evaluation, GPU and wall median and p95, including DX12 missed frames, A/A variation and extra guide memory.
- [x] Recommend a serial cutoff only if parallelism reliably improves overall frame time beyond noise and preserves small scenes. Otherwise retain serial playback.
- [x] Review together before production changes or further CPU experiments.

##### Playback and renderer results

Based on `74da96d` with the Stage C test harness. Production playback and Cargo features are unchanged. Release tests use `cargo test --release --locked -p bevy_voxel_anim --lib --no-run --features visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded`. Run the test binary with `--ignored --nocapture --test-threads=1`, the installed `RWR_DIR`, `RWR_POSE_ROSTER=.agent/plans/ref/plan_00018_pose_roster.txt`, `RWR_POSE_WORKERS=12` and `RWR_POSE_BATCH=16`. Local evidence is under `target/cpu-poses/74da96d/review/`.

**Playback.** [verify_parallel_playback](../../../crates/bevy_voxel_anim/src/rotation/pose_controls/bounds_trial/parity.rs) mixed vanilla characters with a three-particle test rig. For each of 274, 1,000 and 5,000 actors, all 40 frames matched serial exactly with worker-local guides and two live-sharing runs, each using serial, 16-row and 64-row staging. The checks cover particles, bone and skin matrices, staged bytes, padded bounds, player and transition state, and ordered completion messages (69, 250 and 1,250). The replay changes looping, pause, seek, reverse, clip transitions, rotation method and range. It replaces key data under the same handle while paused. This tests cache invalidation in memory. Filesystem watching is outside this replay.

**[Standalone results](../ref/plan_00018_pose_scale.csv).** Repeat [8D](plan_00025_compute_rasterisation.md#8d-review-setup) with posed selection and `profile_pose_scale`. Use `preflight_contour_search` first. Run the 10 scenes on both APIs under the supervisor with 2,048 MiB peak, zero resize, 2,048 MiB reserve and 300 s deadline. All 40 processes recovered. Peak board growth was 1,531 MiB. Verification with `RWR_FUSION_PILOT=1` matched all 496 page winner hashes, reference counts and 80 phase images on each of serial, worker-local and live paths. The synthetic fixture uses one guide. Live retained 12,992 bytes versus 25,984–168,896 across worker-local caches, excluding bookkeeping.

Unset the pilot flag for timing. Each process runs three serial A/A pairs then serial/parallel, parallel/serial, serial/parallel. Each trial has 12 warm, 36 measured and 36 diagnostic frames. Pool 108 measured frames per side for medians and nearest-rank p95. Compare median paired differences against the largest absolute A/A median difference. The CSV includes per-pass GPU medians, setup detail from the separate replay and trial median ranges. This experiment splits synthetic pose sampling and matrix adaptation into 16-actor ranges. Draw preparation, bounds and upload still run on the caller.

| 10 million points · 5,000 actors | CPU pose median (ms) | GPU median (ms) | Wall median (ms) | Wall p95 (ms) | Paired wall Δ / A/A max (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · 1,920 × 1,080 | 5.60 → 2.04 | 4.12 → 4.23 | 14.61 → 11.66 | 15.27 → 12.63 | −3.09 / 0.62 |
| DX12 · 1,920 × 1,080 | 5.59 → 2.06 | 4.85 → 4.84 | 15.45 → 12.58 | 16.03 → 13.37 | −2.86 / 0.12 |
| Vulkan · 5,376 × 3,024 | 5.49 → 2.18 | 11.12 → 11.11 | 22.60 → 20.15 | 23.25 → 20.88 | −2.45 / 0.57 |
| DX12 · 5,376 × 3,024 | 5.57 → 2.23 | 12.89 → 12.89 | 25.19 → 22.60 | 26.02 → 23.27 | −2.59 / 0.12 |

- At 500, 2,500 and 5,000 actors parallel playback won all 30 paired wall comparisons. Each case exceeded its own A/A variation. At 5, 25 and 50 actors it won just 8 of 30. Even 10 million points can represent only 50 poses.
- At 1080p DX12 exceeded 16.67 ms in 5/216 serial A/A frames and 0/108 on **each** A/B side. The historical 16/108 serial miss rate did not repeat. At 3,024p all 108 frames missed on both sides and both APIs with 5,000 actors.
- At 1080p the 5,000-actor CPU pose saving was about 3.5 ms. Subsequent CPU setup cost an extra 0.60 ms on Vulkan and 0.77 ms on DX12. In the separate replay, median draw preparation rose by 0.49 / 0.56 ms and bounds by 0.14 / 0.18 ms. This is consistent with the earlier first-reader cost. GPU time stayed within paired variation.

##### LAB BENCH and Stage C recommendation

**[Real ECS comparison](../ref/plan_00018_pose_grid_c.csv).** Repeat [Stage A](#serial-control-results) with the same 274 models, 577,013 points, Vulkan Low, direct submission, 800 × 600 and 4× MSAA. For this trial only, expose the test systems in an isolated workspace under `experiments/poseC/`. Build with `--release --locked --features bevy/multi_threaded`. The same executable selects the schedule at startup by filename. Each process logged its mode and 12-worker pool. Both use the existing serial uploader.

- `control.exe` uses the original animation and bounds systems.
- `candidate.exe` registers `PosedCenters` with `BoneBounds`, sets `Workers` to batches of 16 with a live guide pool and substitutes `animate_parallel` and `apply_centers` in the corresponding schedule positions.
- [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) ran four A/A pairs followed by four alternating A/B pairs, headless Quick full grid with sticks off. All 16 processes recovered. Peak board growth was 288 MiB. Use medians of the four run statistics and the largest absolute paired A/A difference.

| State | Serial median / p95 (ms) | Parallel median / p95 (ms) | Paired median Δ / A/A max (ms) | Faster medians |
| --- | ---: | ---: | ---: | ---: |
| Playing | 1.859 / 2.242 | 1.936 / 2.274 | +0.069 / 0.244 | 0/4 |
| Paused | 1.804 / 2.160 | 1.881 / 2.215 | +0.079 / 0.165 | 0/4 |

**Approved.** Keep production ECS playback serial. Neither grid state demonstrated a frame-time benefit. Keep live sharing and 16-actor ranges for the standalone large-population tests. Use serial for the 5–50 actor fixtures and parallel for the tested 500–5,000 actor fixtures. The interval between them is unmeasured on that renderer. A production cutoff would require a full-frame ECS comparison with large independent populations, including the 64-row staging candidate. The grid plays one synchronised clip and lacks the synthetic matrix adaptation. Review before adopting any production changes.

**Checks.** The 268 regular release plugin tests, explicit playback replay, formatting and default release all-targets plugin check passed. Release Clippy reported the same 45 warnings as before. GPU measurements used test build `953de3d3` before the final equivalent worker initialiser and report formatting cleanup. The final replay reproduced all three hashes. No interactive viewer check was run.

#### Find the ECS crossover

**Future experiment.** Treat 512 actors as a starting hypothesis. The 274-actor grid and 500-actor synthetic renderer use different workloads, so their results cannot establish a switching threshold.

- [ ] Measure full-frame ECS playback at 274, 512 and 1,024 evaluated actors. Narrow the interval around any crossover with intermediate counts. Compare synchronised and independent playback, paused actors and clip switches.
- [ ] Keep the worker budget and uploader matched. Compare serial with 16-actor batches, live guides and worker-computed bounds. Test 64-row staging separately. Require repeatable median gains beyond A/A variation and check p95 and playback parity.
- [ ] If a crossover holds, test switching as the population rises and falls. Count actors evaluated each update, including off-camera ones. Try separate entry and exit thresholds to avoid repeated switches. Verify cold guide costs and completion order across transitions. Review before changing production.

#### Other CPU optimisations

These experiments remain deferred.

- [ ] Measure skipping unchanged poses and a single-sample path outside cross-fades separately. Invalidate on first use, asset reload, clip, time, loop state, transition or rotation changes. Preserve seeking, reverse playback, completion events and transitions that advance while paused.
- [ ] Reuse an evaluation only for equivalent rig, clip, time, blend, loop and rotation inputs. Compare shared and staggered clocks. Preserve per-entity playback and completion events. Include grouping, invalidation and scatter costs even when every pose is unique.

##### Parallelism and SIMD

- [ ] **Rayon comparison.** Benchmark `par_chunks_mut` on identical contiguous inputs with the same worker budget. Include any ECS extraction and writeback. Avoid oversubscribing Bevy’s pools. Require a repeatable end-to-end advantage before adding a dependency.
- [ ] **SIMD across characters.** Establish what the compiler and glam already vectorise. For compatible rigs, batch the same joint from several characters in structure-of-arrays form. Try particle interpolation and normalisation first, then rotations and matrix construction. Compare scalar, SIMD, workers and workers plus SIMD. Include packing, tails, mixed clips, divergent transport and cross-fades. Keep a portable fallback and verify thresholds and precision against the serial sampler.

**Review** — Stop if pose evaluation and uploads are already negligible at the target scale. Otherwise use the best verified CPU path as the reference for the following prototypes.

#### Compare GPU pose evaluation and fusion

Keep clocks, clip selection and completion events on the CPU. Upload immutable particle keys, stick endpoints, rest directions, inverse bind poses and prepared transport guides. Send the two clip IDs and times, blend weight, rig ID, pose slot and flags as a candidate 32-byte record. For 266 changing characters that is 8.31 KiB versus 282.63 KiB of 17-matrix rows. Measure resident data, actual writes and frame time separately.

```mermaid
flowchart LR
    A[CPU playback state] --> B[Interpolate particles and blend clips]
    G[Keys, rigs and transport guides] --> B
    B --> C[Derive stick rotations and skin matrices]
    C -->|Separate dispatch| D[Shared GPU pose table]
    D --> E[Skin voxel centres]
    C -->|Fused workgroup| E
    E --> F[Existing billboard draw]
```

- [ ] Start with one workgroup per character. Sample particle positions in model space, synchronise, then derive each stick independently. Write the existing pose layout to a GPU-writable table consumed by [compute skinning](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl). Preserve particle-space cross-fades and twist blending. Avoid interpolating matrix elements.
- [ ] Compare a fused workgroup that keeps particles and matrices in shared memory before skinning. For 15 padded positions and 17 matrices this takes 1,328 B before other scratch space. Measure idle lanes, barriers, occupancy, duplicated work for large models and reuse across views. Keep [skinning plus rasterisation](plan_00025_compute_rasterisation.md#stage-6--fuse-skinning-and-rasterisation) a separate variable.
- [ ] Resolve the dependency on [animated bounds](../../../crates/bevy_voxel_anim/src/bounds.rs). Compare pose-first bounds with conservative clip bounds that allow culling before evaluation. Cover motion between keys, blends, outlines and newly visible characters. Keep uncertain bounds visible and advance clocks and events even while culled.
- [ ] Preserve CPU access for plugin consumers, overlays, camera fitting and frozen F12 snapshots. Compare selective CPU sampling with retaining the full CPU path. Avoid synchronous GPU readback in playback. Include the cost of any duplicate evaluation.
- [ ] Compare positions, rotations, skin matrices, bounds and matched images against the CPU reference. Test all rotation methods, the 150°–175° transition, [near reversals and mirrored limbs](../plan_00024_forearm_transport_symmetry.md), loop seams, seeks, reloads and independent clocks. Check precision near thresholds where the CPU uses `f64`. Include [extended rigs](../plan_00020_extended_voxel_rigs.md) when available.

**Decision** — Record the break-even workload, memory cost and numerical differences. Retain a CPU fallback. Recommend a GPU path only if it improves end-to-end playback repeatably while preserving the required pose consumers.

### Other rendering experiments

**Stencil-assisted outlines** — After [Plan 25’s main-only comparison](plan_00025_compute_rasterisation.md#8d36--measure-main-only-rasterisation-and-outlines), consider a hardware alternative if Classic’s sharp edges remain desirable. A stencil test can mask interiors but cannot generate exterior pixels by itself. Compare a masked expansion or screen-space edge pass with the depth-biased reference. Count any second geometry draw, mask generation, attachment transitions and filtering. Test internal limb boundaries, per-owner width and colour, opaque occlusion, overlapping fades, 4× MSAA, Photographrwr and F12 alpha. Keep a visually different result as a separate style unless sample coverage, ownership and depth match Classic.

**Deferred billboard comparisons** — If revisited, compare C1 with B for strip versus indexed instancing, C2 with C3 for six generated vertices versus four unique indexed corners, and C1 with C2 for the combined effects of instance size and vertex work.

| Direction | Why investigate it? | Constraint or first check |
| --- | --- | --- |
| `PrimitiveTopology::PointList` | One vertex per voxel per pass. A possible distant-camera experiment. | [WebGPU point rasterisation](https://www.w3.org/TR/webgpu/#point-rasterization) selects a single pixel. Our portable shader path cannot size that footprint in world units or expand the outline. A fragment shader cannot reach adjacent uncovered pixels. Compare gaps, overcoverage and lost contours at distance before considering a separate level of detail. |
| Native point sprites | A backend with programmable point sizes might approximate the original sprite technique. | Check Vulkan feature support, size limits, clipping, MSAA and portability. Keep a portable fallback. |
| Mesh shaders | Process groups of voxels and emit quad geometry after skinning each centre once. | Check experimental wgpu support, adapter coverage, Bevy integration and fallback costs. |

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Profiling and priorities | `e992a54` · 7 Standard runs, 12 Quick probes, 4 reference PNGs | User selected D2 for prototyping on the feature branch. A remains separate. |
| Stage 2 · Production decision | `14580b2` · 16 Standard runs and matched reference images | User approved making A + D2 permanent. Review the next experiment separately. |
| Stage 3 · Scope | `06a908c` · A + D2 on main | User selected C3 as the sole candidate for this branch. Defer B, C1 and C2. |
| B · Reference renderer | `569c0b0` · Stage 3 parity and 37.7% less cached geometry | User selected C3 for future comparisons. Defer Stage 4 timings and make C3 permanent before Stage 5. |
| Stage 5 · Scope | `c9ea40c` · Shared index buffer on main | Audit the catalogue, then prototype 8-byte records with mandatory signed integer rest positions. Skip the 20-byte and 16-byte alternatives. |
| 5.1 · Compatibility | `6894fa1` · 822 installed candidates and four local or bundled models | User approved skipping the vanilla invisible placeholder during discovery. Use 266 vanilla characters for both Stage 5 builds. |
| 5.2 · Point packing | `c7132db` vs `1256e24` · 12 Standard runs and five PNG pairs | User approved keeping 8-byte records. 12.01 MiB less cached geometry, 20.2% lower median cold entry and no consistent playback change. |
| Stage 6 · Scope | `1256e24` · 8-byte direct renderer | User prioritised point-buffer pooling independently of further draw experiments. Review pooled direct draws before deciding on Stage 6B. |
| Pre-6 · Scope | `20ecf6e` · Planning decision | Retire runtime hollowing before pooling. Preserve the algorithm for a separate offline Rust tool, [hollowrwr](plan_00019_hollowrwr.md). |
| Pre-6.1 · Measurements | Skipped by user request | Proceed directly to Pre-6.2. |
| Pre-6.2 · Renderer and cache | `140e9d4` · [Results](#pre-62--simplify-the-renderer-and-cache) | One current buffer per model. Complete reporting and translation cleanup in Pre-6.3. |
| Pre-6.3 · Counts and reporting | `8e98d58` · [Results](#pre-63--remove-viewer-controls-and-simplify-reporting) | One count per character. Compare scene and cache totals separately. |
| Pre-6 · Full-detail reference | `8e98d58` · [Six Standard runs, captures and checks](#pre-64--verify-and-establish-the-pooling-reference) | Use 266 models and 562,442 points for pooling. Preserve direct indexed draws. Recheck warm-entry variation. |
| 6.1–6.2 · Ownership and uploads | Based on `06c8544` · [Baseline](#61--establish-the-baseline-and-ownership) and [range tests](#62--allocate-and-upload-immutable-ranges) | One page per test catalogue. GPU growth, reuse and recreation verified. Live non-zero draws pending 6.3. |
| 6.3 · Pooled draws | Based on `fe524dd` · [Live range checks](#63--draw-from-the-pool) | Shared offsets enabled. Preserved direct draws, independent poses and capture acknowledgements. User confirmed `cargo dev` passed. Measure in 6.4. |
| Stage 6 · Pooling review | `8e98d58` vs `9181a3a` · [Results](#64-results--9181a3a) · 24 Standard runs | One page for 266 models, stable reuse and identical reference images. No repeatable FPS improvement. User accepted E1 to keep future indirect and multi-draw indirect options open. |
| 6A · Scope | `60dee4f` · [Binding plan](#stage-6a--share-material-bindings) | User chose B then C. Keep direct draws for both comparisons. |
| 6A.1 · Draw ownership | Based on `20f44ab` · [Results](#6a1--separate-draw-ownership-from-materials) | Both passes own their buffers. Five E1 captures matched. Appearance and material sharing remain separate steps. |
| 6A.2 · Per-draw appearance | Based on `f6edb41` · [Results](#6a2--move-appearance-into-the-character-uniform) | Independent appearance verified. Both layouts use a 128-byte stride on the tested device. Five E1 images matched. Compact the character uniform before sharing materials. |
| Pre-6A.3 · Compact character uniform | Based on `e26a644` · [Results](#pre-6a3--compact-the-character-uniform) | 96-byte record with unchanged 128-byte stride. All 15 reference comparisons matched. Proceed to affine and half-precision packing. |
| Pre-6A.3 · Affine and half precision | Based on `8a5c623` · [Results](#64-byte-character-uniform) | 64-byte record and stride on the tested adapter. Use this layout as the control for material sharing. |
| 6A.3 · Shared material ownership | `981866d` · [Results](#6a3--share-the-bevy-material) | User confirmed `cargo dev` passed. One material serves 532 vanilla draws. Use B as the baseline for custom bindings. |
| 6A.4 · [Quick baseline](#6a4--record-a-quick-baseline) | `981866d` · One full-grid run | Retain B for comparison with custom bindings in 6A.6. |
| 6A.5 · [Custom bind groups](#6a5--replace-bevy-materials-with-custom-bind-groups) | `b9eacfe` · Five matching PNGs and GPU lifecycle checks | Preserve C as the two-child baseline. Defer 6A.6–7. |
| 6A.7 · Direct renderer selection | | |
| 6B · [Two-instance draw](#6b1--combine-main-and-outline-data) | User selected this experiment next | Combine main and outline submission before considering batching across characters. |
| 6B.1 · [Packed widths](#6b1--combine-main-and-outline-data) | Based on `bf026b4` · 64-byte stride and five identical PNGs | Retain two submissions until 6B.2. |
| 6B.2 · [One draw](#6b2--submit-both-layers-in-one-draw) | `e336454` · User confirmed `cargo dev` · 266 records occupy 17,024 bytes in the GPU test | Use this revision as the 6C control. Remaining 6B.3–4 checks are open. |
| 6C.1 · [Table and slot lifetime](#6c1--establish-the-table-and-slot-lifetime) | Based on `481ca22` · Workspace 258 passed, 19 ignored · 12 selected GPU and capture tests passed separately | Keep uniforms for the control. Switch draw selection in 6C.2 before measuring upload changes in 6C.3. |
| 6C.2 · [Instance selection](#6c2--select-the-character-with-the-instance-index) | Based on `97901f2` · Five identical PNGs · Workspace 258 passed, 20 ignored · 12 selected GPU and capture tests passed separately, plus the mixed-page experiment | Full uploads remain the control for 6C.3. No timing claims. |
| 6C.3 · [Changed rows](#6c3--upload-only-changed-records) | `d4446f9` · Zero settled character writes in both views · Five matching release images · Seven F12 captures | Carry exact ranges into 6C.4 as the control for adaptive gap merging. |
| 6C.4 · [Upload policy comparison](#6c4d--compare-and-decide) | `1607dde` · 72 Standard sessions · 23 matching images per build · 266 matching catalogue portraits | Approved · 6C closed. Keep `04270cd` with `G = 1, B = 8` as the 6C reference. |
| 7B · Compute skinning | [7B.3](#7b3--measure-and-review) · `4ace439` · 32 Standard runs and repeated captures | Timing differences within noise. Compute retained 9 MB of centres after grid exit. One repeatable side-view pixel difference. Approved proceeding to Plan 27 with vertex/direct as the initial Auto path. |
| 6D · E5 CPU reference | [Step 5](#6d5--compare-direct-and-indirect-submission) · `fd6c61c` · 32 Standard runs, matched draws and pixels | Headless paused median improved. No clear windowed gain. Carry E5 forward as an opt-in reference. |
| 7A · E6 GPU visibility | [7A.3](#7a3--submit-and-compare-with-e5) · `e3eaec3` · Matched images and commands, higher headless frame times | Interactive review passed. Keep E6 opt-in and investigate overhead before 7C. |
| 7A.4 · Submission overhead | [7A.4a](#7a4a--isolate-cpu-costs) · `e3eaec3` · 24 clean runs and 24 diagnostic runs | A–D approved together at 7A.4f. |
| 7A.4b · Single encoder | [A results](#7a4b--a--record-once-and-submit-once) · Based on `436bb5a` · 52 clean runs, 24 diagnostic runs | Review lower CPU costs and the slower exit tail before B. |
| 7A.4c · Bevy submission | [A + B results](#7a4c--b--let-bevy-submit-the-buffer) · Based on `61aa489` · 48 clean runs, 34 corrected diagnostic runs | Approved 3 → 2 queue calls and lower combined CPU costs. Full-grid medians stayed within noise. |
| 7A.4d · Reuse | [C results](#7a4d--c--reuse-unchanged-work) · Based on `de74c90` · 32 clean runs and 13 image pairs | Zero voxel dispatches across 500 steady paused frames. Retained for D. |
| 7A.4e · CPU preparation and uploads | [D results](#7a4e--d--reduce-cpu-preparation-and-uploads) · Based on `1cca39a` · 45 diagnostic and 16 clean runs | Retained. Full-grid playback writes fell from six to one. Frame-time results were inconclusive. |
| 7A.4f · Combined comparison | [Results and fallback checks](#7a4f--compare-and-decide) · `4012c3d` · 64 fresh Standard runs, three queue traces and diagnostic readbacks | Signed off. Retain A+B+C+D as opt-in E6. Both full-grid medians beat original E6 and stayed within variation against E5. |
| 7A.5 · Permanent paths | [Migration and checks](#7a5--make-billboard-paths-permanent) · `84f4e08` · All four paths verified | Signed off for squash merge into main. Start 7C.1 on a separate branch. |
| 7C · Per-voxel visibility | [7C.1](#7c1--measure-which-voxels-contribute) · `8e735d7` · 8.77% and 18.96% of paused full-grid points contributed | Proceed with 7C.2a–b. Review coverage and ownership before compaction or timing. |
| 7C · Coverage and ownership | [7C.2a–b](#7c2ab-results--c6e1916) · `c6e1916` · 1,629 sample differences and 167 missed voxel occurrences | Test conservative retention before compaction. |
| 7C · Conservative visibility | [7C.2c.1](#7c2c1--test-conservative-visibility-before-compaction) · based on `696edae` · all winners retained in 216 frames twice | Used 1/256 px and 4 ULPs in 7C.2c.2. |
| 7C · GPU compaction | [7C.2c.2](#7c2c2--compact-points-and-write-draw-arguments) · based on `238d073` · 23,705 commands per run, zero lost winners | Carried fixed slots and 128 lanes into the redraw. |
| 7C · Indirect redraw | [7C.2c.3](#7c2c3--redraw-through-the-index-remap) · based on `23b3d25` · 216 frames twice, zero sample differences between posed draws | Approved resolved images before benchmark integration. |
| 7C · Resolved images | [7C.2c.4A](#7c2c4--verify-parity-and-measure-the-hybrid-path) · based on `f488330` · 220 frames twice, zero unequal RGBA pixels | Approved benchmark integration. |
| 7C · Benchmark integration | [7C.2c.4B](#7c2c4--verify-parity-and-measure-the-hybrid-path) · based on `59f9fb9` · 133,000 compacted members in the full grid, three paired opaque captures matched | Proceeded to matched comparisons. |
| 7C · Performance | [7C.2c.4C](#7c2c4--verify-parity-and-measure-the-hybrid-path) · `0e4c2f1` · 48 Standard processes, 16 timestamp runs and two command audits | Full-grid GPU time fell, partial-grid GPU time rose. No frame-time win. Review before 7C.3. |
| 7C · Reproducibility | [7C.2b.1](#7c2b1--preserve-the-visibility-research-infrastructure) · Opt-in feature and two 216-frame runs | All counters reproduced. Review before changing the mask. |
| 7C · Surface opacity | [7C.3](#7c3--fade-the-winning-surface) · `93aaea3` · opaque and transparent endpoints matched, half opacity independent of thickness | Positive initial visual feedback. Probe retention and production integration remain open. |
| 7C · Interactive High | [7C.4](#7c4--try-high-in-the-viewer) · User reported at most 3 ms during zoom in the [16 px trial](../plan_00034_voxel_visibility_optimisation.md#16-px-trial). Extreme close-ups still looked unusual. | Keep 16 px for comparison. Pursue Option E for appearance separately from adaptive bypass. |
| Pre-7C.7 · [Promote High](#pre-7c7--promote-voxel-visibility) | `8408af3` → `4a17ab4` · 31 matching captures · 60 Standard runs · User reports `cargo dev` good | [Signed off](#c--verify-and-review) · High opt-in, Auto unchanged. Track early rejection of unsupported strict runs separately. |
| Pre-7C.7D · [DX12 compatibility](#pre-7c7d--investigate-dx12-compatibility-for-high) | `639c934` trial · No missing winners · 31 captures per backend · 48 Standard runs | [Approved](#d3--measure-and-decide) · Prefer Vulkan, allow DX12 High. Keep DX12 GPU-counted submission separate. |
| 7C.7A · [Surface pass design](#architecture-review) | `476c75e` → `f8e0081` · 940 PNGs and 64 raw buffers reproduced · 195 historical build inputs recovered | Signed off. Use hardware depth testing, opaque fallback and the preserved replay patch. [Plan 35](plan_00035_surface_storage.md) will test independent winners for overlapping clouds. |
| 7C.7C · [Viewer opacity preview](#7c7c--preview-and-reverse-the-effect) | Recovery changes based on `0ae0377` · [Six GPU checks per backend](#7c7c4--preview-recovery) · User reported `cargo dev` good on 20 December 2026 | Signed off. Retain the current Medium defaults for comparison with High. |
| 7C.7D · [Cost and correctness](#7c7d6-results) | Based on `bd5a684` · 12 matched opaque scenes · 108 timed processes | Accepted as baseline. Keep High unchanged and test batched gathering first. |
| C · Production recommendation | [Plan 43 · Stage 6](../plan_00043_voxel_renderer_follow_ups.md#stage-6--verify-and-decide) | Transferred on 29 December 2026. No final production sign-off implied. |
| CPU poses A · [Serial controls](#serial-control-results) | `e694bb8` plus test harness · 16 CPU and 16 supervised grid runs | Keep the threaded serial build as B’s control. Preserve guide reuse and compare real rigs separately from fixture conversion. |
| CPU poses B · [Parallel evaluation](#parallel-evaluation-results) | `66d3853` plus test prototype · 45 CPU processes · 13 matching hashes | [Bounds follow-up](#bounds-on-the-posing-worker) · 8 blocks per population. Retain fused bounds for testing. Compare the first matrix reader before adoption. |
| CPU poses B · [Parallel staging](#parallel-pose-staging) | `6cb7de3` plus test prototype · 8 matched blocks · 70 verified cases | Approved for C. Compare 64-row chunks for large populations and keep the current uploader for smaller scenes. |
| CPU poses B · [Shared guides](#shared-transport-guides) | `6f09268` plus prototype · 6 blocks · 4 matching workloads | Approved same-frame miss sharing for C. Keep the worker-local path as control. |
| CPU poses C · [Parity and frame cost](#lab-bench-and-stage-c-recommendation) | `74da96d` plus test harness · 40 supervised scale runs and 16 grid runs | Approved. Keep production ECS playback serial. Use parallel ranges for large standalone fixtures. Revisit the [ECS crossover](#find-the-ecs-crossover) separately. |
