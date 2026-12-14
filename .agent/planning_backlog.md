# animatrwr improvement backlog

The plugin refactor and all nine behavioural improvements are complete. Check off each remaining item once its verification steps pass.

## Behavioural improvements

### High priority

- [x] **Keep keyboard input in the [search picker](../src/plugins/viewer/ui/search.rs).** Guard the [stress-test shortcut](../src/plugins/viewer/stress_test.rs) while search is open. Type `xmas` and confirm the query includes `x` and the viewer stays in single-model mode. Close search and confirm `X` still toggles LAB BENCH.
- [x] **Synchronise the [main and outline cameras](../src/plugins/viewer/camera.rs).** Apply projection changes to both cameras when entering and leaving LAB BENCH. Verify matching projection settings after repeated toggles and check outlines at the far corners of the grid.
- [x] **Handle failed [character spawns](../src/plugins/voxel_anim/spawn.rs).** Distinguish assets still loading from failed loads, missing clips and empty models. Report the character and cause once, then stop polling terminal failures. Test that valid delayed loads still spawn both render passes.

### Medium priority

- [x] **Keep [skeleton gizmos](../src/plugins/viewer/debug.rs) aligned during cross-fades.** Draw the blended particle positions used by [pose evaluation](../src/plugins/voxel_anim/animation.rs). Check the start, midpoint and end of a transition with `G` enabled. With `B` enabled, sticks should follow the rest pose.
- [x] **Refresh the [orbit target](../src/plugins/viewer/camera.rs) when selection changes.** Use the selected model's rest-pose midpoint after keyboard selection, picker selection and LAB BENCH exit. Switch between a chick and a soldier and verify the pivot stays fixed during playback.
- [x] **Make [catalogue ordering](../src/plugins/viewer/catalog.rs) deterministic.** Preserve discovery order regardless of asset completion order. Load the same files in different completion orders and compare HUD indices, `K` / `M` navigation and grid placement. Keep `soldier_agent_female` as the preferred selection.
- [x] **Validate [animation compatibility](../src/plugins/viewer/catalog.rs) across all frames.** Every frame in every clip must have the same nonzero particle count as the model. Test mixed frame counts, empty animations and valid assets. Report mismatches and retain the embedded fallback when no compatible pair exists.
- [x] **Make every [search result](../src/plugins/viewer/ui/search.rs) reachable.** Use the wheel, Page Up/Down or Home/End to browse all matches. Verify that a broad query lets users select matches beyond the first 24, including both models and animations.

### Low priority

- [x] **Correct the [HUD shortcut labels](../src/plugins/viewer/ui/hud.rs).** Show `P/N: Previous/next clip` in both modes to match the [controls](../src/plugins/viewer/controls.rs). Check that `P` and Left go back, while `N` and Right go forward.

## Performance improvements

### Single-camera outlines, 2026-12-14

Compared two-camera `79fde0e` with single-camera `7a1e81b` in release mode on the same RTX 5070 Ti (Vulkan 617.42), 800×600, AutoNoVsync, default MSAA, 267 models, `running`, sticks off. Used Standard for both views with 120 warmup frames, 500 samples per state, 10 cycles and 30 settling frames. Partial uses 30% camera distance.

Each renderer ran twice per view, reversing the order on the repeat. The table uses the repeat runs with individually verified zero exit codes. All values are milliseconds. Negative changes are faster. Entry and exit measure five-frame totals. Transition p95 is the slowest of ten samples.

| View | Scenario | Original median | Final median | Change | Original p95 | Final p95 | Change |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full | Playing | 16.126 | 15.420 | -4.4% | 17.111 | 16.585 | -3.1% |
| Full | Paused | 9.095 | 8.476 | -6.8% | 10.228 | 9.304 | -9.0% |
| Full | Entry | 51.270 | 49.430 | -3.6% | 53.036 | 52.220 | -1.5% |
| Full | Exit | 14.457 | 12.418 | -14.1% | 16.161 | 13.200 | -18.3% |
| Partial | Playing | 12.119 | 11.563 | -4.6% | 13.127 | 12.402 | -5.5% |
| Partial | Paused | 6.469 | 5.854 | -9.5% | 7.294 | 6.674 | -8.5% |
| Partial | Entry | 38.362 | 36.051 | -6.0% | 39.708 | 36.339 | -8.5% |
| Partial | Exit | 12.770 | 10.177 | -20.3% | 13.157 | 11.967 | -9.0% |

Both passes through the benchmark showed lower playing and paused medians in both views. Partial entry varied from 0.5% slower on the first run to 6.0% faster on repeat. No matched regression exceeded 10%. The first PowerShell batch returned a nonzero shell status despite complete summaries. All four repeat processes exited successfully.

Every run reported 267,000 playing material writes and zero paused writes. The final renderer retained 267 meshes and 267 buffers from first to last grid, with 2,681 cache hits, 267 misses and 85,491,336 payload bytes at the last entry. These counters measure cached geometry, not total GPU memory.

### Benchmark presets, 2026-12-14

Use Quick by default for routine work. These full-grid release runs used 267 models, `running`, 800×600, AutoNoVsync and sticks off. Elapsed times include startup and shutdown and exclude compilation. Quick measures three grid cycles and Standard measures ten, with five measured frames and 30 settling frames per toggle.

| Preset | Warmup | Samples per state | Elapsed | Playing / paused material writes |
| --- | ---: | ---: | ---: | ---: |
| Quick (default) | 30 | 250 | 10.04 s | 133,500 / 0 |
| Standard (`--standard`) | 120 | 500 | 21.43 s | 267,000 / 0 |

Before reducing the sample counts, Quick took 15.16 s at 300 samples and Standard took 28.32 s at 750. Quick with 250 samples, 60 warmup frames and ten cycles took 13.56 s, including 3.82 s on transitions. Halving its warmup and reducing cycles to three brought the run to 10.04 s.

### Establish a baseline

- [x] **Establish a release baseline for LAB BENCH.** Repeat [the benchmark](../README.md#benchmark-lab-bench) before and after each optimisation using the same settings.

Baseline recorded on 2026-12-13 with `cargo build --release` followed by `target/release/animatrwr.exe --benchmark`. One run on an Intel Core Ultra 7 265KF and NVIDIA GeForce RTX 5070 Ti (Vulkan, driver 617.42), 800×600, `AutoNoVsync`, default grid camera, 267 models using `running`.

| Revision | Scenario | Samples | Median (ms) | 95th percentile (ms) | Unit |
| --- | --- | ---: | ---: | ---: | --- |
| `4ea1e3e` | Playing | 1,500 | 15.618 | 17.601 | One frame |
| `4ea1e3e` | Paused at time zero | 1,500 | 15.671 | 17.771 | One frame |
| `4ea1e3e` | Grid entry | 20 | 179.896 | 185.018 | Five frames total |
| `4ea1e3e` | Grid exit | 20 | 24.767 | 26.901 | Five frames total |

Frame times measure wall time between application updates after 240 warm-up frames per playback state. Transition samples start with the X toggle while paused, exclude the first cold entry and allow 30 settling frames between samples.

### Geometry cache comparison

Three fresh release runs per build on 2026-12-13 with the baseline settings above. Each column reports the median of the three corresponding run statistics. The earlier single baseline run is excluded.

| Scenario | Uncached median (ms) | Cached median (ms) | Uncached P95 (ms) | Cached P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Playing | 15.626 | 15.381 | 18.168 | 16.623 |
| Paused | 15.870 | 15.653 | 17.626 | 16.383 |
| Grid entry, five frames | 182.464 | 75.029 | 191.968 | 77.299 |
| Grid exit, five frames | 25.356 | 14.439 | 27.406 | 15.209 |

Warm grid entry took 59% less time and exit took 43% less. Steady frame times varied between runs, so the small median differences are inconclusive.

Each cached run built 267 meshes and 267 point buffers by the first grid. All 5,360 subsequent character spawns across 20 exit and re-entry cycles reused those assets. The cache retained 85,491,336 bytes (81.5 MiB) of raw geometry for one copy, excluding allocation overhead and additional copies.

Median Windows process private memory sampled at toggle log lines (MiB, uncached → cached) was 553.9 → 552.8 at initial entry, 1,001.3 → 1,005.7 at first exit and 984.9 → 1,025.2 at final re-entry. These are approximate process snapshots, including allocator and renderer effects. They do not measure VRAM.

### Unchanged material comparison

One release run before (`f7573fe`) and one after, with the same 267-model workload. Bevy reported 801,000 material modifications across 1,500 playing frames and zero across 1,500 paused frames after the change. The previous system wrote both materials every frame. These counts describe asset changes, not GPU transfer commands.

| Scenario | Before median (ms) | After median (ms) | Before P95 (ms) | After P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Playing | 15.276 | 15.444 | 16.541 | 17.008 |
| Paused | 15.717 | 8.450 | 16.701 | 9.104 |
| Grid entry, five frames | 74.506 | 48.859 | 76.310 | 50.678 |
| Grid exit, five frames | 14.559 | 13.635 | 15.341 | 15.226 |

### Stick overlay comparison

One release run per setting with the same 267 models and 1,500 frames per state. Append `--sticks` to `--benchmark` for the G overlay. These figures compare overlay visibility on the same build and cannot isolate the gain from reusing joint transforms.

| Scenario | G off median (ms) | G on median (ms) | G off P95 (ms) | G on P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Playing | 15.710 | 15.661 | 17.500 | 16.554 |
| Paused | 8.541 | 8.726 | 9.133 | 9.556 |

### Short benchmark baseline

Use this baseline for future comparisons. The earlier runs above used 240 warm-up frames, 1,500 frames per playback state, 20 cycles and 30 settling frames.

On 2026-12-13 the release viewer completed `--benchmark` in 25.54 seconds including startup and shutdown, excluding compilation. Same hardware and display settings as above, 267 models, `running`, sticks off. The new defaults use 120 warm-up frames, 750 frames per playback state, 10 cycles and 20 settling frames. With 10 transition samples, nearest-rank P95 equals the maximum.

| Scenario | Samples | Median (ms) | P95 (ms) |
| --- | ---: | ---: | ---: |
| Playing | 750 | 15.262 | 16.181 |
| Paused | 750 | 8.510 | 9.376 |
| Grid entry, five frames | 10 | 49.847 | 51.632 |
| Grid exit, five frames | 10 | 13.824 | 17.218 |

Material modifications totalled 400,500 playing and zero paused. Geometry cache misses stayed at 267 from first to last grid.

### HUD and search allocations

A temporary counting allocator measured allocations and reallocations across the headless viewer with 267 models and 556 clips. Idle samples covered 120 updates after 50 warm-up updates. Opening and editing each covered one update. These counts exclude GPU rendering and text layout.

| Scenario | Before | After |
| --- | ---: | ---: |
| Idle viewer | 840 | 120 |
| Open picker with empty query | 18,080 | 5,512 |
| Idle open picker | 840 | 120 |
| Type `a` into the open picker | 11,554 | 4 |

The picker keeps all result rows and lowercase names while filtering, trading retained memory for fewer allocations. It rebuilds the rows when the catalogue, animation source or viewer mode changes.

One release run per build, starting at `734965b`, used the shortened benchmark with **15 settling frames** and sticks off. This comparison is a regression check. The picker stays closed during LAB BENCH.

| Scenario | Before median (ms) | After median (ms) | Before P95 (ms) | After P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Playing | 16.188 | 15.337 | 17.319 | 16.872 |
| Paused | 8.934 | 8.497 | 9.803 | 9.125 |
| Grid entry, five frames | 49.679 | 49.039 | 51.974 | 50.894 |
| Grid exit, five frames | 14.058 | 13.810 | 15.342 | 16.553 |

### Reduce repeated work

- [x] **Cache [meshes and point buffers](../src/plugins/voxel_anim/cache.rs) by model handle.** Share immutable geometry while keeping per-character materials independent. Check allocation counts and memory use across repeated grid toggles and model changes.
- [x] **Skip unchanged [material uploads](../src/plugins/voxel_anim/material.rs).** Measure writes while paused. Frame stepping, cross-fades and `B` / `C` toggles must still update both passes.
- [x] **Reuse the evaluated pose for [stick drawing](../src/plugins/viewer/debug.rs).** Transform each joint once and reuse it across connected lines. The regression test verifies evaluated and rest-pose endpoints without registering any animation assets.
- [x] **Reduce [HUD](../src/plugins/viewer/ui/hud.rs) and [search](../src/plugins/viewer/ui/search.rs) allocations.** Avoid rebuilding unchanged labels and result lists. Profile an idle viewer and an open picker, then verify that edits, selection changes and frame statistics still refresh.

### Investigate after profiling

- [ ] **Share [animation sampling](../src/plugins/voxel_anim/animation.rs) across synchronised characters.** Measure how much time is spent finding and interpolating identical frames. Keep model-specific bind poses and independent players correct.
- [x] **Replace unconditional `NoFrustumCulling` with conservative [animation bounds](../src/plugins/voxel_anim/bounds.rs).** Include animated poses, blends, billboard corners and outline expansion. Compare full-grid and partial-grid views and check for popping at screen edges.
- [ ] **Evaluate instancing or GPU-driven animation only if profiling justifies it.** Identify the limiting CPU or GPU work first. Compare any prototype against the existing [storage-buffer renderer](../assets/shaders/skinned_billboard.wesl), retaining explicit model-local point indices and both render passes.

### Frustum culling comparison

One release run per view before and after enabling bounds, using 267 models, `running`, 15 settling frames and sticks off. The `--partial-grid` camera uses 30% of the default distance. Animation and material updates still run for all characters.

| View / state | Before median (ms) | After median (ms) | Before P95 (ms) | After P95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Full, playing | 15.850 | 15.978 | 17.200 | 16.898 |
| Full, paused | 8.977 | 8.920 | 10.131 | 9.647 |
| Partial, playing | 15.795 | 12.643 | 16.851 | 17.314 |
| Partial, paused | 9.477 | 6.497 | 11.291 | 7.328 |

At four partial-grid camera positions, 354–362 of 534 pass bounds intersected the frustum. Paired GPU captures with culling enabled and disabled were pixel-identical at each position, including two with bind pose and bone colours enabled.

## Regression checks

- Run `cargo test` for the headless suite and Rustdoc examples.
- With RWR installed, run `cargo test --lib installed_catalog_and_grid -- --ignored --nocapture`.
- For rendering or input changes, follow the [visual checklist](../README.md#rendering-checklist).
