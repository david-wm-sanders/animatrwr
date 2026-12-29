# Renderer research inventory · 9e86b55

> **Stage 4B.** The [retirements](#stage-4b-retirements) below supersede the original classifications and temporary Stage 3 holds. For the earlier 4A removals see [exceptions](#exceptions-to-the-family-defaults).

## Stage 4C.3 review

Use `2123fd6` for the original [Plan 35](../archive/plan_00035_surface_storage.md) comparison commands. The live surface tests are under [render/surface/tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/).

| Comparison | Coverage to retain |
| --- | --- |
| Allocation | Basic hybrid shrinks after 60 low-demand frames, remembers the successful peak and regrows after overflow. Retain independent views, interrupted and empty windows, retry limits, the repeated zoom and its last timed overlay check. Retain-only, trim-only, cooldown and prediction were comparison policies. Keep fixed and resolution-aware byte limits separate from the choice of growth policy. |
| Output | Audit records hit, visibility and blend counts alongside colour. Compact provides full-precision colour for the packed half-precision comparison. Padded reserved audit space without writing the extra data. Its D.6 timing comparison is historical. Keep blend, precision, limit and resolve checks. |
| Dense and sparse | Keep both. The dense scan independently checks sparse winner identities and overlay hashes. It also handles allocation failures. A sparse run against itself would miss common errors in the directory and tile addressing. Keep the [3U discrepancy](../archive/plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) open. |

## Stage 4C.1 review

Use `2123fd6` to reproduce the [4B tree](../archive/plan_00042_renderer_research_cleanup.md#4b-results) before these retirements. The six families contain 20 regular and seven ignored checks. No repository launch script or skill selects their historical filters. Plans 35 and 37 record the earlier commands.

[4C.1](../archive/plan_00042_renderer_research_cleanup.md#4c1-results) retained the ignored `float_camera_colour` check, retired the other six ignored checks and removed 21 regular checks including the separate stored-view helper test. One new plugin test and four new OIT tests exercise the retained implementations.

| Family | Coverage to carry forward |
| --- | --- |
| Tile lists and queue | The old append shader, retry allocator and packing headers served the retired queue producer. The live [geometry tests](../../../crates/bevy_msaa_oit/src/geometry.rs) check clipped ranks and cloud-only tiles. [Batching](../../../crates/bevy_msaa_oit/src/gpu/batches.rs), [rectangles](../../../crates/bevy_msaa_oit/src/experimental/rectangles.rs) and [queue admission](../../../crates/bevy_msaa_oit/src/gpu/queued.rs) cover partial tails, overflow and dispatch limits. |
| Stored and regenerated winners | The five-slice replay buffer, XOR cache fill and directory lookup were private to the retired providers. Keep the [mixed view budget](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/mixed.rs), the [cooperative resolver barrier](../../../crates/bevy_msaa_oit/src/experimental.rs), two-ghost ties and the 32-cloud stack. |
| Duplicate OIT geometry | Check participant rejection, bin order and clipping against the actual mesh extractor. Keep the separate live mixed-view tests in `sparse_trial/integration/oit/`. |
| Camera colour | Keep the floating-point stock camera before and after glass, the independent blend comparison and packed overlay checks. The private replacement opaque pass and sRGB failure controls belong to Plan 35. |
| Native OIT | The single-sample control and centre-node broadcast demonstrated lost MSAA coverage. Retain the independent four-sample comparison, moving pane, deep stack, mixed routing and export checks. |
| Occupancy | Only the dense readback measurement used `RWR_OCCUPANCY_PILOT`. The occupancy calculation and clipped-layer assertions still support the sparse surface controls. |

## Stage 4B retirements

Compare the [4A snapshot](../archive/plan_00042_renderer_research_cleanup.md#stage-4a-recovery-snapshot) at `8a0f4b2` with the [4B results](../archive/plan_00042_renderer_research_cleanup.md#4b-results). Run historical filters from the snapshot. Use `62f9a5c` for earlier 4A removals. Counts below exclude moved checks. Each row describes the implementation retired and the coverage that remains available.

| Retired family | Regular | Ignored | Retained coverage or historical scope |
| --- | ---: | ---: | --- |
| Private culling and effect shaders | 4 | 0 | Production depth variants and Standard contour bindings, plus the CPU effect references |
| Standalone tile lists, surface timings and allocation profiles | 0 | 10 | Coverage, tile and admission fixtures. Use the snapshot for profiling alternative dispatches |
| Experimental atlas, wave and work scheduling | 13 | 2 | Scale layout, shader bindings, projection ranges and pose batches |
| Standalone coarse, bone, cluster and page culling | 5 | 8 | Culling masks and depth rejection controls. The three 4A checks for alternative algorithms retire with their kernels |
| Million-point selection, fusion, waves and timing drivers | 9 | 27 | Retained scale limits, pose crossover benchmarks and subgroup checks. Use the snapshot for `profile_pose_scale` |
| Trial camera and `TrialSurface` draw route | 8 | 7 | [Production plugin tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/) cover camera routing, resident inputs, occlusion, composition, recovery and fallback |
| Ghost queue, replay and stored versus regenerated winners | 0 | 25 | Keep the two-cloud comparison below, plus queue and winner controls. Use the snapshot for individual implementation comparisons |
| Sparse mesh batching | 2 | 5 | [OIT crate](../../../crates/bevy_msaa_oit/), native routing, live participant changes and intersection checks |
| Sparse overdraw, masked formats, sorting and tile profiles | 2 | 8 | Capture, mixed resolve, tile union, crossing, deep stacks and `scene_and_export` |
| Sparse outline alternatives and wave probes | 13 | 1 | Production contour bindings, fractional coverage, distance and reuse checks |
| **Retired** | **56** | **93** | **149 filters**, plus one new regular shader check |

**Moves and additions.** Four regular checks in `render::raster::tests::effects::trial` now live in `effects::references` with the same leaf names. The ignored [two-ghost comparison](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/check.rs) is now `render::raster::tests::ghosts::check::verify_bevy_ghosts`. The new `validate_ghost_resolver` validates the assembled mixed WGSL without a GPU. Ordinary and `visibility-probe` lists have identical differences, including ignored status.

## Original inventory

[Plan 42](../archive/plan_00042_renderer_research_cleanup.md#stage-1--classify-the-research) covers 423 tests and 75 shaders. Match the most specific module path first. Counts include the exceptions below. A shader count describes where the source lives, including shaders loaded by other families. Zero often means the family borrows its parent’s fixtures.

**Keep** preserves the case in place. **Move** preserves its name and inputs under the proposed home. **Replace** proposes a named successor against the production renderer and keeps the original until review. **Archive** preserves the source and historical instructions in the snapshot. **Unresolved** keeps the code in place until its consumers and assertions have successors. Never remove a whole subtree based on one row.

## Skinning and dispatch

Start at `render/skinning`. Most entries below `dispatch/tests/standalone/raster` are GPU experiments. At the baseline, the five plugin checks were consumer regressions hidden 20 levels down. This table tracks the original paths.

| Module or subtree | Plans | Regular / ignored | Shaders | Proposed action | Behaviour and dependencies |
| --- | --- | ---: | ---: | --- | --- |
| `skinning/tests + dispatch/tests` | 18 | 2 / 3 | 0 | keep | Skinning slots, device limits, pose reuse and updates |
| `standalone` | 18, 25 | 3 / 1 | 0 | keep | Packed decoder, pose addressing and WESL bindings |
| `raster` | 25, 33, 38 | 6 / 11 | 3 | move | [3C](../archive/plan_00042_renderer_research_cleanup.md#stage-3c--contour-and-effect-interfaces) moved the Standard binding check. [3D](../archive/plan_00042_renderer_research_cleanup.md#stage-3d--raster-coverage-and-depth-priority) moved 4 regular and 8 ignored coverage checks. [3E](../archive/plan_00042_renderer_research_cleanup.md#stage-3e--subgroup-compatibility) moved 1 regular and 2 ignored wave checks to `render::raster::tests::subgroups`. Only the `profile_raster_contention` exception remains. |
| `tiles` | 25 | 3 / 6 | 1 | move 6, keep 3 | [3M](../archive/plan_00042_renderer_research_cleanup.md#stage-3m--tile-masks-and-compact-lists) moved three CPU and three GPU checks to `raster::tests::coverage::tiles`. Keep the three profiles for their six-scene sample, membership and allocation checks. The historical surface and scale trials still share these fixtures. |
| `compact/surface` | 25 | 2 / 0 | 2 | move | [3C](../archive/plan_00042_renderer_research_cleanup.md#stage-3c--contour-and-effect-interfaces) moved both checks to `raster/tests/effects::trial`. Keep the source fixtures with the dense comparisons. |
| `surface/review` | 25 | 3 / 7 | 1 | move 3, keep 7 | [3N](../archive/plan_00042_renderer_research_cleanup.md#stage-3n--surface-projection-and-motion) moved the three CPU checks to `raster::tests::effects::trial`. Keep the seven profiles for image, allocation, projection, capsule and storage comparisons. |
| `timing/culling` | 25 | 14 / 8 | 4 | move 9, keep 13 | [3O](../archive/plan_00042_renderer_research_cleanup.md#stage-3o--culling-and-depth-rejection) moved view masks, depth and coverage checks. Keep five alternative-specific tests and eight ignored controls including the CPU preflight. [3P](../archive/plan_00042_renderer_research_cleanup.md#stage-3p--scale-and-atlas-admission) moved the budget test with atlas admission. |
| `compact/scale` | 25, 38 | 31 / 3 | 4 | move 19, keep 15 | [3P](../archive/plan_00042_renderer_research_cleanup.md#stage-3p--scale-and-atlas-admission) moved 18 ordinary checks and the supervised limits query. Keep 13 trial-specific checks plus the actor tile and sample-work GPU replays. |
| `verify/million` | 18, 25, 38 | 14 / 19 | 0 | move 8, keep 25 | [3Q](../archive/plan_00042_renderer_research_cleanup.md#stage-3q--million-point-workloads) moved five ordinary job, range and draw-table checks and three ignored CPU pose controls. Keep nine trial checks and 16 ignored GPU, timing and preflight controls until Checkpoint B. |
| `fusion/strategy` | 18, 25, 38 | 0 / 15 | 0 | keep 15 | [3R](../archive/plan_00042_renderer_research_cleanup.md#stage-3r--strategy-profiles) keeps three CPU preflights and 12 supervised comparisons with the runner. `worker_pose_batches_match_serial_across_guide_modes` independently protects the pose rows and guide reuse. |
| `strategy/view` | 25, 27 | 3 / 1 | 1 | replace | [3F](../archive/plan_00042_renderer_research_cleanup.md#stage-3f--view-admission-and-routing) maps all four to production reservations and camera routes. Keep the historical adapter, shader and controls pending Checkpoint B and the dependent resident, scene and occlusion reviews. |
| `tests/resident` | 25, 27 | 2 / 3 | 0 | replace | [3G](../archive/plan_00042_renderer_research_cleanup.md#stage-3g--resident-inputs-and-resolution) maps all five to the plugin, including the shared CPU sample reference. Keep the original controls for Checkpoint B. |
| `resolution/plugin` | 25, 27 | 0 / 5 | 0 | move | [3A](../archive/plan_00042_renderer_research_cleanup.md#stage-3a--plugin-regressions) moved all five camera lifecycle, activation and fallback checks to `raster/tests/plugin`. |
| `tests/occlusion` | 25 | 3 / 1 | 2 | replace | [3H](../archive/plan_00042_renderer_research_cleanup.md#stage-3h--opaque-scene-depth) covers current depth bindings and per-sample foreground occlusion. Preserve early gates, reduction kernels and the 64 px threshold in the research snapshot. Keep all four original checks until Checkpoint B. |
| `tests/scene` | 25, 37 | 0 / 3 | 1 | replace 2, keep 1 | [3I](../archive/plan_00042_renderer_research_cleanup.md#stage-3i--scene-composition-and-fading) covers scene depth and fading through the plugin. Keep `verify_bevy_ghosts` and its moving pane, CPU reference and shared providers for Plan 25. Ultra fallback cannot test exact intersections. |
| `ghosts/check/{bins, lists}` | 25, 37 | 2 / 6 | 1 | move 2, keep 6 | [3J](../archive/plan_00042_renderer_research_cleanup.md#stage-3j--mixed-scene-binning-and-tile-lists) moved the shader and two binding and layout tests to `render::test_support::tile_lists`. Keep the four mixed verification filters and two profiling filters for their replay checks. The queue still uses the exact scan after overflow. |
| `lists/queue` | 25, 37 | 2 / 10 | 4 | move 2, keep 8, archive 2 | [3K](../archive/plan_00042_renderer_research_cleanup.md#stage-3k--indirect-tile-queues) moved queue sizing, the packing shader and two CPU tests to `render::test_support::tile_queue`. Keep replay, occupancy, fallback and deep-stack checks. The two diagnostics are already counted below. |
| `check/stored` | 25, 35 | 6 / 2 | 4 | move 6, keep 2 | [3L](../archive/plan_00042_renderer_research_cleanup.md#stage-3l--stored-and-regenerated-winners) moved admission, directory and shader checks into `render::test_support::winners`. Keep the independent dense oracle and two-view recovery. |
| `stored/demand` | 25, 37 | 3 / 9 | 6 | move 3, keep 8, archive 1 | [3L](../archive/plan_00042_renderer_research_cleanup.md#stage-3l--stored-and-regenerated-winners) moved shader, cache fill and replay threshold checks. Keep the direct, cached and independent producer controls. The diagnostic wrapper is already counted below. |
| `stored/paired` | 25 | 1 / 1 | 0 | move 1, keep 1 | [3L](../archive/plan_00042_renderer_research_cleanup.md#stage-3l--stored-and-regenerated-winners) moved the slice layout to `winners::replay`. Keep the matched GPU producer, including direct writes and the occupancy queue. Its Rust filter uses `demand::matched`. |

## Surfaces

Start at `render/surface/tests`. The sparse branch starts at `overlap/visible/review/sparse_trial`. The capture shaders serve nested modules even when those modules own no shader files.

| Module or subtree | Plans | Regular / ignored | Shaders | Proposed action | Behaviour and dependencies |
| --- | --- | ---: | ---: | --- | --- |
| `surface/tests` | 18, 35 | 5 / 17 | 2 | keep | Private surface ownership, alpha, scene depth, parity, lifetime and recovery |
| `proximity` | 39, 41 | 0 / 4 | 0 | keep | Camera capsule, dithering and fade recovery. Preserve the unmarked-camera checks |
| `overlap` | 35, 37 | 2 / 5 | 2 | move 2, keep 5 | [3S](../archive/plan_00042_renderer_research_cleanup.md#stage-3s--surface-overlap-and-visibility) moved per-sample composition and pair layout to [visibility](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility.rs). Keep the independent hardware, atlas and background controls. |
| `overlap/visible` | 18, 35 | 13 / 3 | 4 | move 13, keep 3 | [3S](../archive/plan_00042_renderer_research_cleanup.md#stage-3s--surface-overlap-and-visibility) moved page, tile, gather, sparse, owner and shader checks. Keep shared poses, remapped draws, slot reuse and the installed grid with the High harness. The new compact stride check is outside these baseline totals. |
| `visible/review` | 27, 35, 36 | 3 / 11 | 0 | move 3, keep 11 | [3T](../archive/plan_00042_renderer_research_cleanup.md#stage-3t--surface-review-controls) moved layout limits, per-instance occupancy and diagnostic aggregation. The ordinary suite adds a half-precision rounding check. Keep the camera, profile, grid, recovery and precision controls until Checkpoint B. |
| `sparse_trial` | 35, 36 | 8 / 8 | 0 | move 8, keep 8 | [3U](../archive/plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) moved five input and device checks, two readback checks and sample coverage. The new streamed mask check is additional. Keep parity, demand, recovery, tie, scissor and timing controls with the harness until Checkpoint B. |
| `sparse_trial/motion` | 35, 36 | 45 / 12 | 0 | move 45, keep 12 | [3B](../archive/plan_00042_renderer_research_cleanup.md#stage-3b--shared-admission) moved three account checks. [3V](../archive/plan_00042_renderer_research_cleanup.md#stage-3v--motion-admission-and-retry-limits) moved 32 capacity, lease, growth and replay checks to [visibility/admission](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission.rs) and added a rejection check. [3W](../archive/plan_00042_renderer_research_cleanup.md#stage-3w--streaming-surface-readback) moved three streaming checks to [readback/stream](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/stream.rs) and added a split overlay check. [3X](../archive/plan_00042_renderer_research_cleanup.md#stage-3x--motion-budgets-ordering-and-resize) moved the final seven workload and handover checks and added invalid resize coverage. Keep all 12 supervised controls until Checkpoint B. |
| `sparse_trial/integration` | 35, 37 | 2 / 4 | 0 | move 2, keep 4 | [3Y](../archive/plan_00042_renderer_research_cleanup.md#stage-3y--mesh-intersections-and-sample-ordering) moved crossing panes, MSAA and depth ties to [transparency](../../../crates/bevy_voxel_anim/src/render/surface/tests/transparency.rs) and added a per-cloud sample check. Keep the four wall, pair and native OIT controls until Checkpoint B. |
| `integration/oit` | 37 | 2 / 5 | 0 | move 2, keep 5 | [3Z](../archive/plan_00042_renderer_research_cleanup.md#stage-3z--native-winners-and-msaa-oit-routing) moved the directory and job checks to [oit](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit.rs) and added a compact winner limit check. Keep the five supervised controls for native winners and active plugin routing through Checkpoint B. |
| `integration/capture` | 37 | 3 / 2 | 16 | move 1, keep 2 validators and 2 controls | [Capture](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/capture.rs) shares the pane, node and stack decoder with both GPU producers. One new CPU comparison covers eight layers and overflow. Keep both shader validators with their consumers. |
| `capture/resolve/tiles` | 37 | 13 / 14 | 1 | move 9, keep 4 validators and 14 controls | [Grid and stack](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/tiles.rs), [capacity](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/capacity.rs) and [mixed view leases](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/mixed.rs). Keep the batch, crossing, masks and records validators beside their shaders. |
| `tiles/batch/live` | 37 | 3 / 4 | 0 | move 2, keep 1 validator and 4 controls | [Live mesh](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/oit/live.rs) checks eligibility and sparse bins against a scan. Keep the capture validator with the four live trials. |
| `sparse_trial/outlines` | 33, 38 | 20 / 1 | 16 | move 8, keep 12 validators and 1 control | [Contours](../../../crates/bevy_voxel_anim/src/render/surface/tests/outlines.rs), [jumps](../../../crates/bevy_voxel_anim/src/render/surface/tests/outlines/jumps.rs) and [reuse](../../../crates/bevy_voxel_anim/src/render/surface/tests/outlines/reuse.rs). Split classifier validation from the partial-tile test, adding one more shader-only check. Keep the combined driver through review. |

## Exceptions to the family defaults

Keep the exact `scene_and_export` GPU filter and both serial and parallel controls. Its [export checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/export.rs) compare hardware resolve with four individual lanes and hand premultiplied bytes to [Photographrwr](../../../src/plugins/photographrwr/output.rs) via `RWR_MIXED_RGBA` for `mixed_transparency_png`. Keep the readback and PNG round trip together. See [3AB](../archive/plan_00042_renderer_research_cleanup.md#stage-3ab--tiled-resolve-and-export).

[Stage 4A](../archive/plan_00042_renderer_research_cleanup.md#4a--retire-profiling-filters) retired the **19 ignored timing and diagnostic filters** below. The counts above describe the original inventory. Use the [pre-cleanup tree at `62f9a5c`](https://github.com/david-wm-sanders/animatrwr/tree/62f9a5c121b2165a16419c6d749170b5bd866eb1) for the exact commands, paths and shaders after Stage 3. The [verified source archive](../archive/plan_00042_renderer_research_cleanup.md#restoration-results) predates the Stage 3 moves.

Three profiles also checked results against the unculled replay. Their supervised checks remain as `verify_bone_culling`, `verify_cluster_culling` and `verify_coarse_culling`. They retain the pilot and grid inputs, mask and point comparisons and fallback checks. Use the historical revision for timing output. Shared shaders and fixtures stay with their remaining consumers.

| Plan | Candidates | Why |
| --- | --- | --- |
| 25 | `profile_raster_contention`, `profile_bone_culling`, `profile_cluster_culling`, `profile_coarse_culling` | Historical alternatives to the retained raster and culling paths |
| 25, 38 | `profile_shading_waves`, `profile_wave_fusion`, `profile_adaptive_fusion`, `profile_fused_scatter` | Timing comparisons for alternative wave and fused kernels |
| 25 | `diagnose_bevy_queue`, `diagnose_bevy_stacks`, `diagnose_bevy_cache` | Instrumented diagnostics only. Keep the corresponding qualification and correctness cases pending review |
| 27, 35 | `surface_cost_camera_colour`, `investigate_order`, `compare_budgets`, `sparse_surface_cost`, `dense_4k_gpu_pilot`, `surface_cost` | Historical camera, allocation and timing trials. Keep the admission, retry and precision assertions |
| 37 | `insertion_sort`, `network_sort` | Earlier sort comparisons. Review deep-stack and eight-key replay coverage separately |

## Migration order

1. **[Plugin migration](../archive/plan_00042_renderer_research_cleanup.md#stage-3a--plugin-regressions).** Locate `verify_bevy_plugin`, `verify_bevy_plugin_camera`, `verify_bevy_plugin_fallback`, `verify_bevy_plugin_lifetimes` and `verify_bevy_plugin_recovery` under `render::raster::tests::plugin` (the last two in `plugin::lifetime`). Preserve the bundled arm, late activation, offset and resize, marker removal, missing features, zero budget, multi-camera growth and replacement of resources. Match existing image hashes and report assertions.
2. **[Shared admission](../archive/plan_00042_renderer_research_cleanup.md#stage-3b--shared-admission).** The [test account](../../../crates/bevy_voxel_anim/src/render/test_support/admission.rs) owns byte limits, peak usage and lease reuse. The [sparse adapter](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/shared.rs) still calculates frame costs. Preserve the mixed hardware pair used by the stored comparison until Checkpoint B. The five layout-specific tests moved with the adapter in 3V. The [surface fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests.rs) retains `fade_parameters` and imports the [offscreen helpers](../../../crates/bevy_voxel_anim/src/render/test_support.rs).
3. **Keep live paths reproducible.** Plan 18 still needs the pose crossover controls. Plan 25 needs the scale, pane, ghost and cache baselines. Plan 27 depends on the plugin checks and the separate viewer fixtures. Plan 41 needs Plan 39’s `camera_fade_recovery`, the route controls and the new High F7 mixed-surface test. Preserve the active `bevy_msaa_oit` crate and integrations. Keep historical trials separate from public APIs.
4. **Audit hooks before removing anything.** The ownership helpers `trial_rasters`, `prepare_indirect`, `select_layers`, `draw_colour` and `draw_compact` serve visibility, outline and overlap experiments. Preserve production draw paths and check test-only dispatch counters and `freeze_set` separately. Recheck relative shader includes when moving files. The [renderer guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md) links to the manual cache and standalone resolver.
5. **Migrate filters and documentation.** The [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) links to the sparse trial. The supervisor accepts a caller-provided case label and command. Preserve exact Rust filters and the `RWR_GPU_GUARD`, `RWR_GPU_CASE` and fixture environment contracts. Use archived sources for old commands. A textual match alone is insufficient, as “intersections” in the visibility tool guide refers to geometry.

Local evidence under `target/renderer-cleanup/9e86b55/` includes `tests.csv` (qualified name, source, ignored status, plan and action), `files.csv` (fixtures, includes and environment controls) and `references.csv` (candidate references for review). The latter includes prose. Checkpoint A approved the inventory as a baseline. Leave unresolved cases intact.
