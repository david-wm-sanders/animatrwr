# animatrwr — Voxel rendering and GPU draw strategies

**Status** — Proposed · Stage 1 next · Bevy 0.20.1 · Based on `39f646b`

Can we render the existing voxel point buffers directly, keep the depth-aware outlines and sustain 60 FPS in a fully visible LAB BENCH grid? Investigate frame time, geometry memory and grid entry cost separately. Keep the current renderer available as the reference throughout the experiments.

**First recommendation** — Profile a playing and a paused grid, then test a shared pose buffer with the existing materials. The leading alternative is a procedural four-vertex billboard per voxel in Bevy's opaque phase, with both draws reading the same pose. Pursue indirect drawing if draw submission remains expensive.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Profile the current renderer](#stage-1--profile-the-current-renderer) | Next · Checkpoint A |
| 2 | [Isolate material and mesh costs](#stage-2--isolate-material-and-mesh-costs) | Pending · D and A |
| 3 | [Prototype a custom opaque draw](#stage-3--prototype-a-custom-opaque-draw) | Pending · B |
| 4 | [Compare billboard strategies](#stage-4--compare-billboard-strategies) | Pending · B and C · Checkpoint B |
| 5 | [Compact point records](#stage-5--compact-point-records) | Pending · Independent experiment |
| 6 | [Evaluate shared buffers and indirect draws](#stage-6--evaluate-shared-buffers-and-indirect-draws) | Conditional · E |
| 7 | [Evaluate compute skinning and culling](#stage-7--evaluate-compute-skinning-and-culling) | Conditional · F |
| 8 | [Verify and decide](#stage-8--verify-and-decide) | Pending · Checkpoint C |

## What we draw today

The [geometry cache](../../crates/bevy_voxel_anim/src/cache.rs) filters points on a cache miss. The viewer shares [billboard meshes](../../crates/bevy_voxel_anim/src/mesh.rs) between variants with equal retained point counts. Each variant has its own immutable point buffer. Each spawned character has two [materials](../../crates/bevy_voxel_anim/src/material.rs) with separate copies of the same 17 skin matrices.

The [vertex shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) fetches the rest centre, colour and bone index from storage. It skins the centre, applies the character transform and expands a camera-facing square. The outline uses a larger square with a reverse-Z depth adjustment that preserves its projected size.

| Per retained voxel | Bytes | Purpose |
| --- | ---: | --- |
| Four zero positions | 48 | Default mesh vertex layout |
| Four packed indices and corners | 16 | Model-local point lookup despite Bevy's base vertex offset |
| Six triangle indices | 12 or 24 | 16-bit through 16,384 voxels per mesh, then 32-bit |
| Storage record | 32 | XYZ, unused fourth position component, RGBA, bone index and padding |
| **Total before mesh sharing** | **108 or 120** | Both draws reuse the geometry |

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

The [benchmark](../../src/plugins/viewer/benchmark.rs) counts modified material assets. GPU writes, bind group changes and draw calls need separate measurements. The roughly 7 ms gap includes animation evaluation and other work that changes during playback. The goal is a **playing p95 at or below 16.67 ms** with all characters in view. Record useful partial gains even if the target remains out of reach.

## Options

### A · Remove placeholder positions

Keep the packed attribute, indices and Bevy material. Test a packed-only vertex layout with the unused position removed from the shader. The [earlier investigation](archive/plan_00002_memory_use.md) retained positions for Bevy's default prepass and shadow paths. Try explicitly disabling both on the experimental material and check standalone consumers before changing that contract.

**Benefit** — Saves 48 bytes per voxel in each unique mesh. Existing animated bounds come from source points.

**Risk** — Still builds meshes and updates both materials. Hosts that use shadows or a prepass may need a compatible alternative.

### B · Instance one indexed quad

Bind one shared index buffer containing `[0, 1, 2, 2, 1, 3]`. Issue `draw_indexed(0..6, 0, 0..point_count)` per character per pass. Derive the corner from `vertex_index` and the model-local point from `instance_index` with both draw offsets set to zero.

**Benefit** — Removes all per-model vertex and index allocations, index-width selection and mesh sharing by count. Each model keeps its original point buffer.

**Risk** — The instance index now identifies a voxel. Supply the character transform and pose slot separately to replace `get_world_from_local(in.instance_index)`. Tiny instances may use GPU execution resources inefficiently. Draw count can stay unchanged.

### C · Generate billboards procedurally

Use a triangle strip and `draw(0..4, 0..point_count)`. Generate corners from the low two bits of the vertex index. Compare a second variant using a non-instanced triangle list with `draw(0..point_count * 6, 0..1)`, deriving the point by division by six and the corner from the six-entry pattern.

**Benefit** — No vertex or index buffers. The strip preserves four logical corners. The list tests whether avoiding tiny instances is worthwhile.

**Risk** — The list invokes the vertex shader six times per voxel per pass. Check winding, the shared diagonal, draw-size overflow and local indexing. Use the same character data, colour and depth logic as B.

### D · Share character pose data

Keep static point buffers separate from a persistent dynamic table. Give each character a stable pose slot containing its matrices and shared settings. Test `MeshTag` with the existing material path first. For custom draws include the world transform and explicit slot selection. Keep outline settings separate and freeze independent pose data for F12.

**Benefit** — Both passes can read one pose. The grid's logical matrix data falls from 580,992 to 290,496 bytes per updated frame before other fields. A contiguous upload could avoid hundreds of material changes.

**Risk** — A shared buffer can still be expensive if recreated or rewritten unnecessarily. Measure actual uploads. Handle slot reuse, despawns, buffer growth, paused frames and simultaneous views. Independent point bindings can still prevent batching.

### E · Pool voxel data and submit indirect draws

Allocate immutable model ranges in shared storage. Build per-view draw records that map every voxel instance to the correct character and model range, including multiple characters using the same model. Compare direct draws using the pooled layout with CPU-built indirect commands, then multi-draw. Match indexed commands to B and non-indexed commands to C.

**Benefit** — Compatible draws can share bindings and reduce CPU submission work. Later a compute pass could select visible commands.

**Risk** — Indirect arguments do not select a bind group or supply an arbitrary character ID. Prove the mapping and check adapter support for non-zero first instances, multi-draw and count buffers. Provide a direct fallback. Account for fragmentation, eviction and in-flight frames during package changes.

### F · Pre-skin points with compute

Transform each visible character's retained voxel centres once per pose into a temporary GPU buffer. Let both vertex passes expand the same centres using the active camera. Compare this with skinning in the vertex shader. Test GPU visibility selection separately.

**Benefit** — The full grid could skin 522,838 points once instead of repeating the calculation at each of 4,182,704 logical corners across both draws. Actual shader invocation counts depend on the hardware and draw path.

**Risk** — Extra dispatches, writes, reads and synchronisation may cost more than the saved arithmetic. Budget scratch space per posed character. Culling has little opportunity to help when the whole grid is visible.

### Independent option · Compact the storage record

Start with five 32-bit scalar fields for X, Y, Z, packed RGBA and bone index. Verify 20-byte array stride on both sides. A WGSL `vec3<f32>` changes alignment. Compare a 16-byte variant only after establishing a lossless encoding for supported input or agreeing a precision budget and fallback.

| Geometry layout | Estimated cache payload |
| --- | ---: |
| Existing shared meshes and 32-byte points | 43.19 MiB |
| A · Packed-only meshes and 32-byte points | 26.03 MiB |
| B or C · 32-byte points | 16.02 MiB |
| B or C · 20-byte points | 10.01 MiB |
| B or C · 16-byte points | 8.01 MiB |

Estimates use 524,847 cached points including the initial 2,009-point single character, and 374,952 quads across unique 16-bit meshes. They exclude allocator overhead, pose data, indirect commands and compute scratch space. Measure actual timings separately, since a tighter stride may reduce throughput.

## Delivery stages

```mermaid
flowchart TD
    P[Profile the existing renderer] --> D[D · Share pose data]
    P --> A[A · Remove placeholder positions]
    D --> R{Does a custom draw address a measured cost?}
    A --> R
    R -->|Yes| B[B · Indexed instancing]
    B --> C[C · Procedural strip and list]
    R -->|No| M[Keep the material path]
    C --> S[Compare point layouts]
    M --> S
    S --> E[E · Indirect draws if submission is expensive]
    S --> F[F · Compute if repeated skinning is expensive]
    S --> V[Verify and decide]
    E --> V
    F --> V
```

### Stage 1 — Profile the current renderer

- [ ] Follow the [LAB BENCH skill](../skills/benchmark-lab-bench/SKILL.md). Record revision, adapter, backend, driver, viewport, MSAA, camera, clip, rotation, hollowing and visibility. Run full and partial grids in fresh release processes.
- [ ] Measure CPU animation, bounds, material changes, extraction, preparation, queueing and submission. Capture GPU pass times, draw types, instances, binding changes and vertex and fragment work where counters permit.
- [ ] Compare playing, paused and a controlled frozen-pose upload test. Vary resolution and temporarily suppress outlines as separate diagnostic controls to identify fill and overdraw costs. Keep both passes enabled for acceptance.
- [ ] Save commands, raw timings, traces and fixed-pose reference images under `target/voxel-rendering/<revision>/`. Distinguish instrumented captures from normal timings. Track [grid transition costs](plan_00013_lab_bench_transition_regression.md) separately.

**Checkpoint A** — Review the bottleneck and choose experiments. If CPU animation dominates, investigate it before committing to a renderer rewrite.

### Stage 2 — Isolate material and mesh costs

- [ ] Test D against the unchanged baseline. Count pose updates, actual bytes uploaded, material changes and paused writes. Confirm independent playback, transforms and snapshot poses.
- [ ] Test A separately against the same baseline, including plugin hosts with prepass and shadows enabled. Verify animated culling, cache payload and cold entry time.
- [ ] Keep isolated results before combining improvements. Decide whether the remaining cost justifies a custom draw.

### Stage 3 — Prototype a custom opaque draw

- [ ] Prototype B behind an experimental selection, with the original renderer available for comparison. Reuse Bevy's `Opaque3d` phase, camera, depth target, MSAA and visibility. Start with one character, then two differently transformed characters sharing geometry.
- [ ] Use Bevy's [custom phase item](https://bevy.org/examples/shaders/custom-phase-item/) and [instancing](https://bevy.org/examples/shaders/custom-shader-instancing/) examples as references. Preserve per-view culling and avoid disabling indirect drawing globally.
- [ ] Verify the same main and outline coverage, point order, depth bias and bone colours. Establish a GPU readiness signal for [Photographrwr](../../src/plugins/photographrwr/capture.rs) and preserve [F12 snapshots](../../crates/bevy_voxel_anim/src/snapshot.rs).

### Stage 4 — Compare billboard strategies

- [ ] Compare B, both C variants and the best material configuration using identical points, pose uploads, cameras and passes. Extend to all 267 models and repeated model instances.
- [ ] Record geometry build cost, cache bytes, vertex workload, draw counts and frame times. Check base offsets, large synthetic models around 16,384 voxels and partial-grid culling.

**Checkpoint B** — Select the simplest path with a repeatable benefit. Keep the material path if custom drawing adds complexity without sufficient gains.

### Stage 5 — Compact point records

- [ ] Compare 32-byte and 20-byte records on the selected path. Test stride, channel order, fractional and negative positions, bone limits and multiple consecutive records.
- [ ] Evaluate 16 bytes only if justified. Record precision, supported ranges, additional shader work, image differences and behaviour for external packages.

### Stage 6 — Evaluate shared buffers and indirect draws

- [ ] If CPU submission is significant, compare pooled direct, single indirect and multi-draw with identical visible sets. Verify actual command counts and CPU time saved.
- [ ] Exercise repeated geometry, distinct poses, F5 variants, package switching, cache eviction, buffer growth and the direct fallback on limited adapters.

### Stage 7 — Evaluate compute skinning and culling

- [ ] If vertex work is significant, compare compute and vertex skinning including dispatch time and temporary memory. Check paused reuse, animation changes and simultaneous capture.
- [ ] If visibility work warrants it, compare GPU command selection with existing [animated bounds](../../crates/bevy_voxel_anim/src/bounds.rs) in partial and full grids. Record any missed or duplicated draws.

### Stage 8 — Verify and decide

- [ ] Compare the [outline references](../../docs/outline-baseline/README.md), fixed-pose [Photographrwr](../skills/photographrwr/SKILL.md) PNGs and F12 captures. Inspect transparency, silhouettes, internal contours, joint motion and depth ordering. Explain any pixel differences.
- [ ] Check the single viewer, full and partial grids, all hollowing and rotation methods, skinning bypass, bone colours, sticks, cross-fades, embedded fallback and independent plugin use. Verify resource cleanup and absence of GPU validation errors.
- [ ] Repeat matched Standard runs at least three times per finalist and baseline, alternating order. Report playing and paused median and p95, cold entry, warm transitions, memory and run-to-run variation. Use [headless timings](plan_00014_headless_benchmarking.md) only after calibration against the windowed workload.
- [ ] Run workspace formatting, locked checks, tests and strict Clippy. Document API impacts on mesh construction, materials, cache statistics and capture readiness.

**Checkpoint C** — Decide whether to retain the current renderer, adopt isolated improvements or prepare a production migration. Record skipped experiments and reasons. Keep production defaults unchanged until review.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Profiling and priorities | | |
| B · Material or custom draw | | |
| C · Production recommendation | | |
