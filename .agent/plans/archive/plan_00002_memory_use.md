# Memory usage optimisation

**Status** — Phases 2, 3, 5 and 6 complete · Phase 1 next · Bevy 0.20.1

Reduce peak and steady-state memory use while preserving the viewer, LAB BENCH and reusable animation plugin. Track process memory and GPU geometry separately. The first change reduced observed benchmark peak memory by about **50 MB**.

## Progress

| Phase | Deliverable | Status |
| --- | --- | --- |
| 1 | Reproducible memory measurements | Pending |
| 2 | Release CPU geometry after render extraction | Complete |
| 3 | Reduce voxel vector allocations | Complete |
| 4 | Compact billboard geometry | Pending |
| 5 | Investigate releasing processed source points | Complete |
| 6 | Evaluate streaming XML discovery | Complete |
| 7 | Verify memory, rendering and performance | Pending |

Phase 2 shipped before automated measurements. Phase 3 used vector capacity measurements. Establish the Phase 1 baseline before the larger rendering changes. Record evidence and update the phase status before each commit.

## Original memory budget

The original catalogue contained 267 models and 562,443 voxels. Visiting LAB BENCH populated the full [geometry cache](../../../src/plugins/voxel_anim/cache.rs). Estimates below describe one copy of each payload before Phase 2.

| Data | Estimated size | Lifetime |
| --- | ---: | --- |
| Parsed voxel points | 17.2 MiB minimum | Catalogue lifetime |
| Placeholder vertex positions | 25.7 MiB | Cached geometry |
| Point indices | 8.6 MiB | Cached geometry |
| Quad corners | 17.2 MiB | Cached geometry |
| Triangle indices | 12.9 MiB | Cached geometry |
| Shader point buffers | 17.2 MiB | Cached geometry |
| Animation particle positions | 0.58 MiB | Catalogue lifetime |
| Bone uniforms and skeletons | ~1 MiB | While characters are spawned |
| **Identified CPU payload** | **~100 MiB** | **Original full grid** |

These estimates exclude spare capacity, temporary copies, allocator overhead, engine and driver allocations, and GPU residency. They explain only part of the roughly 500 MB originally observed. The allocator may retain freed pages. Executable size alone cannot explain resident memory.

## Phase 1 — Establish memory measurements

- [ ] Extend the [benchmark](../../../src/plugins/viewer/benchmark.rs) on Windows to sample process working set, private bytes and lifetime peak working set. Report MiB. Keep other platforms functional when counters are unavailable.
- [ ] Use a fresh process per run. Record revision, hardware, release settings, preset, model count, clip, viewport, camera, VSync and MSAA. Use Quick for routine checks and Standard for ten complete grid cycles.
- [ ] Sample the checkpoints below outside timed frame samples. Compare settled single-character readings after successive exits to distinguish cache growth from continuing growth.
- [ ] Record the first instrumented revision as the baseline. For a controlled Phase 2 comparison, apply identical instrumentation to both sides of `a280659`.

| Revision / preset | Checkpoint | Working set (MiB) | Private bytes (MiB) | Peak working set (MiB) |
| --- | --- | ---: | ---: | ---: |
| | Application initialisation | | | |
| | Catalogue loaded, single character visible | | | |
| | First grid entry | | | |
| | Steady grid playback | | | |
| | Settled after first exit | | | |
| | Settled after ten cycles (Standard) | | | |

**Acceptance** — Repeated runs produce comparable readings. Peak working set is labelled as cumulative for the process lifetime. Existing timing results remain available.

Suggested commit — `Record Windows process memory at LAB BENCH checkpoints`

## Phase 2 — Release CPU geometry after render extraction

- [x] Set [billboard meshes and shader buffers](../../../src/plugins/voxel_anim/mesh.rs) to `RenderAssetUsages::RENDER_WORLD`.
- [x] Retain strong cache handles and compute bone bounds from the original voxel points independently of extracted mesh data.
- [x] Run `cargo check` and record the initial benchmark observation.

**Evidence** — Commit `a280659` passed `cargo check`. The user observed approximately **50 MB lower peak memory** during benchmarking. The estimated removable CPU payload was **81.5 MiB** at 152 bytes per voxel. The two figures measure different things. The original counter and settled post-exit savings remain unverified.

**Acceptance** — Both immutable assets use render-world-only storage. Phase 7 covers repeated handle reuse and Phase 1 covers precise memory readings.

Committed as `Release CPU copies of voxel geometry after render extraction`

## Phase 3 — Reduce voxel vector allocations

- [x] Measure aggregate point count, capacity and spare bytes across the same catalogue using `(capacity - len) * size_of::<VoxelPoint>()` per model.
- [x] In the [model parser](../../../src/parsing/model.rs), reserve one slot for each first binding to a supported bone before pushing bound points. Keep the public `Vec<VoxelPoint>` type.
- [x] Compare point order, colours, bone assignments and counts. Cover duplicate bindings, unbound voxels and unsupported first bindings in parser tests.

| Parser revision | Models | Points | Capacity (point slots) | Spare bytes |
| --- | ---: | ---: | ---: | ---: |
| Baseline (`fb0dc29`) | 267 | 562,443 | 816,644 | 8,134,432 |
| Phase 3 | 267 | 562,443 | 562,443 | 0 |

**Evidence** — A temporary Windows dev-profile probe parsed the same installed vanilla catalogue in both runs. Each `VoxelPoint` occupied 32 bytes. Binary comparison of the model paths, parse outcomes and ordered point records found identical output, including the exact position and linear RGBA float bits and bone indices. `cargo test --locked`, the installed catalogue and grid test, and `cargo fmt --check` passed.

**Acceptance** — The catalogue saved 254,201 spare point slots, or **7.76 MiB** of vector capacity, with identical parsed points. The measured capacity leaves no spare slots to reclaim with boxed slices.

Suggested commit — `Preallocate voxel point vectors during model parsing`

## Phase 4 — Compact billboard geometry

Change one layout feature at a time. Keep the [mesh builder](../../../src/plugins/voxel_anim/mesh.rs), [material layout](../../../src/plugins/voxel_anim/material.rs), [embedded shader](../../../src/plugins/voxel_anim/skinned_billboard.wesl) and geometry byte accounting in sync.

- [x] Pack the model-local point index and corner into `(point_index << 2) | corner_index`. Decode with `>> 2u` and `& 3u` and reconstruct the original four corners in order.
- [x] Use 16-bit indices through 16,384 voxels per model and 32-bit indices above that. Test both sides of the boundary.
- [x] Check Bevy mesh preparation, pipeline specialisation and animated bounds. Retain placeholder positions for the default prepass and shadow pipelines.
- [ ] Compare reference captures and run the full catalogue after each change. Check for missing limbs, stray points at the origin and GPU validation errors.

| Cumulative layout | Bytes per voxel |
| --- | ---: |
| Original geometry including 32-byte storage record | 152 |
| Packed point and corner | 120 |
| Plus 16-bit triangle indices | 108 |
| Plus removal of placeholder positions | 60 |

**Stage 1 checkpoint** — The installed catalogue and grid test reported 67,493,160 bytes across 267 models at 120 bytes per voxel. The previous layout used 85,491,336 bytes for the same points, a reduction of 17,998,176 bytes (17.16 MiB). The close, crossed, grid and oblique captures matched the accepted 2.5-unit outline references byte-for-byte. The test suite, formatting check and interactive `cargo dev` check passed.

**Stage 2 checkpoint** — The installed catalogue and grid test reported 60,743,844 bytes across the same 267 models at 108 bytes per voxel, saving a further 6,749,316 bytes (6.44 MiB). The same four outline captures matched byte-for-byte. The test suite and formatting check passed. A temporary GPU fixture confirmed that the 16,385th voxel rendered through the 32-bit path. The interactive `cargo dev` check is pending.

**Stage 3 finding** — Bevy 0.20.1 derives vertex count and buffer layout from the available attributes, so mesh preparation can use the packed attribute alone. Both billboard draws set `NoAutoAabb` and use source-derived animated bounds. The billboard material still inherits Bevy's prepass and shadow defaults, whose shared vertex path reads a position at location 0. Retain the placeholder positions to keep that vertex input valid for plugin consumers. The animated bounds, unsafe-transform and installed catalogue tests passed. The retained layout saves 24,747,492 bytes (23.60 MiB) across the reference catalogue relative to the original geometry.

**Acceptance** — Record the actual payload using each model's index width. The theoretical maximum reduction is **49.3 MiB** for the reference catalogue. This primarily reduces GPU payload and temporary construction memory. Do not add it to Phase 2 CPU savings.

Suggested commit — `Compact billboard attributes while preserving model-local point lookup`

## Phase 5 — Investigate releasing processed source points

- [x] Audit readers of [VoxelModelAsset.points](../../../src/assets/mod.rs), including geometry creation, bounds, diagnostics and the public API.
- [x] Evaluate separating animation metadata from source geometry, compression and reloading on demand.
- [x] Compare the live point payload with rebuild costs and API impact, and record the retention decision.

**Decision** — Retain the parsed points in `VoxelModelAsset`. The 267-model catalogue holds 562,443 points, or **17.16 MiB** of live point payload, within the current memory budget. Phase 3 already reclaimed **7.76 MiB** of spare capacity.

- Keeping the points preserves the public `Vec<VoxelPoint>` and gives geometry rebuilds the original input for the mesh, shader buffer and bounds. Compression adds encoding and decoding work. Reloading adds I/O and parsing and requires another recovery path for caller-supplied models with no backing file.
- Animation already reads metadata alone. Separating the assets while keeping both resident reclaims no point payload and adds coordination for handles, reloads and matching skeleton and geometry versions.

The investigation ended with this retention decision. Compression, reloading and GPU device-loss recovery were evaluated as design considerations and did not reach prototype testing.

Suggested commit — `Document voxel source retention and geometry recovery requirements`

## Phase 6 — Evaluate streaming XML discovery

- [x] Measure discovery and loading time, XML bytes read, and process memory.
- [x] Compare an early-exit XML event scanner with a compatibility-preserving scanner that reads through EOF.
- [x] Compare candidate names and order, skip counts, warnings, and selected model with the original scan.

**Decision** — Retain the original [discovery scan](../../../src/discovery.rs). The best compatible prototype reduced the scan's sampled private-bytes peak by **3.77 MiB**. It took longer to reach catalogue readiness in all seven paired runs of the tuning round, and the median process peak through loading stayed near **36.6 MiB**.

Windows headless release measurements used fresh processes in alternating order on the same 267-model install. Values are medians of seven runs per variant in each round. Startup covers discovery setup through external catalogue selection. Sampled scan peaks include the process memory already in use.

| Round / scanner | Discovery (ms) | Loading (ms) | Startup (ms) | Scan XML bytes | Scan working set (MiB) | Scan private bytes (MiB) | Lifetime peak working set through loading (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Initial / original | 122.0 | 591.4 | 709.6 | 82,423,593 | 11.01 | 5.44 | 36.69 |
| Initial / early exit | 222.8 | 593.6 | 814.9 | 68,713,326 | 7.47 | 1.56 | 36.65 |
| Tuning / original | 115.7 | 590.2 | 705.6 | 82,423,593 | 10.12 | 5.44 | 36.66 |
| Tuning / compatible, 64 KiB | 139.2 | 594.4 | 730.9 | 82,423,593 | 7.46 | 1.67 | 36.57 |

Loading read **68,155,913 XML bytes** in every installed-catalogue run. The original tuning runs reached catalogue readiness in 700.8–731.8 ms, and the 64 KiB compatible runs took 722.0–738.1 ms. The compatible 256 KiB and 512 KiB variants took 741.8 and 757.9 ms at the median.

**Parity** — Both prototypes produced the same ordered installed catalogue, skip counts, diagnostics, and selected character. In a mixed fixture catalogue, early exit excluded a file whose markers appeared in a comment and queued a file with invalid UTF-8 after the first stick. The compatible scan reproduced the original candidate list and skip counts. Additional fixtures covered BOMs, declarations, empty skeletons, malformed XML, and markers split across buffer boundaries.

Suggested commit — `Record XML discovery measurements and retain the current scan`

## Phase 7 — Verify memory, rendering and performance

- [ ] Repeat Phase 1 checkpoints with matching conditions. Record median and p95 frame times and grid transition costs in the [performance backlog](../../planning_backlog.md).
- [ ] Verify repeated model changes and ten LAB BENCH cycles reuse cached geometry. Investigate continued growth after the cache is populated.
- [ ] Check animation playback, cross-fades, skinning bypass, bone colours, outlines and culling. Compare against the [accepted outline references](plan_00001_depth_aware_character_outlines.md) after geometry changes.
- [ ] Verify the installed catalogue and embedded fallback. Run the automated checks below.

```powershell
cargo test
cargo test --lib installed_catalog_and_grid -- --ignored --nocapture
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Use `cargo run --release -- --benchmark` for routine Quick checks. Run both Standard views sequentially for final comparisons.

```powershell
cargo run --release -- --benchmark --standard
cargo run --release -- --benchmark --standard --partial-grid
```

| Revision | Peak working set | Settled after exit | Private bytes after exit | Geometry payload | Notes |
| --- | ---: | ---: | ---: | ---: | --- |
| Instrumented baseline | | | | | |
| Final | | | | | |

**Acceptance** — Report memory in MiB, explain remaining growth or performance regressions and confirm visual parity without GPU validation errors.

Suggested commit — `Record memory savings and verify viewer rendering and cache reuse`

## Constraints and ownership findings

- Preserve explicit model-local point indices. Bevy can offset the shader's built-in vertex index when batching meshes.
- Preserve the embedded shader, both billboard draws, animated bounds and independent character materials.
- [Loaders](../../../src/assets/loaders.rs) drop XML strings after parsing. Temporary model and animation structures are released after conversion. The [catalogue](../../../src/plugins/viewer/catalog.rs) moves external assets into typed collections.
- Cloning model, animation, mesh and buffer handles shares their assets. Cached geometry clones include bounds. Player clones can allocate a clip name. Profile before changing these ownership patterns.

## Implementation notes

| Phase | Finding or decision | Evidence or follow-up |
| --- | --- | --- |
| 2 | Render-world-only geometry shipped before instrumentation | `a280659` · user observed ~50 MB lower benchmark peak |
| 3 | Count resolved first bindings to supported bones before reserving | 7.76 MiB less spare vector capacity across 267 models |
| 5 | Retain parsed source points in the model asset | 17.16 MiB of live point payload fits the current budget |
| 6 | Retain whole-file XML discovery | Compatible streaming reduced scan memory and added startup latency with a similar peak through loading |
