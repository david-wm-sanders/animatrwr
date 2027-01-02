# GPU point cloud optimisation — Hollow voxel models

**Status** — Initial F5 review complete · Faces default and revised HUD awaiting manual review · Automated verification and further experiments paused · Bevy 0.20.1

Target consistent **60 FPS or better** in LAB BENCH with all 267 models visible and no characters culled. Keep the single-character viewer as a full-detail reference. Retain hollowing only if it produces a repeatable playback speedup and passes visual review at the full-grid viewing distance.

## Preliminary measurements

The installed catalogue has 267 models and 562,443 bound points. A read-only scan grouped the integer positions by bone after resolving the first binding. Each additional retained layer repeats the interior test on the preceding interior set. The estimates use 108 bytes per point for the current catalogue.

| Required same-bone neighbours | Layers kept | Removable points | Reduction | Payload saved |
| --- | ---: | ---: | ---: | ---: |
| 6 faces | 1 | 39,605 | 7.04% | 4.08 MiB |
| 6 faces | 2 | 2,093 | 0.37% | 0.22 MiB |
| 6 faces | 3 | 51 | 0.01% | <0.01 MiB |
| All 26 | 1 | 8,305 | 1.48% | 0.86 MiB |
| All 26 | 2 | 146 | 0.03% | 0.02 MiB |

| Visual check | Source | Removable with six faces |
| --- | ---: | ---: |
| `soldier_easter_bunny` | 3,571 | 956 |
| `elf_f` | 2,652 | 683 |
| `costume_panda` | 2,914 | 344 |
| `soldier_agent_female` | 2,009 | 281 |

A voxel's distance from its stick cannot establish enclosure around cavities or irregular limbs. The six face neighbours at ±X, ±Y and ±Z provide a direct test. Points on the same bone share a rigid transform. Counting other bones as cover would remove 24,850 extra points that could become exposed when joints move. Camera-facing billboards still require visual checks at oblique angles.

## Phase 1 — Detect interiors

- [x] Build a temporary occupancy set keyed by bone and integer XYZ. Test each point against the complete original set, keeping source order, colours and bone assignments.
- [x] Preserve full geometry for unsupported grid positions. Compare six and 26 neighbours during development.
- [x] Test solid and hollow cubes, cavities, thin surfaces, isolated points, negative coordinates, adjacent bones and non-grid fallback.
- [x] Measure filtering time and catalogue totals without changing rendering.

**Evidence** — The initial hash set reproduced 39,605 removable points with six neighbours (17.28 ms) and 8,305 with 26 neighbours (17.24 ms). These are individual test-profile measurements for the full catalogue, excluding parsing. The final [filter](../../../crates/bevy_voxel_anim/src/point_cloud.rs) uses a temporary padded grid with one bit per bone per cell. Its ordered output matches the 26-neighbour hash set point-for-point, including colours and bindings. Clouds smaller than 27 points, unsupported positions and sparse volumes over 64 padded cells per point use full geometry.

Suggested commit — `Identify interior voxels using same-bone spatial occupancy`

## Phase 2 — Hollow cached GPU geometry

- [x] Capture full-geometry reference images and matching release benchmarks before enabling filtering.
- [x] Filter only on [cache](../../../crates/bevy_voxel_anim/src/cache.rs) misses in the viewer, including LAB BENCH and the embedded fallback. Keep full geometry for standalone plugin users.
- [x] Build the [mesh and storage buffer](../../../crates/bevy_voxel_anim/src/mesh.rs) from the same ordered slice. Use its length for index width and payload bytes, and release temporary data after creation.
- [x] Keep [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) based on all source points. Verify cache reuse and model invalidation, packed indices, both passes and material independence.

| Full grid | Original | Six faces (initial trial) | 26 neighbours | 26 neighbours + shared meshes |
| --- | ---: | ---: | ---: | ---: |
| GPU points | 562,443 | 522,838 | 554,138 | 554,138 |
| Vertices per pass | 2,249,772 | 2,091,352 | 2,216,552 | 2,216,552 |
| Triangles per pass | 1,124,886 | 1,045,676 | 1,108,276 | 1,108,276 |
| Geometry payload | 57.93 MiB | 53.85 MiB | 57.07 MiB | 43.56 MiB |

**Implementation decision** — The 26-neighbour hash set increased the median first grid entry from 140.242 to 153.620 ms. The bounded grid brought it to 145.337 ms. To offset the remaining first-use cost, share the identical placeholder vertices and indices for models with equal retained counts. Keep per-model bounds and buffers. The last model eviction releases the corresponding mesh from the cache. Across the full catalogue, hollowing saves 896,940 bytes and sharing saves a further 14,171,416 bytes. These are raw geometry payloads.

**Checkpoint** — Six-face removal changed 288 pixels across six of eight captured views. The side view lost colour detail at 68 pixels and the grid gained black pixels. Requiring all 26 neighbours restored the original captures.

Suggested commit — `Remove enclosed same-bone voxels from cached GPU geometry`

## Phase 3 — Report geometry counts

- [x] Cache source and retained point counts and attach them to each successfully spawned character root.
- [x] Show `Voxels: 554,138 / 562,443 (GPU / source)` below FPS. Count each spawned character once including off-screen characters and repeated instances.
- [x] Report source, retained and removed counts and percentage reduction in [benchmark snapshots](../../../src/plugins/viewer/benchmark.rs). Distinguish cache entries from scene instances.

**Checkpoint** — The `cargo dev` Quick run showed 1,896 / 2,009 for the agent and 554,138 / 562,443 for LAB BENCH. Headless tests compare the HUD with actual mesh vertex totals through model changes and both views.

Suggested commit — `Report GPU and source voxel counts in the viewer and benchmark`

## Phase 4 — Verify visual equivalence

- [x] Compare the eight [fixed views](../../../docs/outline-baseline/README.md) against fresh full-geometry captures from the same machine. Inspect silhouettes, interior colours, contours, joints and diagonal gaps.
- [x] Compare close and oblique captures at sampled running, crouching, dancing and cross-fade poses. Check bind pose, bone colours and skeleton overlays.
- [x] Check embedded fallback and full and partial grids. Watch for flicker, clipping and GPU validation errors.

**Evidence** — All eight fixed views matched byte-for-byte with the 26-neighbour rule, including after sharing meshes. An automated `cargo dev` comparison before mesh sharing also reproduced 60 of 60 images across the four visual checks plus `ww2_soldier_ss_radio`. Twelve angles per model included sampled running, crouch, dance and blend poses, bind pose, bone colours and sticks. The embedded fallback showed 1,896 / 2,009 during dancing in `cargo dev`. The partial-grid HUD counted the full scene even when the camera excluded characters. The final renderer produced no GPU validation errors in the fixed views.

## Phase 5 — Benchmark and decide

- [x] Run release Quick checks in both views. Repeat Standard three times per view and configuration under matching conditions. Keep VSync off, sticks off, `running`, 800×600 and the same driver and catalogue.
- [x] Compare playing and paused median and p95 frame times, first grid creation and warm transitions. Verify stable cache misses after warmup and zero paused material writes.
- [x] Run automated checks and record the final decision.

```powershell
cargo run --release -- --benchmark
cargo run --release -- --benchmark --partial-grid
cargo run --release -- --benchmark --standard
cargo run --release -- --benchmark --standard --partial-grid
cargo test
cargo test --lib measure_catalogue_interiors -- --ignored --nocapture
cargo test --lib installed_catalog_and_grid -- --ignored --nocapture
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Baseline `5297aa2` with the same cold-entry timing instrumentation. NVIDIA GeForce RTX 5070 Ti, Vulkan, driver 617.42, release ThinLTO, four codegen units. The table gives the median of each reported statistic over three fresh Standard processes per configuration and view. Each run sampled 500 frames per playback state after warmup and ten grid cycles. The single cold-entry sample per process includes geometry construction and the first five frames.

| Standard, ms | Original full | Final full | Original partial | Final partial |
| --- | ---: | ---: | ---: | ---: |
| Playing median / p95 | 14.794 / 16.101 | 14.899 / 16.001 | 11.199 / 12.681 | 11.371 / 12.049 |
| Paused median / p95 | 8.220 / 9.047 | 8.035 / 8.958 | 5.630 / 6.218 | 5.720 / 6.337 |
| Cold entry, five frames | 140.242 | 131.675 | 120.420 | 113.028 |
| Warm entry median / p95 | 46.729 / 48.438 | 47.303 / 49.060 | 34.786 / 35.999 | 34.745 / 37.213 |
| Exit median / p95 | 11.616 / 13.398 | 11.937 / 14.030 | 10.374 / 11.096 | 10.132 / 11.082 |

**Initial results** — The combined change saved 14.37 MiB (24.81%) of cached geometry and reduced first entry by 8.567 ms full and 7.392 ms partial. Playing medians rose by 0.105 ms full and 0.172 ms partial, while p95 fell in both views. The ranges of playing medians overlap (14.700–14.988 vs 14.879–14.957 full and 10.931–11.325 vs 11.247–12.004 partial). These runs show no clear playback speedup. Individual transitions vary, with full-grid exit median up 0.321 ms and partial-grid exit median down 0.242 ms.

**Checks** — First and last grid snapshots held 267 model entries, 178 meshes, 267 point buffers, 267 misses and 45,675,488 payload bytes. Paused material writes stayed at zero. All 58 library tests including both installed-catalogue tests and three doctests passed. Formatting and diff checks passed. Strict Clippy flagged the existing eight-argument `apply_selection` and `update_results` systems in [search](../../../src/plugins/viewer/ui/search.rs).

## Future work

### Phase 6 — Configure hollowing for LAB BENCH

The [viewer plugin](../../../src/plugins/viewer/mod.rs) sets the LAB BENCH entry default to `Faces`. Automated runs keep the configured filter fixed in the grid. Use `Disabled` as the full-detail baseline for future comparisons.

| Mode | Same-bone coverage required to remove a point | Expected GPU points | Reduction |
| --- | --- | ---: | ---: |
| `Disabled` | Keep every source point | 562,443 | 0% |
| `Faces` | All six face neighbours at ±X, ±Y and ±Z | 522,838 | 7.04% |
| `Neighbours` | All 26 face, edge and corner neighbours | 554,138 | 1.48% |

- [x] Keep one outer layer in both filters. Test each point against the complete original occupancy grid. A six-face enclosure needs at least seven points including the centre, while a 26-neighbour enclosure needs 27.
- [x] Allow interactive comparisons in both views, including the embedded demo. Standalone plugin characters use full geometry.
- [x] Key cached geometry by model and effective filter. Invalidate every variant on model changes. Continue sharing identical billboard meshes by retained count while keeping each variant's point buffer and bounds correct.
- [x] Show `Voxels: 562,443 gpu` for Disabled. Show both counts and the aggregate reduction for Faces (`Voxels: 522,838 gpu / 562,443 src (7.04%)`) and Neighbours (`Voxels: 554,138 gpu / 562,443 src (1.48%)`). Use the same calculation in benchmark output.
- [ ] Test entering and exiting LAB BENCH repeatedly with the same model selected. Check equal GPU and source counts in single view and the expected counts for all three grid configurations.

#### Interactive review checkpoint

Press F5 to cycle Disabled → Faces → Neighbours → Disabled. The selection persists across model and clip changes. X restores Disabled on entering single view and Faces on entering the default grid. Search and automated benchmarks suppress the shortcut.

- [x] Initial `cargo dev` review with Neighbours as the grid default confirmed visible F5 changes in single view, updated grid totals and restored defaults after X transitions. Outlines, colours and skeletons looked correct. At full-grid distance the differences were too subtle to verify every character visually.
- [ ] Repeat with Faces as the grid default. Check the SPECIAL section, reduction percentages, paused poses and moving animations in both views.
- [ ] After manual confirmation, verify filter cycling, cache reuse, playback preservation and HUD formatting with automated tests. Leave coverage experiments and performance runs deferred.

### Phase 7 — Review the one-layer shell and experiment with coverage

- [ ] Compare `Faces` and `Disabled` at the normal zoomed-out full-grid camera, with matching poses, animation times, resolution and MSAA. Start at the current point size of 1.5. Check moving joints, diagonal gaps, colour loss, flicker, silhouettes and internal outlines.
- [ ] **Pause for visual review** if gaps appear. Record the model, pose and camera. Use close-ups to locate the cause and judge the visible impact at benchmark distance. Agree on the next experiment before changing rendering.

If coverage needs improvement, compare each candidate against the original and the unmodified `Faces` run.

1. Increase billboard size to 1.6, then 1.7. Check for thicker silhouettes, obscured details and additional fragment work. Keep animated bounds conservative for both passes.
2. At size 1.5, prototype opacity falloff near billboard edges in the [fragment shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl). Correctly apply the falloff through the material's coverage or blending configuration. Check depth writes, overlapping points, MSAA and outline visibility.
3. Combine the best larger size with edge falloff. Measure whether the added coverage fills gaps without introducing halos or enough overdraw to erase the speedup.
4. Compare `Neighbours` at the original settings as the conservative alternative.

Keep experimental settings local to LAB BENCH. Review each candidate in `cargo dev` before advancing and record visual observations alongside its timing results.

### Phase 8 — Verify consistent full-grid playback

- [ ] Confirm that all 267 characters reach both render passes throughout the timed run. Check actual render visibility independently of the HUD, which counts off-screen characters too. Use the full-grid camera for acceptance.
- [ ] Measure `Disabled` with mesh sharing off and on to isolate its effect. Hold mesh sharing fixed when comparing `Disabled`, `Faces`, `Neighbours` and any visual variants.
- [ ] Run Quick while iterating, then at least three fresh Standard runs per finalist and baseline, alternating configurations under the Phase 5 conditions. Record the filter, point size, falloff and sharing settings.
- [ ] Report playing median, p95 and p99 frame times, plus the count and percentage of frames over the 60 FPS budget (1,000 / 60 ms). Track paused playback and cold and warm transitions separately.

| Full-grid configuration | Median ms | p95 ms | p99 ms | Frames over budget / total | Over budget % | Visual review |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Disabled, sharing off | | | | | | |
| Disabled, sharing on | | | | | | |
| Faces, size 1.5 | | | | | | |
| Neighbours, size 1.5 | | | | | | |

**Decision** — Keep hollowing only if it passes full-grid visual review and improves playing FPS beyond normal run-to-run variation against the matching `Disabled` baseline. Report how often the 16.67 ms budget is exceeded even when the median meets the target. If the gain is inconclusive, use full geometry and evaluate mesh sharing on its own merits.

## Exploration notes — Beyond a one-layer shell

These are candidate experiments for Phases 6–8. The six-face rule removes 7.04% of this catalogue. Further reductions require a way to tell when neighbouring billboards can cover an exposed point, or when a group of points can share a coarser representation at a distance.

### How sensitive is playback to point count?

Before investing in more complex pruning, measure full-grid playback with 100%, 75%, 50% and 25% of the points. Use a deterministic subset per model, retain at least one point per character and keep all 267 characters visible in both passes. Hold the camera, animation, point size, shader and mesh sharing policy fixed. Record actual retained counts and the Phase 8 frame-time metrics.

This diagnostic deliberately sacrifices visual quality. Thinning changes both vertex work and fragment coverage. A small timing difference even at half the points would be a reason to profile other costs before pursuing more elaborate filters.

### Can a different neighbour order help?

The [occupancy filter](../../../crates/bevy_voxel_anim/src/point_cloud.rs) runs on cache misses. A missing neighbour ends the enclosure test early. Changing the order can reduce first-use CPU work while producing exactly the same point cloud and per-frame GPU workload.

- Try opposite face pairs in Z, X, Y order if front and back faces are frequently exposed. Compare with testing each bone's narrowest axis first.
- Treat a point on any outer plane of its bone's bounding box as exposed. Measure whether the extra bounds checks save enough lookups to justify their cost.
- Compare individual lookups with the existing bitwise checks of three adjacent cells at a time. Record filtering time, cold grid entry and exact equality of retained points, colours, bone assignments and order.

### Which neighbours provide enough cover?

| Candidate | Experiment | Failure to check |
| --- | --- | --- |
| Face thresholds | Count 5, 4 or 3 occupied faces out of 6 to estimate potential savings. | A flat exterior can have five occupied faces. A threshold alone can erase the entire surface. |
| Weighted neighbourhood | Give each face weight 4, edge 2 and corner 1, for a maximum of 56. Compare score thresholds alongside directional coverage. | A high score can hide a missing direction or a thin feature. |
| Projected coverage | Project nearby same-bone billboards from representative grid views and bone orientations. Test whether nearer retained quads cover the candidate's footprint. | A point visible through a diagonal opening can disappear at one angle and reappear at another. |

Keep coverage decisions local to each bone. For aggressive pruning, verify coverage against the surviving points so two candidates cannot both rely on each other for cover. Protect silhouettes, cavities, joints, isolated details and colour boundaries. Review moving poses at the full-grid camera and pause on visible gaps.

### How much can billboard size compensate?

At unit spacing in a straight-on view, two neighbouring billboards overlap by their width minus one. Across a missing centre point their centres are two units apart. The table describes the main pass before perspective, rotation and depth effects.

| Width | Adjacent overlap | Gap across one missing point | Quad area increase from 1.5 |
| ---: | ---: | ---: | ---: |
| 1.5 | 0.5 | 0.5 | 0% |
| 1.6 | 0.6 | 0.4 | 13.8% |
| 1.7 | 0.7 | 0.3 | 28.4% |
| 1.8 | 0.8 | 0.2 | 44.0% |
| 2.0 | 1.0 | 0.0 | 77.8% |

Removing 20% of points while increasing width to 1.8 increases summed quad area by about 15%. Measure the cost of overdraw in both passes. A zero gap in this example gives no guarantee at oblique angles.

**Adaptive sizing** — Try width 1.5 for isolated details, silhouettes and thin features, 1.6 for dense surfaces and up to 1.8 beside pruned openings. Compute sizing during cache creation. One padding word in [VoxelGpuPoint](../../../crates/bevy_voxel_anim/src/mesh.rs) could store a size multiplier within the existing 32-byte record. Mirror the layout in the shader, apply the size consistently to both passes and expand animated bounds for the largest billboard.

**Edge falloff** — Keep the centre opaque and soften the outer band of an enlarged billboard. Falloff reduces edge coverage, so test size and falloff independently before combining them. Compare these options during Phase 7.

| Technique | Potential benefit | What to inspect |
| --- | --- | --- |
| Alpha-to-coverage | First candidate with the current 4× MSAA setup | Limited coverage levels, depth and outline interactions, behaviour with MSAA off |
| Alpha blending | Smooth opacity gradient | Sorting, depth writes, overlapping particles and fragment cost |
| Dithered coverage | Can retain opaque depth testing | Noise, shimmer and stability as characters move |

### Can we thin the surface itself?

Start with a one-layer shell and try removing alternating points in flat, densely occupied regions of similar colour. Keep points near sharp changes in orientation or colour, silhouettes and bone boundaries. Test adaptive sizing to cover openings. Compare with the original shell during animation, especially when a flat patch turns edge-on.

For distance-based level of detail (LOD), consider caching several representations per model.

| Level | Representation | Intended view |
| --- | --- | --- |
| 0 | Original points | Single-character reference |
| 1 | Six-face shell | Nearby grid characters |
| 2 | Selectively thinned shell with adaptive sizing | Mid-distance grid characters |
| 3 | Same-bone voxel clusters | Distant grid characters |

For LOD 3, try grouping points in 2×2×2 cells and using their average position and colour. A full cell of eight same-bone points could become one billboard. Check loss of small details, colour bleeding, transitions between levels and the memory cost of extra cached variants. Keep every character visible and animated.

**Suggested order** — Establish point-count sensitivity, then evaluate `Faces` at width 1.5. If visual review reveals gaps, pause and discuss the Phase 7 coverage experiments. If playback benefits from larger reductions, investigate adaptive sizing, directional coverage and selective thinning before adding multiple LODs. Evaluate neighbour ordering separately if cold entry becomes a bottleneck.
