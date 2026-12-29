# Renderer research inventory · 9e86b55

[Plan 42](../plan_00042_renderer_research_cleanup.md#stage-1--classify-the-research) covers 423 tests and 75 shaders. Match the most specific module path first. Counts include the exceptions below. A shader count describes where the source lives, including shaders loaded by other families. Zero often means the family borrows its parent’s fixtures.

**Keep** preserves the case in place. **Move** preserves its name and inputs under the proposed home. **Replace** proposes a named successor against the production renderer and keeps the original until review. **Archive** preserves the source and historical instructions in the snapshot. **Unresolved** keeps the code in place until its consumers and assertions have successors. Never remove a whole subtree based on one row.

## Skinning and dispatch

Start at `render/skinning`. Most entries below `dispatch/tests/standalone/raster` are GPU experiments. At the baseline, the five plugin checks were consumer regressions hidden 20 levels down. This table tracks the original paths.

| Module or subtree | Plans | Regular / ignored | Shaders | Proposed action | Behaviour and dependencies |
| --- | --- | ---: | ---: | --- | --- |
| `skinning/tests + dispatch/tests` | 18 | 2 / 3 | 0 | keep | Skinning slots, device limits, pose reuse and updates |
| `standalone` | 18, 25 | 3 / 1 | 0 | keep | Packed decoder, pose addressing and WESL bindings |
| `raster` | 25, 33, 38 | 6 / 11 | 3 | move | [3C](../plan_00042_renderer_research_cleanup.md#stage-3c--contour-and-effect-interfaces) moved the Standard binding check. [3D](../plan_00042_renderer_research_cleanup.md#stage-3d--raster-coverage-and-depth-priority) moved 4 regular and 8 ignored coverage checks. [3E](../plan_00042_renderer_research_cleanup.md#stage-3e--subgroup-compatibility) moved 1 regular and 2 ignored wave checks to `render::raster::tests::subgroups`. Only the `profile_raster_contention` exception remains. |
| `tiles` | 25 | 3 / 6 | 1 | move 6, keep 3 | [3M](../plan_00042_renderer_research_cleanup.md#stage-3m--tile-masks-and-compact-lists) moved three CPU and three GPU checks to `raster::tests::coverage::tiles`. Keep the three profiles for their six-scene sample, membership and allocation checks. The historical surface and scale trials still share these fixtures. |
| `compact/surface` | 25 | 2 / 0 | 2 | move | [3C](../plan_00042_renderer_research_cleanup.md#stage-3c--contour-and-effect-interfaces) moved both checks to `raster/tests/effects::trial`. Keep the source fixtures with the dense comparisons. |
| `surface/review` | 25 | 3 / 7 | 1 | move 3, keep 7 | [3N](../plan_00042_renderer_research_cleanup.md#stage-3n--surface-projection-and-motion) moved the three CPU checks to `raster::tests::effects::trial`. Keep the seven profiles for image, allocation, projection, capsule and storage comparisons. |
| `timing/culling` | 25 | 14 / 8 | 4 | move 9, keep 13 | [3O](../plan_00042_renderer_research_cleanup.md#stage-3o--culling-and-depth-rejection) moved view masks, depth and coverage checks. Keep five alternative-specific tests and eight ignored controls including the CPU preflight. [3P](../plan_00042_renderer_research_cleanup.md#stage-3p--scale-and-atlas-admission) moved the budget test with atlas admission. |
| `compact/scale` | 25, 38 | 31 / 3 | 4 | move 19, keep 15 | [3P](../plan_00042_renderer_research_cleanup.md#stage-3p--scale-and-atlas-admission) moved 18 ordinary checks and the supervised limits query. Keep 13 trial-specific checks plus the actor tile and sample-work GPU replays. |
| `verify/million` | 18, 25, 38 | 14 / 19 | 0 | move 8, keep 25 | [3Q](../plan_00042_renderer_research_cleanup.md#stage-3q--million-point-workloads) moved five ordinary job, range and draw-table checks and three ignored CPU pose controls. Keep nine trial checks and 16 ignored GPU, timing and preflight controls until Checkpoint B. |
| `fusion/strategy` | 18, 25, 38 | 0 / 15 | 0 | keep 15 | [3R](../plan_00042_renderer_research_cleanup.md#stage-3r--strategy-profiles) keeps three CPU preflights and 12 supervised comparisons with the runner. `worker_pose_batches_match_serial_across_guide_modes` independently protects the pose rows and guide reuse. |
| `strategy/view` | 25, 27 | 3 / 1 | 1 | replace | [3F](../plan_00042_renderer_research_cleanup.md#stage-3f--view-admission-and-routing) maps all four to production reservations and camera routes. Keep the historical adapter, shader and controls pending Checkpoint B and the dependent resident, scene and occlusion reviews. |
| `tests/resident` | 25, 27 | 2 / 3 | 0 | replace | [3G](../plan_00042_renderer_research_cleanup.md#stage-3g--resident-inputs-and-resolution) maps all five to the plugin, including the shared CPU sample reference. Keep the original controls for Checkpoint B. |
| `resolution/plugin` | 25, 27 | 0 / 5 | 0 | move | [3A](../plan_00042_renderer_research_cleanup.md#stage-3a--plugin-regressions) moved all five camera lifecycle, activation and fallback checks to `raster/tests/plugin`. |
| `tests/occlusion` | 25 | 3 / 1 | 2 | replace | [3H](../plan_00042_renderer_research_cleanup.md#stage-3h--opaque-scene-depth) covers current depth bindings and per-sample foreground occlusion. Preserve early gates, reduction kernels and the 64 px threshold in the research snapshot. Keep all four original checks until Checkpoint B. |
| `tests/scene` | 25, 37 | 0 / 3 | 1 | replace 2, keep 1 | [3I](../plan_00042_renderer_research_cleanup.md#stage-3i--scene-composition-and-fading) covers scene depth and fading through the plugin. Keep `verify_bevy_ghosts` and its moving pane, CPU reference and shared providers for Plan 25. Ultra fallback cannot test exact intersections. |
| `ghosts/check/{bins, lists}` | 25, 37 | 2 / 6 | 1 | move 2, keep 6 | [3J](../plan_00042_renderer_research_cleanup.md#stage-3j--mixed-scene-binning-and-tile-lists) moved the shader and two binding and layout tests to `render::test_support::tile_lists`. Keep the four mixed verification filters and two profiling filters for their replay checks. The queue still uses the exact scan after overflow. |
| `lists/queue` | 25, 37 | 2 / 10 | 4 | move 2, keep 8, archive 2 | [3K](../plan_00042_renderer_research_cleanup.md#stage-3k--indirect-tile-queues) moved queue sizing, the packing shader and two CPU tests to `render::test_support::tile_queue`. Keep replay, occupancy, fallback and deep-stack checks. The two diagnostics are already counted below. |
| `check/stored` | 25, 35 | 6 / 2 | 4 | move 6, keep 2 | [3L](../plan_00042_renderer_research_cleanup.md#stage-3l--stored-and-regenerated-winners) moved admission, directory and shader checks into `render::test_support::winners`. Keep the independent dense oracle and two-view recovery. |
| `stored/demand` | 25, 37 | 3 / 9 | 6 | move 3, keep 8, archive 1 | [3L](../plan_00042_renderer_research_cleanup.md#stage-3l--stored-and-regenerated-winners) moved shader, cache fill and replay threshold checks. Keep the direct, cached and independent producer controls. The diagnostic wrapper is already counted below. |
| `stored/paired` | 25 | 1 / 1 | 0 | move 1, keep 1 | [3L](../plan_00042_renderer_research_cleanup.md#stage-3l--stored-and-regenerated-winners) moved the slice layout to `winners::replay`. Keep the matched GPU producer, including direct writes and the occupancy queue. Its Rust filter uses `demand::matched`. |

## Surfaces

Start at `render/surface/tests`. The sparse branch starts at `overlap/visible/review/sparse_trial`. The capture shaders serve nested modules even when those modules own no shader files.

| Module or subtree | Plans | Regular / ignored | Shaders | Proposed action | Behaviour and dependencies |
| --- | --- | ---: | ---: | --- | --- |
| `surface/tests` | 18, 35 | 5 / 17 | 2 | keep | Private surface ownership, alpha, scene depth, parity, lifetime and recovery |
| `proximity` | 39, 41 | 0 / 4 | 0 | keep | Camera capsule, dithering and fade recovery. Preserve the unmarked-camera checks |
| `overlap` | 35, 37 | 2 / 5 | 2 | move 2, keep 5 | [3S](../plan_00042_renderer_research_cleanup.md#stage-3s--surface-overlap-and-visibility) moved per-sample composition and pair layout to [visibility](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility.rs). Keep the independent hardware, atlas and background controls. |
| `overlap/visible` | 18, 35 | 13 / 3 | 4 | move 13, keep 3 | [3S](../plan_00042_renderer_research_cleanup.md#stage-3s--surface-overlap-and-visibility) moved page, tile, gather, sparse, owner and shader checks. Keep shared poses, remapped draws, slot reuse and the installed grid with the High harness. The new compact stride check is outside these baseline totals. |
| `visible/review` | 27, 35, 36 | 3 / 11 | 0 | move 3, keep 11 | [3T](../plan_00042_renderer_research_cleanup.md#stage-3t--surface-review-controls) moved layout limits, per-instance occupancy and diagnostic aggregation. The ordinary suite adds a half-precision rounding check. Keep the camera, profile, grid, recovery and precision controls until Checkpoint B. |
| `sparse_trial` | 35, 36 | 8 / 8 | 0 | move 8, keep 8 | [3U](../plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) moved five input and device checks, two readback checks and sample coverage. The new streamed mask check is additional. Keep parity, demand, recovery, tie, scissor and timing controls with the harness until Checkpoint B. |
| `sparse_trial/motion` | 35, 36 | 45 / 12 | 0 | move 35, review 10, keep 12 | [3B](../plan_00042_renderer_research_cleanup.md#stage-3b--shared-admission) moved three account checks. [3V](../plan_00042_renderer_research_cleanup.md#stage-3v--motion-admission-and-retry-limits) moved 32 capacity, lease, growth and replay checks to [visibility/admission](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission.rs) and added a rejection check. Review ten continuous checks separately. Keep all 12 supervised controls until Checkpoint B. |
| `sparse_trial/integration` | 35, 37 | 2 / 4 | 0 | move | Crossing panes, MSAA and tie references → surface/tests/transparency |
| `integration/oit` | 37 | 2 / 5 | 0 | move | Native winners and active plugin routing → surface/tests/oit |
| `integration/capture` | 37 | 3 / 2 | 16 | unresolved | Mixed capture layout and shader validation. Shared shaders also feed tiling cases |
| `capture/resolve/tiles` | 37 | 13 / 14 | 1 | unresolved | Coverage, ordering, batching, deep meshes and shared output |
| `tiles/batch/live` | 37 | 3 / 4 | 0 | move | Live batching, binning and intersections → surface/tests/oit/live |
| `sparse_trial/outlines` | 33, 38 | 20 / 1 | 16 | unresolved | Separate shipped contour and spacing checks from superseded glow variants |

## Exceptions to the family defaults

Move `scene_and_export` to `surface/tests/oit/export` with its paired control. [Photographrwr](../../../src/plugins/photographrwr/output.rs) consumes its `RWR_MIXED_RGBA` output in `mixed_transparency_png`. Preserve the readback and PNG round trip together.

The following **19 ignored tests** are archive candidates. Keep the shader, input and reference helpers shared with retained cases until their last consumer moves.

| Plan | Candidates | Why |
| --- | --- | --- |
| 25 | `profile_raster_contention`, `profile_bone_culling`, `profile_cluster_culling`, `profile_coarse_culling` | Historical alternatives to the retained raster and culling paths |
| 25, 38 | `profile_shading_waves`, `profile_wave_fusion`, `profile_adaptive_fusion`, `profile_fused_scatter` | Timing comparisons for alternative wave and fused kernels |
| 25 | `diagnose_bevy_queue`, `diagnose_bevy_stacks`, `diagnose_bevy_cache` | Instrumented diagnostics only. Keep the corresponding qualification and correctness cases pending review |
| 27, 35 | `surface_cost_camera_colour`, `investigate_order`, `compare_budgets`, `sparse_surface_cost`, `dense_4k_gpu_pilot`, `surface_cost` | Historical camera, allocation and timing trials. Keep the admission, retry and precision assertions |
| 37 | `insertion_sort`, `network_sort` | Earlier sort comparisons. Review deep-stack and eight-key replay coverage separately |

## Migration order

1. **[Plugin migration](../plan_00042_renderer_research_cleanup.md#stage-3a--plugin-regressions).** Locate `verify_bevy_plugin`, `verify_bevy_plugin_camera`, `verify_bevy_plugin_fallback`, `verify_bevy_plugin_lifetimes` and `verify_bevy_plugin_recovery` under `render::raster::tests::plugin` (the last two in `plugin::lifetime`). Preserve the bundled arm, late activation, offset and resize, marker removal, missing features, zero budget, multi-camera growth and replacement of resources. Match existing image hashes and report assertions.
2. **[Shared admission](../plan_00042_renderer_research_cleanup.md#stage-3b--shared-admission).** The [test account](../../../crates/bevy_voxel_anim/src/render/test_support/admission.rs) owns byte limits, peak usage and lease reuse. The [sparse adapter](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/shared.rs) still calculates frame costs. Preserve the mixed hardware pair used by the stored comparison until Checkpoint B. The five layout-specific tests moved with the adapter in 3V. The [surface fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests.rs) retains `fade_parameters` and imports the [offscreen helpers](../../../crates/bevy_voxel_anim/src/render/test_support.rs).
3. **Keep live paths reproducible.** Plan 18 still needs the pose crossover controls. Plan 25 needs the scale, pane, ghost and cache baselines. Plan 27 depends on the plugin checks and the separate viewer fixtures. Plan 41 needs Plan 39’s `camera_fade_recovery`, the route controls and the new High F7 mixed-surface test. Preserve the active `bevy_msaa_oit` crate and integrations. Keep historical trials separate from public APIs.
4. **Audit hooks before removing anything.** The ownership helpers `trial_rasters`, `prepare_indirect`, `select_layers`, `draw_colour` and `draw_compact` serve visibility, outline and overlap experiments. Preserve production draw paths and check test-only dispatch counters and `freeze_set` separately. Recheck relative shader includes when moving files. The [renderer guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md) links to the manual cache and standalone resolver.
5. **Migrate filters and documentation.** The [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) links to the sparse trial. The supervisor accepts a caller-provided case label and command. Preserve exact Rust filters and the `RWR_GPU_GUARD`, `RWR_GPU_CASE` and fixture environment contracts. Use archived sources for old commands. A textual match alone is insufficient, as “intersections” in the visibility tool guide refers to geometry.

Local evidence under `target/renderer-cleanup/9e86b55/` includes `tests.csv` (qualified name, source, ignored status, plan and action), `files.csv` (fixtures, includes and environment controls) and `references.csv` (candidate references for review). The latter includes prose. Checkpoint A approved the inventory as a baseline. Leave unresolved cases intact.
