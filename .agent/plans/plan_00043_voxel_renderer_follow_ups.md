# animatrwr — Voxel renderer follow-ups

**Status** — Stage 2 complete · Parallel playback opt-in · Bevy threading investigation deferred

Use this plan to pick up an unanswered question without replaying the renderer's development history. [Plan 18](archive/plan_00018_voxel_rendering.md#review-log) preserves the original comparisons. The [render architecture](../../crates/bevy_rwr_anim/docs/render-architecture.md) describes the current paths. Keep Auto on Low and ECS playback serial until separately reviewed.

## Handover

- **Interior contours** — [5A](#5a--interior-contours) is approved for investigation in the order B → D → E. Start with the [horse overlap](plan_00020_extended_voxel_rigs.md#hind-leg-review) independently of the deferred visibility work.

- **Before publication** — Keep both crates private and OIT required. Revisit the [Plan 27 API review](archive/plan_00027_point_cloud_render_strategies.md#5g--document-and-review) for standalone layouts, pose submission, shader compatibility and versioning. Preserve the backend-specific capture hashes and stress observations.
- **Deferred overlap research** — [Plan 47’s deep-stack options](archive/plan_00047_multiple_fading_characters.md#future-research--deep-stacks) remain available after adoption. If more than eight hits per sample become common, try preserving the ninth key, reusing opaque depth and then recording actual contributors. Retain exact replay for arbitrary depth.
- **Resume** — [Plan 25 §9.7H](archive/plan_00025_compute_rasterisation.md#97h--revisit-parallel-cpu-pose-evaluation) owns the ECS crossover. Explicit SIMD is deferred. The separate [Stage 1](#stage-1--qualify-billboard-rendering) investigation remains deferred.
- **Last verified** — [Plan 25 H.6E](archive/plan_00025_compute_rasterisation.md#97h6e--qualify-and-review) at `c63ea21` recorded 96 supervised runs. Workers improved dense motion at 1,024 and 5,000 actors on both APIs.
- **Review** — Reviews B and H approved. Build animatrwr with Bevy threading by default. Keep LAB BENCH poses serial with `WhenVisible`.
- **Next action** — Defer [schedule and pool tuning](archive/plan_00025_compute_rasterisation.md#bevy-threading-overhead) until small-roster latency warrants another investigation. Defer automatic switching, explicit SIMD and Rayon. For Stage 1 separately, verify the [moving-grid test](../../tests/voxel_submission.rs) completes the [supervisor handshake](../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) first.
- **Known issue** — Keep DX12 GPU-counted submission out of recommendations pending [diagnosis](archive/plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity). High uses CPU-counted submission.

Keep the two-ghost, moving-pane and surface comparisons. Check the [retirement inventory](ref/plan_00042_renderer_inventory.md#stage-4b-retirements) for historical filters. See [High and Ultra sign-off](archive/plan_00027_point_cloud_render_strategies.md#26c--verify-and-review), [capture qualification](archive/plan_00025_compute_rasterisation.md#96c--verify-capture-and-export) and [fading](plan_00041_smooth_gpu_indirect_and_model_fades.md) for related work.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| [1](#stage-1--qualify-billboard-rendering) | Can we explain the DX12 failure and trust fallback and reporting? | Proposed first · Review A |
| [2](#stage-2--find-the-ecs-crossover) | When does parallel pose evaluation improve a whole frame? | [H.6E complete](archive/plan_00025_compute_rasterisation.md#97h6e--qualify-and-review) · Opt-in retained |
| [3](#stage-3--reduce-pose-and-upload-work) | Can we avoid or accelerate the remaining CPU work? | Conditional |
| [4](#stage-4--evaluate-poses-on-the-gpu) | Would GPU sampling pay for the extra data and consumers? | Conditional |
| [5](#stage-5--check-visibility-and-sample-costs) | Can High do less work without losing coverage? | Deferred · Coordinate with Plan 34 |
| [5A](#5a--interior-contours) | Can overlapping limbs stay readable without outlining each voxel step? | B first, then D and E |
| [6](#stage-6--verify-and-decide) | Which changes deserve adoption? | Open · Plan 18 Stage 8 and Checkpoint C |

The tracks can run independently. Apply Stage 6 to each candidate before adoption. The [optional comparisons](#optional-comparisons) need a concrete use case.

## Stage 1 — Qualify billboard rendering

- [ ] **DX12 GPU-counted indirect.** Reproduce the [moving-grid failure](archive/plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) on the current build. At 800 × 600, 100,172 of 101,478 foreground pixels became background. Run the ignored [voxel submission test](../../tests/voxel_submission.rs) `gpu_visibility_matches_moving_grid_and_secondary_cameras` under supervision on DX12 and Vulkan. Isolate one camera before adding secondary views. Compare GPU counts, argument contents, view offsets and actual draws. Keep this separate from High's CPU-counted submission and the historical DX12 colour discrepancy.
- [ ] **Fallback.** Exercise missing indirect counts, first-instance support, compute, centre storage and base storage limits. Check the actual path and reason at each step from GPU-counted through CPU-counted, compute direct and vertex direct. Check insufficient resources and recovery. On lower-end or integrated hardware, compare native and emulated multi-draw, memory pressure, frame p95 and capture parity. Record simulated limits separately.
- [ ] **Strict High.** Check whether permanently unsupported runs already fail early. Require a specific reason, non-zero exit and no timings. Keep the readiness timeout for transient compilation and interactive fallback. Include a cold Vulkan start and a 1× MSAA refusal.
- [ ] **F7.** Build on [Plan 27's signed-off fixes](archive/plan_00027_point_cloud_render_strategies.md#26c--verify-and-review). Cycle twice from cold through Off, Counts, point colours and depth. Distinguish queued compilation, genuine fallback and shader errors. Check partial grids in motion, fading exclusions, resizing, F1 and normal F12. Consider debug-level preparation logs and prewarming the three High variants only if the first switch warrants the startup cost.

**Review A** — Record reproducible failures, device coverage and the smallest reliable set of paths. Keep DX12 GPU-counted submission out of recommendations until it passes.

## Stage 2 — Find the ECS crossover

Use [Plan 25 §9.7H](archive/plan_00025_compute_rasterisation.md#97h--revisit-parallel-cpu-pose-evaluation) for the runs and evidence, including batching from Stage 3. SIMD remains deferred. Apply Review H here as Review B. Keep the other Stage 3 questions conditional.

The [274-actor grid](archive/plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation) showed no parallel frame-time win. The 500–5,000 actor standalone fixtures benefited from parallel ranges. Those workloads differ. **512 actors is a test point**, and the switching threshold remains unknown.

- [x] Measure serial ECS frames at 274, 512 and 1,024 evaluated actors, including off-camera actors. Compare synchronised and independent clocks, mixed rigs, pause, clip changes and cold transport guides. [H.1](archive/plan_00025_compute_rasterisation.md#97h1-results) also measured 50 and 5,000 actors.
- [x] Follow [H.1A–E](archive/plan_00025_compute_rasterisation.md#97h1a--reuse-unchanged-paused-poses) for paused poses, bounds, staging and visibility-aware evaluation. Keep clocks and events current for off-camera actors.
- [x] Compare serial and parallel evaluation under `WhenVisible` and `Always` across full, partial and off-centre views. Include selection cost and count actual evaluations.
- [x] Compare serial playback with Bevy workers in 16-actor batches, worker-computed bounds and same-frame guide sharing. Hold worker count, renderer and uploader fixed. Measure 64-row staging separately. Reuse the [retained pose checks](../../crates/bevy_rwr_anim/src/render/raster/tests/scale/poses.rs) for parity. The retired `profile_pose_scale` harness is available at `renderer-research-8a0f4b2` if needed.
- [x] Narrow any crossover with intermediate counts after the worker comparison.
- [x] Grow and shrink the active population at fixed roster size. Compare separate entry and exit thresholds. Check p95, guide lifetime, completion order, bounds, pose hashes and visible results.

- [x] Compare host configuration options and verify the [Bevy threading requirements](archive/plan_00025_compute_rasterisation.md#97h6a--host-contract) in the workspace and a standalone consumer.
- [x] Follow [Plan 25 H.6](archive/plan_00025_compute_rasterisation.md#97h6--production-integration) for production integration and verification. Record the decision here and keep the measurements in Plan 25.

**Review B approved** — Use the startup request and status resources, optional plugin feature and serial fallback. Preserve existing plugin calls and serial defaults. H.6 retained the option for hosts with sustained motion.

## Stage 3 — Reduce pose and upload work

- [ ] After [H.1A](archive/plan_00025_compute_rasterisation.md#97h1a--reuse-unchanged-paused-poses), measure sampling a single clip outside blends on actors that still require evaluation. Preserve seeks, reverse playback, completion events and transitions during pause.
- [ ] Share evaluations only for equivalent rig, clip, time, blend, loop and rotation inputs. Retain individual clocks and events. Include grouping, invalidation and scatter costs when every pose differs.
- [x] Compare contiguous Bevy batches with direct ECS iteration. Include gathering and matrix staging. Defer Rayon `par_chunks_mut` until a separate scheduler comparison is justified.
- [x] Before adopting parallel staging, test skipping unchanged rows without missing new leases, recreated buffers, bypass toggles or pose edits between playback and upload.
- [ ] **Deferred.** Check compiler and glam vectorisation before trying SIMD across compatible characters. Compare scalar, SIMD, workers and both together, including packing, tails, transport branches and cross-fades. Require a portable fallback.
- [ ] Revisit [sparse character uploads](archive/plan_00018_voxel_rendering.md#6c4c-results--04270cd) only if they matter at scale. Compare the retained one-row gap and eight-write cap with gaps alone (128 and 256 rows), adaptive budgets and a single first-to-last dirty span when over budget. Include clustered and widely separated edits. Count clean bytes resent, writes, planning and total frame cost.

## Stage 4 — Evaluate poses on the GPU

- [ ] Compare the best verified CPU path with [particle sampling in compute](archive/plan_00018_voxel_rendering.md#compare-gpu-pose-evaluation-and-fusion). Keep CPU clocks, selection and events. Upload immutable keys, rigs, inverse binds and guides. Trial 32 bytes of changing inputs per actor. Account for residency and actual writes.
- [ ] Start with one workgroup per character. Interpolate particles and blend clips, synchronise, then derive stick rotations and matrices. Compare a reusable pose table with fused skinning in workgroup memory. Measure barriers, occupancy, repeated work across chunks and reuse across views. Hold [rasterisation fusion](archive/plan_00025_compute_rasterisation.md#stage-6--fuse-skinning-and-rasterisation) fixed.
- [ ] Compare pose-derived bounds with conservative clip bounds for early culling. Include newly visible actors, blends and outlines. Preserve CPU access for plugin clients, debug overlays, camera fitting and frozen captures. Cost selective resampling and a full CPU fallback without synchronous readback.
- [ ] Verify positions, rotations, matrices, bounds and images across all rotation methods, 150°–175° transport, [mirrored limbs](plan_00024_forearm_transport_symmetry.md), reversals, seams, seeks, reloads, blends and precision thresholds. Include [17- and 32-matrix rigs](plan_00020_extended_voxel_rigs.md) when available. Report the break-even population.

## Stage 5 — Check visibility and sample costs

[Plan 34’s two-point comparison](plan_00034_voxel_visibility_optimisation.md#3a--establish-current-controls) now covers ties across two point pages and runs, viewport clipping, a wall, the 16 px boundary and camera removal. Both backends lost eight rear body samples to unused Classic outline depth in 3A. The [3B candidate](plan_00034_voxel_visibility_optimisation.md#3b--test-only-the-body-for-standard) restored them on both APIs and passed the [strict Standard test](../../crates/bevy_rwr_anim/src/render/surface/tests/proximity/visibility.rs). [3C](plan_00034_voxel_visibility_optimisation.md#3c--qualify-and-review) qualified body-only visibility at 16 px on Vulkan and DX12. Follow Plan 34 for the current priorities of [opaque High](plan_00034_voxel_visibility_optimisation.md#3e--qualify-the-new-workgroup-order), [opaque Ultra](plan_00034_voxel_visibility_optimisation.md#3f--test-opaque-ultra), then [fades and captures](plan_00034_voxel_visibility_optimisation.md#3g--qualify-fades-and-captures).

- [ ] **Standard on High.** [Plan 27](archive/plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829) delivered the hardware path. Finish [7C.7F's remaining checks](archive/plan_00018_voxel_rendering.md#7c7f--standard-outlines-for-high) for exact per-sample identity and depth across ties, pages and indirect runs. Compare filtered and unfiltered Standard at identical settings. Cover outline-only bounds, walls, overlapping characters, partial fades, F7, 16 px bypass, resize and view removal. Isolate capture, conversion, contour, presentation and peak storage against Classic and Ultra.
- [ ] **Visibility.** Reuse the 3C results and unfiltered Standard reference for outstanding checks. Combined layer tests apply to Classic. [Bypass and reuse](plan_00034_voxel_visibility_optimisation.md#stage-2--reuse-or-bypass-visibility) remain deferred. If resumed, compare whole-view bypass with hysteresis first, then exact reuse. Preserve draw order and check the [original invalidation list](archive/plan_00018_voxel_rendering.md#visibility-reuse-and-projected-footprint), including a moving occluder.
- [ ] **2× versus 4× MSAA.** Confirm actual pipeline support on each API. Compare matching scene, ID, depth and composite sample counts on Medium then High. Each compacted path needs its own same-sample unfiltered control. Check sample positions, depth loops, thin limbs, distant contours, motion shimmer and half opacity. Hold resolution and cutoff fixed. Measure retained points, frame and pass times and actual memory. The [original private pair](archive/plan_00018_voxel_rendering.md#compare-2x-and-4x-msaa) alone would fall from 63.3 to 31.6 MiB at 1080p. Account for additional current attachments separately.

Keep [smooth GPU-indirect and model-specific fades](plan_00041_smooth_gpu_indirect_and_model_fades.md) and [compute rasterisation](archive/plan_00025_compute_rasterisation.md) in their own plans. Review interactive surface opacity separately from visibility. Check the nearest sample per actor and preserve transparency between overlapping actors.

### Other workgroup order experiments

Revisit these only if profiling identifies a significant cost after Plan 34’s contour work. Check exact samples and whole-frame timings on Vulkan and DX12.

- **Transparency resolve.** The [OIT shader](../../crates/bevy_msaa_oit/src/mesh.wgsl) already groups four sample slices per tile slot. Test whether arranging neighbouring occupied tiles together improves locality for sparse coverage and deep stacks. Preserve per-sample depth and transparency order.
- **Regional 64 shading.** The [raster shader](../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) handles the samples together within a tile. Compare row-major dispatch with grouping nearby tiles that read the same regional candidate list. Keep candidate order, tie-breaking and overflow recovery unchanged.

### 5A — Interior contours

Keep the current [Standard and Enhanced depth test](../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) as the control. Freeze the [Plan 20 horse](plan_00020_extended_voxel_rigs.md#hind-leg-review) before tuning. Use frame 43 from both horse revisions, then replay full strides at matched side and three-quarter cameras. Test the pink cowboy, adjacent surfaces, plain voxel stairs and a genuine occlusion as controls. Separate asset intersections from missing contour signals.

- [ ] **B · Gradual depth contrast.** Compare a soft response around the current 2.5-unit step with the hard cutoff. Preserve the same-owner rule, exterior coverage, distance scaling and depth rejection. Check whether small steps accumulate noise, especially at distance and in motion. Review B before adding metadata.
- [ ] **D · Artist-defined groups.** Prototype optional regions in the experimental host. Group connected segments into a limb and compare against one shared body region. Visualise the winning group per sample. Test a side table before changing the eight-byte point layout. Measure storage and lookup cost. A joint change alone should never force a seam.
- [ ] **E · Combine B and D.** Use an allowed group boundary to strengthen a shallow depth edge. Keep continuous joints, equal-depth surfaces and unrelated clouds free of new seams. Compare baseline, B, D and E on the same frames. Verify the untagged path and review the authoring cost before any public API change.

**Decision** — Prefer the simplest variant that restores the upper hind-leg edge without crawling lines or extra creases on controls. Inspect fades, glow, High and Ultra, F12 and Photographrwr before adoption. Measure GPU time and memory separately on Vulkan and DX12. Keep production defaults unchanged until review. Retire an unsuccessful prototype with a small reproducible overlap case.

## Optional comparisons

| Plan 18 work | Reopen only to answer this question |
| --- | --- |
| [Stage 4](archive/plan_00018_voxel_rendering.md#stage-4--compare-billboard-strategies) | Did C3 improve on A + D2 beyond geometry savings? Check [source availability](archive/plan_00023_agent_guidance.md#recovery-gaps) before using both builds from `569c0b0`, 32-byte points and the original 267-model roster. Record vertex invocations, memory, draw and binding counts and independent playback. |
| [6A.6–7](archive/plan_00018_voxel_rendering.md#6a6--measure-c-against-b-and-e1) | What did custom bindings save over E1 and shared materials? Keep two children at `b9eacfe`. Stress page churn, device recreation, retained memory and concurrent capture. |
| [6B.3–4](archive/plan_00018_voxel_rendering.md#6b3--verify-visual-parity-and-visibility) | What changed between two draws and one two-instance draw at `e336454`? Match layer order, depth ties, edge culling, 16,384-quad boundaries, playback and capture before timing. |
| [Geometry](archive/plan_00018_voxel_rendering.md#other-rendering-experiments) | Compare indexed instancing B with strip C1, generated list C2 with indexed C3, then C1 with C2. Consider distant one-pixel points, native point sprites or mesh shaders only with coverage and portability checks. |
| [Batching](archive/plan_00018_voxel_rendering.md#batching-across-characters) | Compare same-model instances, point-count buckets, 32–256-point blocks and render bundles against CPU-built indirect. Measure tail waste, safe indexing and invalidation with mixed clocks. |
| [Stencil-assisted Classic](archive/plan_00018_voxel_rendering.md#other-rendering-experiments) | Can a masked expansion or screen-space edge pass retain sharp boundaries? Include exterior generation, internal edges, ownership, depth, MSAA, fades and export alpha. |

Pre-6.1's runtime hollowing comparison was deliberately skipped. Keep [hollowrwr](archive/plan_00019_hollowrwr.md) offline. Historical measurements require matching inputs and revisions. Record unavailable controls explicitly.

## Stage 6 — Verify and decide

Keep the [two-character reference discrepancy](archive/plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) open. Before attempting historical parity, establish whether the [patched build and original inputs](archive/plan_00023_agent_guidance.md#recovery-gaps) can be recovered. Keep the 266-model ordering trial deferred until its roster matches.

- [ ] Use the [benchmark workflow](../skills/benchmark-lab-bench/SKILL.md) and [hash-first comparison](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). Compare fixed-pose [Photographrwr](../skills/photographrwr/SKILL.md) and F12 captures with approved references. Investigate changed silhouettes, contours, motion, depth and alpha before replacing any evidence.
- [ ] Check single view, full and partial grids, rotation methods, skinning bypass, bone colours, sticks, transitions, embedded fallback, standalone use and resource cleanup. Distinguish automated checks from user review.
- [ ] Alternate at least three matched Standard release runs per finalist and baseline. Compare playing and paused median and p95, the original 16.67 ms playing target, cold entry, warm transitions, memory and variation. Use headless results only for calibrated workloads. Keep diagnostic counters outside timing.
- [ ] Run formatting, locked workspace checks, tests and both strict Clippy checks. Record device support, skipped controls, regressions, API and migration implications for geometry, bindings, cache statistics and capture.

**Review C** — Decide what to retain, defer or reject. Record profile and Auto decisions here against the [Plan 27 baseline](archive/plan_00027_point_cloud_render_strategies.md), visibility findings to Plan 34 and rasterisation evidence to Plan 25. Archiving Plan 18 did not approve a renderer change.

## Review log

| Decision | Evidence | Outcome |
| --- | --- | --- |
| Handover · 29 December 2026 | [Plan 18](archive/plan_00018_voxel_rendering.md) · [Plan 42](archive/plan_00042_renderer_research_cleanup.md#stage-5-results) | Open questions transferred. Keep the existing runtime defaults and known regression references. |
| Stage 2 · Review B approved | [Plan 25 H.5](archive/plan_00025_compute_rasterisation.md#97h5--when-to-use-workers) | Approved fixed batches of 16 actors and independent 64-row staging. Defer dynamic sizing. Consider an advanced plugin override later. The H.6A decision below covers production opt-in. |
| Stage 2 · Host contract | [Plan 25 H.6A](archive/plan_00025_compute_rasterisation.md#97h6a--host-contract) · `c3ee13c` | Approved startup resource, optional plugin feature and serial fallback. Bevy threading becomes the application build default. |
| Stage 2 · Integration | [Plan 25 H.6E](archive/plan_00025_compute_rasterisation.md#97h6e--qualify-and-review) · `c63ea21` | Accept the small-roster overhead for now. Keep Bevy threading enabled and app playback serial. Defer schedule and pool tuning. |
