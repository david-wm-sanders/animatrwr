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

### Establish a baseline

- [ ] **Benchmark LAB BENCH before and after each change.** Use the same release build settings, hardware, window size, model count, clip, camera position and VSync setting. Warm up first, then record frame times for playing and paused scenes. Measure grid entry and exit separately from steady playback.

| Revision | Models / clip | Scenario | Median frame time (ms) | 95th percentile (ms) | Notes |
| --- | --- | --- | ---: | ---: | --- |
| Baseline | | Playing | | | |
| Baseline | | Paused | | | |

### Reduce repeated work

- [ ] **Cache [meshes and point buffers](../src/plugins/voxel_anim/spawn.rs) by model handle.** Share immutable geometry while keeping per-character materials independent. Check allocation counts and memory use across repeated grid toggles and model changes.
- [ ] **Skip unchanged [material uploads](../src/plugins/voxel_anim/material.rs).** Measure writes while paused. Frame stepping, cross-fades and `B` / `C` toggles must still update both passes.
- [ ] **Reuse the evaluated pose for [stick drawing](../src/plugins/viewer/debug.rs).** Coordinate with the cross-fade fix above. Compare frame times with `G` on and off and verify that drawing sticks adds no second clip sample.
- [ ] **Reduce [HUD](../src/plugins/viewer/ui/hud.rs) and [search](../src/plugins/viewer/ui/search.rs) allocations.** Avoid rebuilding unchanged labels and result lists. Profile an idle viewer and an open picker, then verify that edits, selection changes and frame statistics still refresh.

### Investigate after profiling

- [ ] **Share [animation sampling](../src/plugins/voxel_anim/animation.rs) across synchronised characters.** Measure how much time is spent finding and interpolating identical frames. Keep model-specific bind poses and independent players correct.
- [ ] **Replace unconditional `NoFrustumCulling` with conservative [animation bounds](../src/plugins/voxel_anim/spawn.rs).** Include animated poses, blends, billboard corners and outline expansion. Compare full-grid and partial-grid views and check for popping at screen edges.
- [ ] **Evaluate instancing or GPU-driven animation only if profiling justifies it.** Identify the limiting CPU or GPU work first. Compare any prototype against the existing [storage-buffer renderer](../assets/shaders/skinned_billboard.wesl), retaining explicit model-local point indices and both render passes.

## Regression checks

- Run `cargo test` for the headless suite and Rustdoc examples.
- With RWR installed, run `cargo test --lib installed_catalog_and_grid -- --ignored --nocapture`.
- For rendering or input changes, follow the [visual checklist](../README.md#rendering-checklist).
