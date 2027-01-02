# animatrwr — Optimise GPU voxel visibility

**Status** — Stages 3E–3G approved · Shared Standard scheduling

**Handover** — [3G](#3g--qualify-fades-and-captures) extends adjacent scheduling to all compatible dense Standard dispatches for simplicity. Keep 16 px and 4× MSAA. Revisit [3H](#3h--compare-tile-local-sample-planes) only if profiling implicates sample storage. The small DX12 regression, Stage 4, adaptive bypass and caching remain deferred.

Can we cut Standard contour time by scheduling the four sample groups of each block closer together? Keep sample storage and shading identical while testing dispatch order. Measure the whole frame as well as the filter.

## Progress

| Stage | Experiment | Status |
| --- | --- | --- |
| 1 | [Measure the work](#stage-1--measure-the-work) | Historical two-layer results · Remaining checks assigned below |
| 2 | [Reuse or bypass visibility](#stage-2--reuse-or-bypass-visibility) | Deferred · Checkpoint A if resumed |
| 3 | [Match visibility to the draw](#stage-3--match-visibility-to-the-draw) | [3A controls](#3a--establish-current-controls) approved · [3B body only](#3b--test-only-the-body-for-standard) verified · [3C review](#3c--qualify-and-review) approved |
| 3D | [Profile the Standard contour filter](#3d--profile-the-standard-contour-filter) | Approved |
| 3E | [Qualify the new workgroup order](#3e--qualify-the-new-workgroup-order) | Approved · Opaque High |
| 3F | [Test opaque Ultra](#3f--test-opaque-ultra) | Approved · Small DX12 regression deferred |
| 3G | [Qualify fades and captures](#3g--qualify-fades-and-captures) | Approved · Shared adjacent scheduling |
| 3H | [Compare tile-local sample planes](#3h--compare-tile-local-sample-planes) | Conditional · Only if sample traffic still warrants it |
| 4 | [Simplify interior coverage](#stage-4--simplify-interior-coverage) | Deferred · B if resumed |
| 5 | [Try reduced-resolution depth](#stage-5--try-reduced-resolution-depth) | Proposed |
| 6 | [Reduce competing atomic writes](#stage-6--reduce-competing-atomic-writes) | Proposed · C |
| 7 | [Give each tile one owner](#stage-7--give-each-tile-one-owner) | Conditional |
| 8 | [Fuse the mask and compaction](#stage-8--fuse-the-mask-and-compaction) | Conditional · D |

Keep the [original sweep](#controlled-camera-sweep) for the history of the cutoff. The [High profile](plan_00027_point_cloud_render_strategies.md#25b--give-high-standard-contours), [selection glow](archive/plan_00046_enhanced_outlines.md#6d--regression-checks-and-adoption) and [ordered fades](archive/plan_00047_multiple_fading_characters.md#stage-7--production-adoption) have changed the workload. Stop at the review points below. No decision here changes graphics defaults.

## Why start with visibility?

Historical [7C.2c.4C measurements](archive/plan_00018_voxel_rendering.md#7c2c4--verify-parity-and-measure-the-hybrid-path) during playback at 800 × 600 with 4× MSAA. These are headless GPU timings from before interactive High. Remeasure on the experiment revision.

| Work | Full grid | Closer partial grid |
| --- | ---: | ---: |
| Unfiltered opaque draw | 422.7 µs | 243.2 µs |
| Visibility including clear | 170.1 µs | 329.7 µs |
| ↳ Depth generation | 81.9 µs | 197.0 µs |
| ↳ Mask testing | 74.5 µs | 118.9 µs |
| Compaction and arguments | 7.6 µs | 9.5 µs |
| Compacted opaque draw | 27.4 µs | 55.9 µs |
| Paired change in overall GPU span | −18.5% | +28.1% |

In the closer view, visibility alone took longer than the entire unfiltered opaque draw. At the grid centre the closer camera makes a billboard roughly 3.3× wider and 11.1× larger in area. The camera also changes the visible roster. Isolate footprint, overlap and character count before attributing the regression to any one cause. The full-grid GPU saving did not translate into a reliable playing frame-time improvement.

## Current pipeline and comparison rules

### Baseline at `6fe16e1` and the 3B candidate

```mermaid
flowchart LR
    J[Opaque jobs and posed centres] --> D[Clear and build depth for drawn footprints]
    D --> M[Test the same footprints and OR survivor bits]
    M --> S[Scan in point order]
    S -->|Standard| H[One hardware body instance]
    S -->|Classic| C[Body and biased outline instances]
    H --> F[Filter owners and depth into contours]
    F --> P[Present with optional glow]
    T[Partial actors] --> I[Independent body surfaces and contours]
    I --> O[Blend one or order overlapping fades]
    P --> O
```

- **The draw changed first.** [High selects Standard](../../src/plugins/viewer/camera.rs). [Hybrid dispatch](../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) uses `standard.owns(key.view)` to select a [one-instance scan](../../crates/bevy_animated_pointclouds/src/render/diagnostics/compact.wgsl). [Standard composition](../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) draws body owners and depth after Bevy’s opaque pass. Screen-space contours and glow need those samples. Turning outlines off does not select Classic.
- **Match visibility to the draw.** At `6fe16e1` both rows could retain points and write depth even on Standard. Stage 3A confirmed missing body samples. In 3B [Dispatch::record](../../crates/bevy_animated_pointclouds/src/render/diagnostics/visibility.rs) launches one row for Standard and two for Classic in both passes. [The shader](../../crates/bevy_animated_pointclouds/src/render/diagnostics/visible.wgsl) uses the matching layer count to decode the job and select its [width and depth bias](../../crates/bevy_animated_pointclouds/src/render/diagnostics/projection.wgsl).
- **Scope.** High uses CPU-counted indirect runs with GPU point compaction. The plugin can still compact Classic draws. Ultra rasterises in compute and bypasses this kernel. GPU-counted indirect culls characters separately. Direct captures, F12 and Photographrwr do not need this optimisation. Keep their independent camera behaviour.
- **Fade membership.** Hidden actors contribute nothing. Partial actors use private draws outside the opaque list. High can compact the remaining opaque actors, including while multiple surfaces use [ordered composition](archive/plan_00047_multiple_fading_characters.md#6d--adoption-benchmarks). Keep [automatic reach and explicit overrides](plan_00041_smooth_gpu_indirect_and_model_fades.md#stage-4-verification-on-the-merged-viewer) separate from the pixel cutoff.

### Comparisons

| Path | Purpose |
| --- | --- |
| Unfiltered Standard on identical posed data | Correctness reference. Replay every opaque body in production draw order through the same owner, depth, contour and presentation stages. |
| Shipping High at 16 px | Performance baseline. Check against the reference independently of the candidate. |
| High with body-only visibility | 3B candidate for both depth and mask. Keep the one-instance draw and all later stages fixed. |
| Compact and unfiltered Classic | Protect both instances, biased depth and outline-only winners. Medium indirect provides a Classic cost reference. Its final colours need not match Standard. |

Compare within each backend. Keep pose, clip time, camera, target format, 4× sample positions, viewport, ordering and settings fixed. Report missing winners separately from extra retained points. A retained point can still be occluded. The F7 count is not a count of visible samples.

Follow the [supervised LAB BENCH workflow](../skills/benchmark-lab-bench/SKILL.md). Use fresh outputs under `target/voxel-visibility/<revision>/<experiment>/`. Record the build, roster, settings, adapter, driver, commands and recovery. [Compare hashes first](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) for matching inputs only. Keep concise results and any lasting regression case in the plan. Keep raw captures and timing logs local.

## Stage 1 — Measure the work

The results and commands below describe the original two-instance renderer. Keep the historical tests, flags and timings tied to their revisions. Use [Stage 3A](#3a--establish-current-controls) for new comparisons.

- [x] Compare the running pink cowboy interactively. The [7C.4 user review](archive/plan_00018_voxel_rendering.md#7c4--try-high-in-the-viewer) found roughly 400 → 30 FPS on High while Medium indirect stayed fast at close range. Exact Medium timings were not recorded.
- [x] Try a 64 px per-layer cutoff before timing. In the [visibility shader](../../crates/bevy_animated_pointclouds/src/render/diagnostics/visible.wgsl), keep a point if either layer exceeds 64 px along either axis. Skip that layer’s depth and mask traversal. Preserve the 127 px arithmetic guard and both hardware layers. Based on `a5f0ca2`, all 12 paired RGBA shots matched Medium indirect, including two closer views at 421 × 613. Verified with `cargo test --locked --features visibility-probe --test voxel_submission high_matches_medium_through_camera_and_grid_changes -- --ignored --test-threads=1`.
- [x] Repeat the interactive zoom with High. The user observed a slowdown followed by recovery at extreme zoom. See the [64 px trial](#64-px-trial).
- [x] Try [16 px](#16-px-trial) next and verify image parity across the transition.
- [x] Repeat the interactive zoom and check LAB BENCH. The user reported frame times at or below 3 ms during the single-view zoom, with about 1 ms variation across the range. LAB BENCH also worked. Keep 16 px for now and defer 32 px.
- The outstanding close-up check moves to [3C](#3c--qualify-and-review) with a matching Standard reference. [Plan 41](plan_00041_smooth_gpu_indirect_and_model_fades.md#orbit-near-plane-carryover) separately fixed the orbit near plane carrying into LAB BENCH.
- [x] Replay a fixed camera sweep in release with Medium indirect, original High (127 px) and the 64 px and 16 px trials, then hold identical close poses. Record physical viewport size, active path, estimated widths at the target, depth and mask times and frame times. Look for a crossover independently of the safety limit.
- [x] Add an [offscreen camera sweep](../../tools/voxel-visibility/README.md#sweep-camera-distance) with separate frame, GPU and work counter modes. Verify that every sampled view used native indirect drawing and the requested compaction path.
- [x] Reconcile the sweep with [7C.5 live statistics](archive/plan_00018_voxel_rendering.md#7c5--inspect-live-visibility). The 800 × 600 full and partial grid counts matched the separate atomic counters. The live counts measure retained points across both layers. Use the offline probe for true winners.
- [x] Reproduce full and partial grids and move the camera towards a single paused character with a fixed submitted roster. Hold each camera still at 800 × 600 and 1920 × 1080.
- The pan versus pause comparison moves to [Stage 2](#stage-2--reuse-or-bypass-visibility). Width-binned write counts move to [Stage 6](#stage-6--reduce-competing-atomic-writes).

### 64 px trial

User screenshots from the development build based on `a5f0ca2`, with High and vanilla `running`. The first three readings follow increasing zoom on `soldier_cowboy_pink` (1,923 points).

| View | HUD frame time | HUD FPS |
| --- | ---: | ---: |
| Full character | 2.75 ms | 364.3 |
| Close-up | 7.91 ms | 126.4 |
| Extreme close-up | 2.49 ms | 401.8 |
| LAB BENCH, near and distant characters | 11.75 ms | 85.1 |

The single-character pattern is consistent with more layers skipping traversal as their projected widths exceed 64 px. Zoom also changes how much geometry falls outside the viewport. These are individual HUD readings. They establish neither the exact crossover nor the improvement over 127 px. In the matched sweep, count skipped layers separately from off-screen layers. Keep the mixed-depth grid as a separate case for comparing whole-view and per-layer bypass.

### 16 px trial

Working tree based on `a5f0ca2`. High and compacted benchmarks use a 16 px per-layer limit in the [hybrid pipeline](../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs). The [reference probe](../../tools/voxel-visibility/README.md#try-high-in-the-viewer) keeps the 127 px safety limit for its exact point-list comparison. Skipping a layer can retain extra points even when the final image is identical.

- `cargo test --locked --features visibility-probe --test voxel_submission -- --ignored --test-threads=1` passed all four GPU tests. All 14 viewer shots matched Medium indirect byte for byte. Two new views project main and outline widths at the target to about 14/18 px and 20/25 px.
- `voxel_visibility controls large target/voxel-visibility/a5f0ca2/cutoff16-controls-large --redraw` confirmed zero differences in owners, depth, colour and resolved pixels across six reference cases. Performance remains unmeasured.

**User review.** The 16 px trial resolved the reported slowdown during interactive zoom. These are development-build observations. No matched release timings or separate grid timings were recorded. The user still saw unusual results very close to or inside a model. The cutoff retains oversized points for drawing, so it does not limit their apparent size.

**Decision · [Option D, uniform capsule fade](archive/plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade).** Keep the effect off during cutoff measurements. Evaluate camera distance to each character’s capsule axis once per view. The fade is independent of projected width, screen resolution and the 16 px cutoff.

- [x] Exclude partially faded characters from opaque occluders and skip fully hidden characters for that view. Restore ordinary eligibility at full proximity opacity, respecting other effects. Invalidate cached visibility when occluder membership changes.
- [x] Check background winners against unfiltered drawing with the same fade. Cross the fade range and 16 px cutoff independently in both directions. Verify that a second view keeps its own occluders.

**Original 8–20 unit opt-in check · `a308fa7` plus [7C.7E](archive/plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade).** The renderer rebuilds indirect membership before compaction every frame. No cached occluders survive a change. The [camera case](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs) crossed 20 → 14 → 8 → 14 → 20 units at 45°, 10° and 45° vertical FOV. At the midpoint the rear panda’s central billboards project to roughly 4 → 21 → 4 px. High compacted both opaque draws at 20 and only the panda at 14 and 8. All captures matched unfiltered Medium direct and indirect on both backends. A second camera restored ordinary indirect submission in both views and retained its own opaque cowboy. The independent 16 px limit is unchanged.

**12.5–25 unit trial.** Repeated the 45° → 10° → 45° check at 25 → 18.75 → 12.5 → 18.75 → 25 units. All 20 camera hashes matched across the same six paths. The 16 px cutoff remains independent.

### Controlled camera sweep

Working tree based on `21a2a69`. Ran the [release sweep](../../tools/voxel-visibility/README.md#sweep-camera-distance) on an RTX 5070 Ti, Vulkan 617.42, 4× MSAA. Paused vanilla `soldier_cowboy_pink` at 0.35 s of `running`, facing the camera at 22 fixed distances from 160 to 6 units. The target was `(0, 29, 0)`. Each process finished with both grid views. All sampled views verified native indirect drawing and the requested compaction state. No fade or adaptive bypass.

```powershell
cargo build --release --locked --features visibility-probe --example visibility_sweep
python tools/voxel-visibility/sweep/sweep.py --output target/voxel-visibility/21a2a69/sweep02
```

**Evidence.** In the ignored output folder open `index.html` or inspect `summary.csv`, `runs.csv` and `manifest.json`. Use a fresh directory to repeat. Discarded `sweep01` because queued work outlasted the capture. The example now waits for the GPU each frame. Across 54 processes, all 13,824 frame intervals, 13,824 GPU samples and 1,152 separate counter samples were present. Each timing uses the median of three runs of 24 frames per stop with alternating path order. These fenced headless intervals cannot predict interactive FPS.

**Single view.** Each cell is the largest median interval across the 22 stops, followed by the distance in model units. The worst distance moves as the cutoff changes.

| Viewport | Medium indirect | High 127 px | High 64 px | High 16 px |
| --- | ---: | ---: | ---: | ---: |
| 800 × 600 | 1.21 ms at 80 | 35.81 ms at 14 | 11.61 ms at 20 | 1.84 ms at 90 |
| 1920 × 1080 | 1.30 ms at 10 | 35.76 ms at 24 | 12.22 ms at 32 | 1.90 ms at 128 |

- At the same 1080p distance of 24, High fell from 35.76 ms (127 px) to 1.27 ms (16 px). At 127 px, depth and mask alone took 13.99 and 19.21 ms. At 16 px there were no sample visits. The hardware still drew both layers.
- At 16 px the shader retained all 1,923 points at 17 of 22 stops at 800 × 600 and 21 of 22 at 1080p. At 1080p distance 128 every outline exceeded the cutoff, so every point survived even though the main layers still incurred 1.56 million depth sample visits.
- Medium had the lower measured GPU sum at **every single-character stop**. There was no crossover for this character. The 16 px limit caps traversal cost. It cannot tell us when running the pass saves work.

**Grid controls.** GPU sums include clear, depth, mask, compaction with arguments and opaque drawing where applicable. They exclude gaps and unrelated work. No grid layers crossed even the 16 px limit. All cutoffs retained the same counts at a given camera, so timing differences between High variants here should be treated cautiously.

| View | Retained / submitted at 16 px | Medium → High GPU | Medium → High frame |
| --- | ---: | ---: | ---: |
| 800 × 600 full | 51,213 / 562,442 | 425 → 209 µs | 1.89 → 1.68 ms |
| 800 × 600 partial | 84,963 / 364,367 | 249 → 393 µs | 1.65 → 1.90 ms |
| 1920 × 1080 full | 106,722 / 562,442 | 404 → 318 µs | 1.94 → 1.86 ms |
| 1920 × 1080 partial | 118,880 / 427,195 | 517 → 1,387 µs | 1.98 → 2.97 ms |

**Recommendation for review.** Retain 16 px and defer 32 px. Try unfiltered indirect for small submissions first and preserve compaction for the distant full grid. Test additional models before setting a point threshold. For mixed views, compare estimated projected work with the cost of drawing the submitted points. At 1080p the partial grid spent 793 µs on depth alone, more than the entire Medium opaque draw. Lowering the large-layer cutoff cannot explain that regression. Review near-camera clipping separately.

**Verification.** All four installed GPU tests passed with `cargo test --locked --features visibility-probe --test voxel_submission -- --ignored --test-threads=1`. Workspace checks, tests, formatting, strict Clippy with and without the probe, standalone catalogue Clippy, plugin tests and five Python sample checks passed. Inspected the report in headless Edge. These timings do not replace visual comparisons inside the character.

## Stage 2 — Reuse or bypass visibility

**Decision after the sweep.** Keep 16 px. Defer 32 px, adaptive bypass and caching. Use [7C.5 live diagnostics](archive/plan_00018_voxel_rendering.md#7c5--inspect-live-visibility) to inform shader experiments first. Reassess thresholds only after measuring the revised workload.

- [ ] **Adaptive bypass first.** Estimate work from submitted point counts and the footprints actually tested. Keep the same Standard owner and contour path when bypassing compaction. Use CPU-side inputs without GPU readback. When unfiltered drawing wins, skip the visibility clear, depth, mask and compaction passes for the entire view. Keep High selected.
- [ ] Compare a continuous pan with a stationary pause at a fixed roster. Sweep in both directions with separate enter and exit thresholds. Check that close-up frame times approach unfiltered Standard within measured noise, the distant grid still compacts and neither transition flickers or reuses stale commands. Record prediction cost and bypass frequency.
- [ ] Follow [7C.6](archive/plan_00018_voxel_rendering.md#7c6--reuse-or-bypass-compaction) and its [invalidation checklist](archive/plan_00018_voxel_rendering.md#visibility-reuse-and-projected-footprint). On an exact per-view hit reuse the remap and commands, skip visibility and compaction, and still draw. Compare with forced recomputation after camera motion, pose changes, slot reuse, resize, buffer replacement, footprint mode and changes to opaque membership. Distinguish a reusable opaque remap from contour, glow and fade output that must still refresh.
- [ ] Invalidate the whole view when an occluder moves. Test a stationary character emerging behind it. Consider caching static depth separately only if measurements justify retesting affected masks.
- [ ] **Optional mixed submission.** If one large foreground character makes whole-view bypass wasteful, draw large characters unfiltered and compact distant ones. Preserve draw order. Omitting a bypassed occluder from depth may keep extra points. Verify no contributor disappears and count extra draw calls.

**Checkpoint A** — Decide which policies to retain. Identify the most expensive remaining camera cases. Force recomputation for subsequent kernel comparisons so caching or bypass cannot hide their cost.

## Stage 3 — Match visibility to the draw

### 3A — Establish current controls

- [x] Trace the camera, dispatch, scan and actual drawing path. [Source review](#current-pipeline-and-comparison-rules) identified two visibility rows per job and one drawn body on High. The interaction with occlusion is unverified.
- [x] **Refresh the fixtures first.** The [probe](../../tools/voxel-visibility/main.rs), [sweep](../../tools/voxel-visibility/sweep/main.rs), [summariser](../../tools/voxel-visibility/sweep/sweep.py) and [viewer comparisons](../../tests/voxel_submission/interactive.rs) contain assumptions about 266 models or 562,442 points. Record the installed roster, its order, total points and clip fingerprint. Derive full and partial expectations from that fixture and reject changed inputs within a comparison. Preserve the old totals for their original captures. Avoid substituting a new hard-coded count.
- [x] **Establish an independent reference.** Use a test-only full draw of the same Standard opaque members. Reuse [ordered draws and direct body rendering](../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) where order and resources match. Keep private actors and scene depth fixed. Compare per-sample owner, depth and colour before the filter, then resolved RGBA. Do not rely on disabling compaction via fallback, which can change presentation. Keep the [two-layer redraw](../../tools/voxel-visibility/README.md#test-the-indirect-redraw) for Classic. Separate the historical High-versus-Medium assertions by outline style.
- [x] Share the reference with [Plan 43, Stage 5](plan_00043_voxel_renderer_follow_ups.md#stage-5--check-visibility-and-sample-costs). Include depth ties across point pages and indirect runs, wall occlusion, silhouettes at the viewport edge and removing a view. Record which cases pass so the wider review can reuse the evidence.
- [x] **Challenge the baseline.** Place a rear body sample just outside a nearer body's footprint but inside its biased Classic outline. Put the rear body behind the biased depth and ensure it wins at least one sample in unfiltered Standard. Repeat with an outline wider than 16 px and a body just below it. Vary Classic bias and width with Standard styling held constant. Save any missing winner as a minimal regression. If only extra points survive, record that too.
- [x] **Repair measurement coverage.** The [sweep GPU sum](../../tools/voxel-visibility/sweep/sweep.py) ends at `main_opaque_pass_3d`. Include the later Standard draw, contour and presentation work or report these separately alongside full-frame timings. Confirm native support, `matches_request()`, `status.standard(camera)` and `compacted == indirect > 0` for opaque timing runs. Reject missing stages, fallback and stale reports. Record empty and all-fading views separately.
- [x] Measure shipping High on Vulkan and DX12 at 800 × 600 and 1920 × 1080. Use the original cowboy route, a mixed-size full grid and a close partial grid. Start paused with fades, glow and F7 off. Include playback for both grids. Record the first valid measurements and parity results before changing the shader.

#### 3A comparison results · `6fe16e1` plus instrumentation

**Confirmed false rejection on both APIs.** The [two-point test](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/visibility.rs) forces one point per page and two native runs at 192 × 192, 4× MSAA. The rear body at (0.75, 1, −5) has width 0.22. At (0, 1, 0) the front body has width 0.5, Classic offset 0.7 and bias 2.5. The camera at (0, 1, 30) sees both in the full Standard draw. High loses **eight samples** of owner, depth and colour, changing **12 resolved pixels** after filtering. Narrowing only the Classic offset to zero or increasing only its bias to 8 restores exact agreement. The full-draw samples stay identical. An unused outline can therefore write occluding depth in Standard.

- Exact agreement on Vulkan and DX12 for a depth tie across pages, viewport edge, zero offset, larger bias, a roughly 14.5 px body with a roughly 17.6 px outline and an opaque wall. Removing the view cleared its report. The separate [High recovery check](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery.rs) passed two simultaneous fades, an all-hidden view, an independent camera and restoration on both APIs. Exclude these from opaque timings.
- Build the renderer tests with `cargo test --locked -p bevy_voxel_anim --lib --release --features bevy/statically-linked-dxc,bevy/multi_threaded --no-run`. Run the [supervised Standard comparison](../../tools/voxel-visibility/README.md#check-standard-visibility) and sibling `recovery::camera_fade_recovery` with cases `baseline` and `fade-high`. Use `candidate` for 3B. The full draw bypasses only the remap and still runs visibility. Use it for correctness only.

#### High timing baseline · 1 January 2027

RTX 5070 Ti, driver 617.42. The 274 models contain 577,013 points. The seven-key `running` clip has fixture fingerprint `196f3c891352ddf0`. All 20 processes had the same ordered TSV, SHA-256 `b2a8a7d1165e55ddeee55d40b428ed344364162123af971b269774591a95de3d`. Keep the sidecars and logs under `target/voxel-visibility/6fe16e1/baseline/`. Compare these fingerprints within the same build.

Every timing stop had 24 tagged frames and 24 GPU samples in separate processes. All eight paused counter samples agreed per stop and both APIs returned identical counts. A single repetition gives a baseline, not a performance verdict. Each row shows median times in µs, with p95 for the headless frame interval including its GPU wait. The GPU sum is the median of per-frame sums. DX12 returned zero ticks for the empty opaque pass. The three later Standard timestamps were present and positive.

| API · width · grid | Retained/submitted | Frame / p95 | Clear / depth / mask / scan | Opaque | Body / filter / present | GPU sum |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan 800 · full | 53,684/577,013 | 2948 / 3406 | 10 / 169 / 81 / 16 | 15 | 46 / 152 / 26 | 529 |
| Vulkan 800 · partial | 90,005/369,437 | 3291 / 3958 | 8 / 178 / 114 / 11 | 2 | 38 / 132 / 24 | 506 |
| Vulkan 800 · full live | — | 3124 / 3699 | 7 / 90 / 81 / 9 | 1 | 22 / 93 / 19 | 322 |
| Vulkan 800 · partial live | — | 3407 / 3987 | 7 / 178 / 113 / 10 | 1 | 37 / 124 / 23 | 494 |
| Vulkan 1920 · full | 112,252/577,013 | 4949 / 5338 | 23 / 133 / 110 / 10 | 2 | 44 / 802 / 120 | 1244 |
| Vulkan 1920 · partial | 125,596/436,478 | 6111 / 6582 | 23 / 770 / 435 / 11 | 2 | 85 / 851 / 140 | 2318 |
| Vulkan 1920 · full live | — | 4279 / 4900 | 24 / 131 / 111 / 9 | 2 | 45 / 798 / 120 | 1241 |
| Vulkan 1920 · partial live | — | 5093 / 5774 | 24 / 749 / 427 / 11 | 2 | 87 / 845 / 141 | 2287 |
| DX12 800 · full | 53,684/577,013 | 3276 / 3990 | 14 / 108 / 99 / 6 | 0 | 27 / 121 / 20 | 395 |
| DX12 800 · partial | 90,005/369,437 | 3330 / 3979 | 14 / 186 / 173 / 8 | 0 | 42 / 154 / 25 | 601 |
| DX12 800 · full live | — | 4100 / 4838 | 14 / 110 / 99 / 6 | 0 | 26 / 115 / 20 | 390 |
| DX12 800 · partial live | — | 3889 / 4673 | 14 / 187 / 174 / 7 | 0 | 43 / 149 / 24 | 599 |
| DX12 1920 · full | 112,252/577,013 | 4549 / 5030 | 54 / 151 / 139 / 7 | 0 | 49 / 803 / 136 | 1339 |
| DX12 1920 · partial | 125,596/436,478 | 5412 / 5800 | 54 / 775 / 674 / 8 | 0 | 91 / 849 / 157 | 2608 |
| DX12 1920 · full live | — | 4761 / 5601 | 54 / 150 / 139 / 8 | 0 | 50 / 804 / 136 | 1342 |
| DX12 1920 · partial live | — | 6117 / 7376 | 54 / 769 / 675 / 8 | 0 | 93 / 851 / 156 | 2615 |

The largest median GPU sum on the 22-stop cowboy route was at distance 90 for 800 × 600 (701 µs Vulkan, 910 µs DX12) and 160 for 1920 × 1080 (1,540 and 1,770 µs). At distance 6 both retained all 1,923 points at both sizes. The 1080p partial grid is the clearest place to test 3B. Paused depth and mask together took 1,205 µs on Vulkan and 1,449 µs on DX12. Keep the roughly 850 µs contour filter visible in the comparison.

**Reproduction.** Build with `cargo build --release --locked --example visibility_sweep --features visibility-probe,static-dxc`. Use the [sweep](../../tools/voxel-visibility/README.md#sweep-camera-distance) with `python -B tools/gpu-benchmark/supervise.py --case sweep --backend <api> --output <fresh> --peak-mib 3072 --resize-mib 256 --reserve-mib 2048 --deadline 300 -- <exe> --cutoff 16 --mode <mode> --samples <n> --distances <route> <fresh>/sweep.csv`.

- Run `vulkan` and `dx12`, 800 × 600 and `--large` for 1920 × 1080. Use `frames` and `gpu` with 24 samples and `counts` with eight. Use the [original distances](../../tools/voxel-visibility/sweep/sweep.py) from 160 to 6, then both grids. Repeat frames and GPU with `--playing --distances 160` for the two moving grids at a fixed 60 Hz. Each grid seeks to 0.35 s eight updates before sampling.
- Both early DX12 pilots reached the warm-up limit while Standard was pending. The measured build waits for Standard before warm-up, then rejects a stale report, unsupported indirect path, fallback or missing active stage. All 20 measured runs passed both supervisor boundaries and recovery. No live count sampling, fade or glow.
- The two-point audit checks image parity. The larger route measures work and counts only. It cannot establish image equality. Classic viewer comparisons and interactive review remain separate.

**3A review** — Confirm the reference sees every intended body sample and the timer includes the actual draw. Classify any discrepancy before proceeding. If shipping High loses a winner, judge the fix against unfiltered Standard and document the baseline difference.

### 3B — Test only the body for Standard

- [x] Select the visibility variant with the same per-view ownership check as the scan. For Standard use one row per job in **both** passes, map Y directly to the job and select layer zero. Halving dispatch height alone would skip jobs. Keep two rows and the original decoding for Classic and its probe. Keep the current dispatch admission limits for the comparison. Preserve the job layout, scratch offsets, slot × 2 instance base, command order and asynchronous F7 layer validation.
- [x] Retain the 16 px per-axis limit, 127 px arithmetic guard, inset depth, expanded mask, four-ULP tolerance and uncertain-point retention. Oversized bodies survive without occluding others. Never use the omitted outline as an occluder. Keep clears, scan implementation and pipeline scheduling unchanged for this comparison.
- [x] Test first and last jobs, odd counts, empty commands, sparse slots, word and workgroup boundaries, equal depths and one-sample gaps. Include fractional edges, near-plane crossings, resize and switching between Standard and Classic views. Verify zero Standard outline visits in counter mode. Do not expect half the runtime or a strictly smaller remap.

#### 3B results · `20c4c2e` plus body-only visibility

The [selected kernels](../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) pass the same layer count to visibility, compaction and F7. The shader divides dispatch Y by that count to select a job and uses the remainder for the layer. Standard only visits the body. Classic still visits both layers, including its offline replay.

**Exact comparisons.** Both backends matched all four owner, depth and colour samples per pixel and resolved RGBA in all ten cases. The wide outline went from eight missing samples and 12 changed pixels to zero. The [strict test](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/visibility.rs) also preserves the sole surviving rear sample at a fractional edge, moves the near plane through the foreground and repeats the tie, viewport edge, width, bias, oversize, wall and removal checks. The historical exception is gone.

**Switching layers.** The `visibility_layers` test starts with five slots and moves two actors outside the frustum. The first and last jobs retain all 129 and 31 coincident points respectively. The middle 33-point job is completely hidden except for its Classic outline. Resizing from 192 to 201 to 175 px wide while switching Standard → Classic → Standard produced F7 totals of 160 → 193 → 160 retained out of 193 submitted on both backends. This exercises the empty middle command, sparse slots and both sides of the 32-point word and 128-thread dispatch boundaries.

**Counters.** The 3A fixture hash, submitted totals, adapter and driver matched. On both APIs, all 22 cowboy stops and two grid stops at each resolution had zero `pixels_outline`, `skip_outline` and `early_outline`. All eight samples at each stop agreed. The backends returned identical counts. Visits count sample-loop iterations, including coverage rejects.

| Paused grid | Depth visits, millions | Mask visits, millions | Points retained |
| --- | ---: | ---: | ---: |
| 800 × 600 full | 10.66 → 4.89 | 10.68 → 4.82 | 53,684 → 49,876 |
| 800 × 600 partial | 18.07 → 7.72 | 16.58 → 6.51 | 90,005 → 91,602 |
| 1920 × 1080 full | 17.47 → 7.73 | 16.88 → 7.12 | 112,252 → 109,695 |
| 1920 × 1080 partial | 51.18 → 21.07 | 44.81 → 16.53 | 125,596 → 130,055 |

In the 1080p partial grid the two passes visited 60.8% fewer samples but sent 4,459 more points to hardware. Removing an outline can remove a reason to retain a point or a reason to occlude it. These counters cannot distinguish the two per point or predict frame time. Measure that trade-off in 3C.

**Reproduction.** Repeat the 3A release commands with `--mode counts --samples 8` at 16 px, keeping the original route and four backend/size combinations. Compare each stop to the 3A counter CSV with the same ordered TSV. Local outputs are under `target/voxel-visibility/20c4c2e/body/`. Rebuild the library tests and run both [supervised controls](../../tools/voxel-visibility/README.md#check-standard-visibility) with `--case candidate`.

All four counter processes and the four final GPU checks (`strict-final/` and `switch-final/`) passed both supervisor boundaries and recovery. Seven focused hybrid and live diagnostics tests, nine Python sweep tests, workspace formatting and strict renderer Clippy with and without `visibility-probe` passed. Interactive review, the wider Classic redraw comparison and matched timing runs remain for 3C.

### 3C — Qualify and review

- [x] Require zero missing reference winners, identical resolved images and stable command order on each API. Use [viewer checks](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) for F7 counts and previews, partial-grid playback, disabled outlines, width extremes and selection glow. Check approaching and retreating through the cutoff with fade disabled, then restore automatic and fixed ranges. Exercise [two simultaneous fades](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs), all-fading notices and return to opaque. Verify capture isolation and ordinary fallback independently.
- [x] Alternate matched release runs against shipping High. Establish same-build variance. Record median and p95 frame times, clear, depth, mask, scan, hardware draw, contour and presentation costs, CPU preparation and peak scratch. Collect visits, cutoff skips, survivor counts and extra hardware work separately from timings. Check meaningful changes windowed before adoption.
- [x] Record the recommendation and smallest permanent regression test for review. Retain a correctness fix even if it costs time, subject to review. For a speed-only change require a reproducible gain without a material regression elsewhere. If the remaining cost is outside visibility, stop or redirect instead of automatically starting Stage 4.

**3C review** — Decide whether to keep body-only visibility and which measured cost to address next. Leave Stage 2 deferred unless the new evidence changes the decision.

#### 3C qualification · `20c4c2e` → `34fe670`

The two builds answer a cost question. The unfiltered Standard draw answers the correctness question. A pixel match to `20c4c2e` would preserve its missing samples.

**Image checks.** The [renderer regression](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/visibility.rs) ran 17 comparisons per API. Each matched all four samples in owner, depth bits and packed colour, with zero lost winners and zero differences after resolving. That includes moving from 28 to 27 units through the 16 px cutoff and back, forcing ordinary submission with MSAA off and recovering Standard on its return. The equal-depth case still spans two ordered page runs.

The [High viewer checks](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) exercised F7 Counts → Points → Depth → Off, hidden ink, 1–2 and 2–4 px clamps, matching approach and retreat images, glow during fades and grid selection, and isolation of a simultaneous capture. Both moving partial grids published eight distinct F7 readings with zero missed frames. [Two-surface cases](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) covered overlap, reversal and disabling fades. For the moving snowman, SHA-256 comparison of automatic versus fixed distances matched all 506 rear and opaque control frames per API. Only the intended fade pass changed (187 of 253 frames). Local byte inventories are under `experiments/voxel-visibility/34fe670/3c/`.

A cold Vulkan launch exposed a test assumption. After twelve updates the viewer could still report the temporary vertex path as pending. [Wait for High](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) before starting F7 transitions. Keep the subsequent route assertions strict. Both APIs then reported 4,033 of 4,837 points, 2,260 of 2,914 during one fade, `Bypassed` during the solo fade, `Empty` when hidden and 4,033 of 4,837 again.

**Reproduce.** Run the 3B renderer test `standard_visibility` and build viewer checks with `cargo test --locked --release -p animatrwr --lib --test voxel_submission --features visibility-probe,static-dxc --no-run`. Use the GPU supervisor with each ignored test separately, `--exact --nocapture --test-threads=1`, a fresh `RWR_CAMERA_OUTPUT`, `RWR_VIEW_PROFILE=high` and `RWR_DIR` set to the installed game. Run `interactive::playing_partial_grid_keeps_refreshing_visibility_counts` and the viewer's `raster_visibility_previews`, `raster_fade_visibility`, `raster_inspect`, `raster_selection_fade`, `selection_glow_follows_the_grid`, `sweep::oit_pair_fade`, `sweep::oit_pair_overlap` and `sweep::moving_fade` (snowman with `RWR_FADE_SHARED` absent then set to 1). Use `RWR_FADE_MODEL=soldier_snowman` for the moving checks.

**Work and memory.** Rechecked the 3A and 3B count files against the same ordered fixture. Both APIs agree at every stop. At 1080p the paused full grid drops from 112,252 to 109,695 retained points (15,342 fewer indices). The partial grid rises from 125,596 to 130,055 (26,754 extra indices) even as depth and mask visits fall from 95,991,471 to 37,601,645. Neither grid skips oversized bodies. At 90 units all 1,923 cowboy bodies bypass the tests in both builds. Only the old build also tests the cutoff for 1,923 outlines.

The [allocation rules](../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) are unchanged. For the full grid, four depth words per pixel and 18,169 mask words need **7.39 MiB** at 800 × 600 and **31.71 MiB** at 1920 × 1080. Including the 577,013-entry remap and 274 job/command pairs gives **9.61 and 33.92 MiB** of peak visibility buffer payload respectively. This calculation excludes counter instrumentation, driver allocations and the separate contour targets.

**Matched release measurements.** On the same RTX 5070 Ti, build each revision with `cargo build --locked --release --features visibility-probe,static-dxc --bin animatrwr --example visibility_sweep`. Keep separate executables. Use the 3A supervised sweep command at cutoff 16 in A B B A order per backend, resolution, motion and measurement. Use 32 samples per stop for the paused 22-distance route plus both grids, then 96 with `--playing --distances 160` for the grids. Use `--large` for 1080p. Keep `frames` and `gpu` separate and omit counters, F7 and UI. All 72 measured processes passed fixture, path, boundary and recovery checks including eight separate CPU probes. Raw results live under `target/voxel-visibility/34fe670/3c/`.

Each cell gives **old / body only** in µs, averaged over two runs per revision. Frame and p95 are headless intervals. Spread is the absolute difference between each build's two frame medians. Visibility sums the four stage medians. GPU is the median per-frame sum of the eight measured stages. It excludes work outside those timestamps.

| Backend · height | Grid | Frame | p95 | Spread | Visibility | GPU |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · 600p | Paused full | 2727/2784 | 3267/3371 | 44/236 | 189/104 | 329/241 |
| Vulkan · 600p | Paused partial | 2863/2816 | 3690/3554 | 74/228 | 311/146 | 504/338 |
| Vulkan · 600p | Playing full | 2855/3030 | 3521/3601 | 2/566 | 187/101 | 322/236 |
| Vulkan · 600p | Playing partial | 3088/3054 | 3811/3638 | 162/514 | 313/143 | 501/330 |
| Vulkan · 1080p | Paused full | 3942/3660 | 4650/4464 | 360/220 | 274/145 | 1242/1111 |
| Vulkan · 1080p | Paused partial | 5085/4071 | 5801/4702 | 389/62 | 1232/482 | 2312/1563 |
| Vulkan · 1080p | Playing full | 4155/3937 | 4946/4684 | 202/234 | 273/144 | 1238/1108 |
| Vulkan · 1080p | Playing partial | 5385/4614 | 6123/5427 | 26/200 | 1223/480 | 2301/1558 |
| DX12 · 600p | Paused full | 3519/2872 | 4389/3737 | 933/220 | 229/126 | 397/295 |
| DX12 · 600p | Paused partial | 3284/3028 | 4231/3689 | 226/135 | 387/176 | 608/399 |
| DX12 · 600p | Playing full | 3296/3212 | 3924/3890 | 35/51 | 230/126 | 392/288 |
| DX12 · 600p | Playing partial | 3431/3233 | 4069/3949 | 24/44 | 382/178 | 599/395 |
| DX12 · 1080p | Paused full | 4136/3905 | 5012/4681 | 137/5 | 354/194 | 1345/1184 |
| DX12 · 1080p | Paused partial | 5757/4414 | 6483/5235 | 424/203 | 1512/601 | 2611/1702 |
| DX12 · 1080p | Playing full | 4520/4343 | 5382/5065 | 272/170 | 352/193 | 1343/1183 |
| DX12 · 1080p | Playing partial | 5874/4831 | 6682/5631 | 179/63 | 1510/600 | 2612/1703 |

Playing at 1080p, in µs. CPU measures only `try_dispatch` with `Instant` in separate release copies, taking 80 interior samples per grid. The first control reused an uninstrumented library and produced no CPU rows. Discarded it, gave the scratch crate a distinct empty feature and verified the timer and shader in the binary before measuring.

| Grid | CPU | Clear | Depth | Mask | Scan | Opaque | Body draw | Contours | Present |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan full | 32/32 | 24/24 | 130/57 | 110/53 | 9/9 | 2/2 | 45/44 | 796/796 | 120/120 |
| Vulkan partial | 32/33 | 24/24 | 754/284 | 434/162 | 11/11 | 2/2 | 87/89 | 845/845 | 142/142 |
| DX12 full | 52/52 | 54/54 | 151/68 | 140/63 | 8/8 | <1/<1 | 50/49 | 805/805 | 136/136 |
| DX12 partial | 53/50 | 54/54 | 773/292 | 675/247 | 8/8 | <1/<1 | 93/95 | 850/850 | 157/157 |

**Cowboy.** The biggest GPU savings at 800 × 600 were at 102 units (201 µs Vulkan, 255 µs DX12). At 1080p they were at 160 units (157 and 210 µs). The worst increase across all 22 distances was about 3 µs. At six units both versions already skip expensive footprints. The measured GPU sums there were 194/194 and 218/216 µs at 800 × 600, then 1,150/1,149 and 1,188/1,189 µs at 1080p. The cutoff still matters.

**Windowed cross-check.** Use [Compare-LabBench.ps1](../../scripts/Compare-LabBench.ps1) with the two release binaries, `-Supervised -Windowed -RenderPath compact-indirect -Grid partial -BenchmarkArgs @('--package','game/vanilla')`, each backend and budgets of 4,096/1,024/2,048 MiB for peak/resize/reserve. The Quick pairs were exploratory (16 windows). The separate Standard series used `-Preset standard -Pairs 3` (24 windows). Negative deltas mean shorter frame times. Each noise figure is the largest absolute A/A delta.

| Standard window | Median Δ / noise (ms) | p95 Δ / noise (ms) | Interpretation |
| --- | ---: | ---: | --- |
| Vulkan playing | −0.249 / 0.209 | −0.273 / 0.350 | Median improved 7.67%, p95 inconclusive |
| Vulkan paused | −0.162 / 0.199 | −0.200 / 0.220 | Both within noise |
| DX12 playing | −0.433 / 0.123 | −0.354 / 0.204 | Median improved 10.31%, p95 improved 7.26% |
| DX12 paused | −0.372 / 0.041 | −0.402 / 0.030 | Median improved 10.06%, p95 improved 8.73% |

All three pairs favoured the candidate for each playing and paused statistic. No transition showed a consistent slowdown. DX12 re-entry p95 was mixed. Avoid generalising the windowed result to other adapters, resolutions or the full grid.

**Decision.** Keep the correction. The smallest permanent check places the rear body in the invisible Classic outline and requires exact Standard winners and resolved pixels, including the single surviving sample. Keep the two-page tie and Classic switch checks. On the moving partial grid the body draw added about 2 µs while visibility saved 743–910 µs at 1080p. CPU encoding varied by only a few microseconds between runs. The largest remaining measured GPU stage there is the Standard contour filter (845–850 µs). Profile its covered area and cost separately before changing it. Keep Stage 2 deferred and hold Stage 4 unless the 600p cowboy peak near the cutoff is a priority.

### 3D — Profile the Standard contour filter

- [x] Trace High's filter dispatch, sample reads and output. Check which earlier outline experiments apply.
- [x] Separate the cost of processing the whole viewport from work around occupied pixels. Compare the cowboy and both grids on Vulkan and DX12 with the 3C settings.
- [x] Recommend the smallest next experiment. Preserve per-sample depth, foreground outlines over other actors and exact output when revisiting dispatch.

**What runs.** The [timestamp](../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) covers only the opaque [compute filter](../../crates/bevy_animated_pointclouds/src/render/indirect/standard/filter.rs). The hardware draw, presentation and private fades are separate. For each of four MSAA sample planes, every 16 × 16 output block loads a 24 × 24 depth and owner neighbourhood, including the 4 px halo. That gives 7,600 workgroups at 800 × 600 and 32,640 at 1920 × 1080. At 1080p there are 18,800,640 neighbourhood entries including padding and 8,294,400 destination samples. A full 8-byte output write is 63.28 MiB before any cache effects.

[The shader](../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) rejects bodies behind scene depth, searches same-owner interior rings or exterior rings and then checks whether another actor's ink wins in front. An empty region can search all 48 exterior neighbours before finding nothing. [Plan 38](archive/plan_00038_subgroup_and_wave_research.md#7c-whole-view-results) established the ordered rings. High has multisampled attachments in place of Ultra's tile headers, so its empty-region test needs a different input. A block is safe to clear only when its whole neighbourhood lacks eligible depth on that sample plane.

#### 3D results · `bacc5e8` · Isolated High experiments

**Recommendation.** Test the new workgroup order in High first. Leave the sample layout, rings, foreground search and four-sample coverage alone. Keep the production shader unchanged pending review.

**Why order matters.** Each group writes one 8-byte record every 32 bytes because the four samples of a pixel are adjacent. The original Z coordinate selects a whole sample plane. Other groups can traverse a large part of the viewport before returning to write the adjacent records. Arrange four consecutive logical X values around the same block instead. Hardware still chooses execution order. The controls implicate write locality, but do not establish cache misses, transaction counts or the source of all GPU time.

The experimental [contour entry point](../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) takes `@builtin(num_workgroups) dimensions: vec3<u32>`. Replace just the initial group mapping for opaque hardware draws with Z = 4.

```wgsl
let packed_x = dispatched.z * dimensions.x + dispatched.x;
var group = vec3<u32>(
    vec2<u32>(packed_x / 4u, dispatched.y) + window.rect.xy,
    packed_x % 4u
);
```

For a dispatch width W, the four Z slices enumerate 0 through 4W − 1 once per row. Division and remainder recover every block/sample pair exactly once, even at W = 50. Add the window origin after decoding. Keep the other mappings for compact queues and multi-actor Z dispatches.

**GPU timings.** Each value is the mean of two run medians in µs, current → reordered. The paired filter change is relative to the current order. The final column is the same eight-stage GPU sum as 3C. These are headless timestamps, not displayed frame times.

| API | Size | Workload | Standard filter | Change | GPU sum |
| --- | --- | --- | ---: | ---: | ---: |
| Vulkan | 1920 × 1080 | Cowboy at 160 | 811 → 300 | −63% | 1,394 → 870 |
| Vulkan | 1920 × 1080 | Cowboy at 6 | 863 → 331 | −62% | 1,150 → 613 |
| Vulkan | 1920 × 1080 | Full grid | 822 → 337 | −59.0% | 1,124 → 625 |
| Vulkan | 1920 × 1080 | Partial grid | 855 → 433 | −49.3% | 1,566 → 1,123 |
| DX12 | 1920 × 1080 | Cowboy at 160 | 819 → 404 | −51% | 1,581 → 1,127 |
| DX12 | 1920 × 1080 | Cowboy at 6 | 863 → 455 | −47% | 1,190 → 759 |
| DX12 | 1920 × 1080 | Full grid | 828 → 440 | −46.8% | 1,203 → 766 |
| DX12 | 1920 × 1080 | Partial grid | 858 → 525 | −38.8% | 1,708 → 1,324 |
| Vulkan | 800 × 600 | Full / partial | 93 → 94 / 126 → 125 | +0.8% / −0.6% | 235 → 236 / 328 → 327 |
| DX12 | 800 × 600 | Full / partial | 114 → 114 / 151 → 149 | +0.1% / −1.0% | 285 → 285 / 395 → 394 |

Both 1080p pairs improved at all five stops on each API, with at most 2 µs between baseline repeats. At 800 × 600 the grid differences were below 2 µs. Two pairs are exploratory. Presentation also became faster at 1080p, so the measured savings did not simply move to the next stage.

**Controls.** The first control copied body colour and depth directly. The second used the original neighbourhood without painting outlines. Their packed outputs matched in all 20 paused comparisons. Expanding the occupied body by four pixels on all sides of each block found 97.2% empty sample groups for the 1080p cowboy at 160 units, 87.9% for the full grid, 56.3% for the partial grid and 5.5% at six units. Those are paused snapshots. The timed grids played at a fixed 60 Hz.

- A workgroup flag set by any surviving depth in the patch let empty groups clear their output and return. All 20 paused comparisons matched. At 1080p this saved only 1.2–1.3% on a full grid and 0.1–0.3% on a partial grid. At 800 × 600 the full grid saved 22–25%, but the DX12 close-up regressed 3.7%. Reserve this for another comparison after reordering.
- On the 1080p partial grid, direct body copy still took 813/821 µs (Vulkan/DX12). Omitting only the foreground ink search took 847/850 µs. These controls intentionally lose outlines.
- Writing zeros to the same destinations took 727/716 µs. Adding just one texture read raised that to roughly 748–771 µs in a separate series. Reordering the clear reduced it to 167/164 µs. A contiguous clear with each 8 × 8 tile split into sample planes took 69/66 µs. Writing only one entry per group took 31/32 µs. These probes isolate costs. A real layout change would also need compatible reads in presentation, glow and fade consumers.

**Evidence.** The scratch release build used the 3C sweep, an empty feature to isolate Cargo artefacts, a WESL source override before pipeline creation and optional post-render readback. SHA-256 of the executable was `8188ab7534ce9ac2fbdc43e03a9324bc3a45c5578f0e6a37936e344471b39b7f`. Local scripts and logs are in `target/voxel-visibility/bacc5e8/3d/`. Run `study.py verify`, `study.py times`, `loads.py` and `order.py` with Python UTF-8 mode against fresh output paths. Use the 3C serial supervisor command with 3,584/256/2,048 MiB peak/resize/reserve, `--mode gpu --cutoff 16 --distances 160,90,6`, adding `--large` for 1080p. Use 64 samples per stop for the first controls and 48 for load/order controls, with `--playing`. Run forward then reverse on each backend. Hash the entire packed output buffer halfway through each stop in separate runs of 16 paused or 32 playing samples. The reordered variant matched 40/40 SHA-256 comparisons within each API, including the moving grids. The cowboy stays paused in both routes.

All 124 measured or verification processes passed supervision. Maximum sampled board growth above idle was 748 MiB. An earlier pilot and its failed override were excluded. The shader loader rejected a non-UTF-8 comment, the supervisor stopped that launch and memory recovered. Regenerated the controls as UTF-8.

### 3E — Qualify the new workgroup order

- [x] Integrate the approved mapping for opaque High only. Keep private windows, Ultra and photo paths unchanged for this first test.
- [x] Compare packed samples and resolved pixels against the original order. Include non-aligned viewports, walls, F7, glow, overlapping fades and simultaneous capture.
- [x] Repeat the 3D controls at 800 × 600 and 1080p, then qualify 1440p and 4K on both APIs. Check startup, filter, presentation and full frame times separately.

**Review 3E** — Retain the mapping for opaque High only if samples match and the gain survives integration. Record both APIs and any small-viewport regressions. Use this decision as the baseline for 3F.

#### 3E integration · Based on `2c963b6`

The [hardware filter](../../crates/bevy_animated_pointclouds/src/render/indirect/standard/filter.rs) sends four consecutive X groups per 16 × 16 block for opaque High. For W × H blocks, the dispatch changes from (W, H, 4) to (4W, H, 1). This keeps even a partial final block’s samples together within one row. The [shader](../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) recognises one Z slice on hardware, divides X by four for the block and takes the remainder for the sample. At 4K this gives 960 × 135 × 1 groups. The record layout, windows, ring searches and memory allocations stay the same.

Private fades and direct captures still dispatch four Z slices. The [unfiltered control](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/visibility.rs) also uses the direct order, so it checks the live mapping against the original one. Ultra omits the hardware branch at shader compilation.

**Sample checks.** All 70 comparisons matched within their respective APIs, both the packed contour buffer and resolved RGBA16F pixels without row padding. Each pair covered the cowboy at 160, 90 and 6 units, then full and partial grids. On Vulkan and DX12, compare paused and moving grids at 800 × 600 and 1920 × 1080, then moving grids at 1003 × 711, 2560 × 1440 and 3840 × 2160. All 40 cases shared with 3D also reproduced the original packed hashes. The odd viewport covers 63 × 45 blocks with partial blocks on both axes.

The production tests `standard_visibility` and `visibility_layers` passed on both APIs. All 17 comparisons per API matched owner, depth, colour and resolved pixels, including a one-sample gap, a wall and cutoff crossings. Resizing Standard → Classic → Standard retained 160 → 193 → 160 of 193 points.

**Viewer checks.** Repeated the [3C viewer commands](#3c--qualify-and-review) except the moving snowman sweep. All 43 saved RGBA frames per API matched 3C, including F7, altered ink, grid selection, glow and overlapping fades. The moving partial-grid F7 check, fade transitions and pair route also passed. Added `f12_standard_reference` and `f12_glow_reference` on High. Both cameras completed together and the four decoded shots matched [Plan 46’s pixel hashes](archive/plan_00046_enhanced_outlines.md#stage-4-evidence).

**Build and comparison method.** Use the [3D sweep](#3d--profile-the-standard-contour-filter) with the same 274-model fixture. The local release probe adds a viewport override, a startup timestamp after Standard becomes ready and 16 warm-up updates, and optional post-render readback. For A, load the `2c963b6` shader and use the original dispatch. For B, use the integrated shader and dispatch. During verification only, hash the entire packed buffer and the resolved linear colour texture without padding halfway through each stop. Use 16 frames per paused stop or 32 for the moving route. Keep diagnostics out of wall timing.

Use a unique Cargo feature for the instrumented renderer and verify the compiled inputs before running. An earlier probe reused 3D’s library and produced only one hash. Excluded that series and rebuilt with a distinct feature and mandatory paired hashes. Rebuilt the viewer tests after invalidating a stale renderer dependency record pointing into a 3C scratch checkout. The ordinary release renderer suite passed 303 tests with 148 ignored. The four supervised renderer runs above are separate. Workspace formatting and strict renderer Clippy with and without `visibility-probe` passed.

Run `python -B -X utf8 run.py verify` then `python -B -X utf8 run.py times` using the local script under `target/voxel-visibility/2c963b6/3e/` from the workspace root. Accepted sweeps live in `integrated/` and production regressions in `checks/`. The executable SHA-256 is `41eee727cdfe3dfb0643d13dcbc995ba092af47abe57b2f3d171db12f3655264`. For reproduction use the 3C serial supervisor command with `--playing --cutoff 16 --distances 160,90,6`. Use peak 3,584 MiB through 1080p and 6,144 MiB above that, resize 256 MiB and reserve 2,048 MiB. Require complete native High and 4× MSAA at every measured stop. Set the offscreen size explicitly for the odd and larger viewports.

**Timing method.** RTX 5070 Ti, driver 617.42, vanilla `running`, no F7 or readback during timing. Run A B B A separately per API, viewport and mode. Use `--mode gpu --samples 64` for timestamps and `--mode frames --samples 96` for whole headless frames. The cowboy stays paused at 0.35 s and the grids play at fixed 60 Hz. Compare means of two run medians. These are exploratory serial timings with a GPU wait after each frame. Small differences need more pairs and a windowed check before drawing conclusions.

**Results.** Each cell gives the original → integrated time. Filter and presentation are GPU timestamps in µs. Whole frames are in ms.

| API | Size | Filter full | Filter partial | Present full / partial | Frame full | Frame partial |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 800 × 600 | 93 → 93 | 125 → 124 | 19 → 19 / 22 → 22 | 2.88 → 2.81 | 2.96 → 2.94 |
| Vulkan | 1080p | 821 → 339 | 855 → 436 | 112 → 90 / 131 → 107 | 3.99 → 3.41 | 4.47 → 4.12 |
| Vulkan | 1440p | 728 → 590 | 855 → 739 | 118 → 98 / 134 → 110 | 4.12 → 3.87 | 5.11 → 4.92 |
| Vulkan | 4K | 3,352 → 1,271 | 3,436 → 1,568 | 445 → 404 / 490 → 461 | 7.83 → 5.47 | 9.77 → 7.89 |
| DX12 | 800 × 600 | 114 → 114 | 151 → 147 | 20 → 20 / 24 → 24 | 3.37 → 3.28 | 3.39 → 3.34 |
| DX12 | 1080p | 828 → 437 | 858 → 523 | 133 → 94 / 150 → 118 | 4.38 → 3.82 | 4.87 → 4.42 |
| DX12 | 1440p | 1,490 → 765 | 1,530 → 892 | 223 → 177 / 240 → 215 | 5.52 → 4.62 | 6.54 → 5.63 |
| DX12 | 4K | 3,370 → 1,675 | 3,443 → 1,916 | 446 → 403 / 481 → 457 | 8.39 → 6.31 | 10.68 → 8.61 |

Both orders of comparison favoured the new mapping for filter, presentation and whole frames on both grids from 1080p through 4K. At 800 × 600 the grids saved under 4 µs in the filter. For the Vulkan cowboy at that size, mean frame times rose 1.4–3.1% but the two pairs disagreed on direction at every distance. At 1440p the Vulkan cowboy at 160 units rose 4.7% overall (+446 and −75 µs) while filter time fell 1.5 µs. Treat both as inconclusive. All cowboy distances improved in both pairs on both APIs at 1080p and 4K.

Median startup across 16 launches per variant was 605 → 574 ms on Vulkan and 716 → 744 ms on DX12. The ranges overlapped substantially and included loading and warm-up. All 28 comparison, 24 production test and 64 timing processes passed both supervisor boundaries and recovery. Maximum sampled board growth was 1,885 MiB. **Recommend keeping the new order for opaque High** without a size threshold. Review before 3F.

### 3F — Test opaque Ultra

- [x] Compare Ultra against its own original order. Its [raster pipelines](../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) supply storage winners and Regional 64 empty-block information where High reads hardware attachments.
- [x] Share the [WESL mapping](../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) for eligible dense four-sample dispatches. Decode before checking for empty blocks and apply the window origin once. Preserve compact queues, actor-indexed Z dispatches and private windows.
- [x] Match packed samples and resolved pixels through 1080p on Vulkan and DX12. Exercise odd block counts, partial edge blocks, clearing reused outputs after motion, regional overflow and recovery. Verify the active route.
- [x] Complete 1440p and 4K image comparisons, then repeat the 3E timing matrix with sparse and dense coverage.

**Review 3F** — Decide independently whether to enable the order on opaque Ultra. Record filter and frame costs alongside the High result.

#### 3F integration · Based on `f3d01a0`

[High and Ultra](../../crates/bevy_animated_pointclouds/src/render/standard.rs) share the conversion from pixels to workgroup counts. For [Ultra](../../crates/bevy_animated_pointclouds/src/render/raster.rs), keep the four Z planes for private windows, captures and widths where four groups per block exceed the device X limit. The dense shader decodes the block and sample before testing the Regional 64 bins. Neither the storage layout nor the early clear changes.

**Comparison method.** Use the 3E sweep with the Ultra camera, Regional 64 and 4× MSAA. Require a fresh complete raster report with no hidden actors, fades or billboards at every measured stop. The isolated release build uses the original shader and Z planes for A, the integrated shader and adjacent groups for B. During verification assert the dispatched Z count and regional routing, then hash the packed contour records and resolved RGBA16F pixels without row padding. Return the paused cowboy to 160 units after 160 → 90 → 6 to expose stale pixels. Finish with full and partial grids.

From the workspace root set `$d = 'target/voxel-visibility/f3d01a0/3f'`. Run `python -B -X utf8 "$d/run.py" verify` and `python -B -X utf8 "$d/check.py"` for the production tests. Use `run.py times` separately for the 3E timing matrix without image readbacks. The local sweep executable SHA-256 is `38b74e4727bad4fe068c127f9a1f2d0904f8e2cffe7cf0e24f1a642f30bc806c`. The supervisor reserves 2,048 MiB with 1,024 MiB resize allowance and peak estimates of 4,864 MiB through 1080p or 7,680 MiB above it.

**Verified through 4K.** All 84 pairs matched on their respective APIs. Checked paused and moving grids at 800 × 600 and 1920 × 1080 and moving grids at 1003 × 711, 2560 × 1440 and 3840 × 2160. The distant cowboy reproduced both original hashes on return in all 28 processes.

The 12 supervised production tests also passed. [Split dispatch](../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/dispatch.rs) compared 64 × 16 × 1 against 16 × 16 × 4 and matched rank, winner, outlined samples and image. [Adaptive routing](../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/routing.rs) covered zoom at width 320 and zoom, full, giant and fade at 1920. Forced shortages exercised regional and global recovery. Both APIs reproduced the [recorded 1080p hashes](ref/plan_00025_97_production.csv) for full, zoom and fade.

`cargo test --release --locked -p bevy_voxel_anim --lib --features bevy/statically-linked-dxc` passed 304 tests with 148 ignored, including the new CPU boundary check among the passes. The supervised cases above ran separately. Workspace formatting and strict library Clippy passed with and without `visibility-probe`.

**Interrupted run.** With Liftoff open, the first Vulkan 1440p attempt failed the supervisor headroom check before any measured frame. The process exited and memory recovered to idle. Preserved `integrated/vulkan-2560-verify-0A` and reran in `-retry` with the original guards after Liftoff closed. Only correctness checks used the busy GPU. All frame and filter comparisons followed closure.

**3F timings.** Same RTX 5070 Ti, driver 617.42, 274-model fixture, serial headless A B B A order and sampling as 3E. Each cell gives the original → adjacent mean of two run medians. Filter and presentation use GPU timestamps in µs. Whole frames use separate runs in ms. See `$d/times.csv` and `$d/integrated/` for the original matrix and raw evidence.

| API | Size | Filter full | Filter partial | Present full / partial | Frame full | Frame partial |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 800 × 600 | 70 → 64 | 132 → 129 | 19 → 19 / 23 → 23 | 2.83 → 2.84 | 3.18 → 2.96 |
| Vulkan | 1080p | 840 → 219 | 1,042 → 408 | 112 → 92 / 124 → 113 | 4.76 → 3.47 | 4.73 → 3.72 |
| Vulkan | 1440p | 1,471 → 374 | 1,773 → 642 | 210 → 176 / 231 → 212 | 5.42 → 4.11 | 5.97 → 4.48 |
| Vulkan | 4K | 3,298 → 807 | 3,830 → 1,261 | 447 → 401 / 478 → 461 | 8.36 → 5.43 | 9.24 → 6.63 |
| DX12 | 800 × 600 | 84 → 79 | 158 → 156 | 21 → 21 / 24 → 24 | 3.19 → 3.41 | 3.29 → 3.60 |
| DX12 | 1080p | 843 → 271 | 1,041 → 499 | 133 → 94 / 138 → 118 | 4.41 → 4.10 | 4.67 → 4.47 |
| DX12 | 1440p | 1,478 → 463 | 1,785 → 793 | 221 → 172 / 232 → 212 | 5.67 → 4.31 | 6.10 → 4.73 |
| DX12 | 4K | 3,307 → 987 | 3,860 → 1,588 | 451 → 401 / 471 → 454 | 8.37 → 5.88 | 9.22 → 6.68 |

From 1080p through 4K the grid filter saved 52–76% on Ultra. The [High comparison](#3e-integration--based-on-2c963b6) saved 19–62% across those sizes. At 1440p and 4K every Ultra grid pair improved, with mean frame savings of 22–35%. The paused cowboy at all three distances saved 14–36% per frame at those two resolutions. Median startup across 16 launches per side was 643 → 637 ms on Vulkan and 765 → 741 ms on DX12.

**Small DX12 follow-up.** `python -B -X utf8 "$d/repeat.py"` added four A launches and a B A A B repeat at each of 800 × 600 and 1080p. Across all four comparison pairs the smaller full grid rose 3.27 → 3.38 ms and the partial grid 3.35 → 3.53 ms. The partial grid slowed in every pair (+5.6%, +13.8%, +2.8%, +0.4%). A/A averaged +0.6%. The filter alone saved 2 µs, so these measurements cannot attribute the whole-frame regression to the filter. At 1080p the combined means improved 12% full and 9% partial, with mixed directions across pairs.

**Decision** — Retain adjacent groups for opaque Ultra without a viewport size threshold. Keep captures and private surfaces on the original order pending 3G.

**Deferred investigation** — The 800 × 600 DX12 partial grid took 5.6% longer per headless frame across four pairs. The cause remains open. When revisiting, repeat the comparison in a window and separate CPU frame costs from GPU timings before considering a size threshold.

**Future VRAM estimates.** All 120 accepted processes reached both boundaries and recovered, including 28 verification, 12 production, 64 timing and 16 follow-up runs. Maximum sampled growth over idle was 2,310 MiB. For comparable sweeps use the [measured peak workflow](../skills/benchmark-lab-bench/SKILL.md#reuse-measured-vram-peaks). Compute each backend and mode separately, then use the larger estimate for a shared budget. Include follow-ups, exclude the rejected preflight and retain the successful retry. These estimates in MiB precede known allocation floors and resize overlap.

| Size | Peak growth with readback | Peak growth during timing | Suggested PeakMiB for both |
| --- | ---: | ---: | ---: |
| 800 × 600 | 490 | 551 | 1,280 |
| 1003 × 711 | 483 | — | 1,024 for verification |
| 1080p | 1,000 | 1,104 | 1,792 |
| 1440p | 1,247 | 1,257 | 2,048 |
| 4K | 2,310 | 2,282 | 3,584 |

For example, at 1440p the measured estimate plus the original 1,024 MiB overlap would have fit alongside the observed 5,215 MiB board use. Recheck live telemetry on every run. Keep the 85% stop and 2 GiB free reserve.

### 3G — Qualify fades and captures

- [x] Inventory the remaining Standard dispatches on High and Ultra. Try the mapping separately for each compatible four-sample window. Preserve existing indexing whenever Z also selects an actor.
- [x] Move, shrink, remove and reuse [private fade windows](../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs) with nonzero origins. Cover a single fade, overlapping fades, mixed and all-fading views, walls and selection glow. Compare per-sample owners, depth and composited colour, including transparency ordering.
- [x] Check F12 alongside a live view and Photographrwr shots, sequences and catalogues. Compare transparent RGBA with glow off and on. Verify the viewer and capture cannot affect one another and that Classic and fallback routes stay unchanged.
- [x] Compare against approved hashes first, then investigate any mismatches. On both APIs measure private filter time, frame time and export time separately from correctness runs.

**Review 3G** — Record which paths benefit and which retain their existing order. Require identical output for each adopted path. Decide whether enough cost remains to open 3H.

#### 3G comparison · Based on `3558e9d`

High filters a private draw or direct photograph in a separate call. Ultra also issues one dispatch for each private window and one for the capture camera. Each can group the four samples along X without changing the order of actors. The 3F shader already handles the window origin, sample lane and early clear. Leave compact queues and actor-indexed Z dispatches alone.

**Fade checks.** The isolated release probe in `target/voxel-visibility/3558e9d/3g/` used the original order for A and adjacent groups for B. On High and Ultra under Vulkan and DX12, [verify_fade_stack](../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) matched 19 pairs per configuration, 76 in total. Hash the ordered private records and resolved pixels separately. Checks include coincident depths, reversed actors, glass, removal and fallback recovery. [Window and capacity tests](../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) compared moving bounded windows with full-view controls, including paired glow, viewport offsets, solo fades and shared opaque depth. High camera wall and Ultra narrow-opening checks passed on both APIs.

**Live and exported colour.** Both APIs and both profiles matched the [Plan 46 decoded RGBA references](archive/plan_00046_enhanced_outlines.md#stage-4-evidence). Eight concurrent F12 checks covered plain and glowing shots. The glowing shot retained its frozen cyan while the live selection changed. All 28 live selection-fade frames matched High’s prior captures or Ultra’s control. The resize and forced Ultra budget fallback checks passed.

For Photographrwr use the 320 × 240 cowboy shot from Plan 46, the 5 FPS loop and the two-model `lab/pair` catalogue with vanilla animations. In each configuration the two shots, three glowing sequence frames and two glowing catalogue images matched the saved hashes. The five plain sequence and catalogue frames matched newly rendered controls. This compares each frame to its corresponding reference and leaves the historical one-pixel difference between a shot and frame 0002 open.

**Reproduction.** Set `$d = 'target/voxel-visibility/3558e9d/3g'`. The local `prepare.py` applies the comparison to an archive of the baseline with a dedicated Cargo feature. In the scratch copy only, B maps dense planar calls to adjacent groups. The WESL, opaque live order, buffers and actor order stay fixed. Use static DXC and release builds of both library test hosts and the CLI. CLI SHA-256 `a78e8fa984ea7831e8081cd981325a10ef2aee67f958b9414c78cca7a8df7c26`. Run each script serially from the workspace root. The supervisor allows 3,072 MiB peak, 512 MiB overlap and 2,048 MiB reserve.

```powershell
python -B "$d/check.py" verify
python -B "$d/walls.py"
python -B "$d/exports.py" host
python -B "$d/selection.py"
python -B "$d/exports.py" cli
python -B "$d/check.py" timing
python -B "$d/last.py"
python -B "$d/report.py"
```

**Private timing.** RTX 5070 Ti, driver 617.42, 1920 × 1080, 4× MSAA. Use [Plan 47’s fixture](../../crates/bevy_voxel_anim/src/render/raster/fades/tests/profile.rs) with ten cowboys, partial overlap and two or nine fades. Stamp each contour dispatch, omit the first opaque pair and sum the private pairs per frame. Take the median of 32 frames. Use separate uninstrumented 121-frame runs for wall time. Each column averages the two process medians per side in A B B A order. No image readback during these measurements.

| API | Profile | Two fades, filter µs | Two fades, frame ms | Nine fades, filter µs | Nine fades, frame ms |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | High | 38.2 → 38.1 | 1.530 → 1.539 | 174.6 → 174.6 | 1.960 → 1.947 |
| Vulkan | Ultra | 26.8 → 27.9 | 1.962 → 1.975 | 122.7 → 126.3 | 3.251 → 3.223 |
| DX12 | High | 49.1 → 48.8 | 2.120 → 2.098 | 223.2 → 221.0 | 2.582 → 2.588 |
| DX12 | Ultra | 29.6 → 29.9 | 2.341 → 2.340 | 134.7 → 133.4 | 4.021 → 4.007 |

**Export timing.** Separately export 14 glowing cowboy frames at 24 FPS and 1920 × 1080 in A B B A order. Each configuration produced byte-identical PNGs on all four launches. The supervisor polls every 250 ms, so the apparent 258 ms saving in the first Vulkan High pair is sensitive to polling. Also check file timestamps from the before acknowledgement to the final boundary write in `events.tsv` and from the first to last PNG. These are approximate elapsed times including encoding and file I/O. All values below are means in ms.

| API | Profile | Supervisor interval | Acknowledgement to final event | First to last PNG |
| --- | --- | ---: | ---: | ---: |
| Vulkan | High | 1,377 → 1,248 | 1,239 → 1,201 | 969 → 936 |
| Vulkan | Ultra | 1,502 → 1,502 | 1,311 → 1,313 | 943 → 946 |
| DX12 | High | 1,500 → 1,510 | 1,366 → 1,363 | 951 → 955 |
| DX12 | Ultra | 1,747 → 1,745 | 1,499 → 1,490 | 956 → 952 |

Low vertex-direct Classic matched on both APIs. Its log identifies the path with `requested_voxel_path=vertex-direct`. Corrected the local checker after it expected a separate Classic label and rechecked the existing output. All 159 supervised processes reached both boundaries and recovered. Peak sampled board growth was 736 MiB. Keep the logs in `$d/jobs/`. The comparison switches and timestamps are confined to the scratch build.

**Decision** — Adopt adjacent scheduling for architectural simplicity. The private filter changes ranged from a 2.2 µs saving to a 3.6 µs increase. Whole-frame changes stayed within 1.1%. Export timings lacked a consistent gain across profiles and APIs. The experiment covers two partial-overlap layouts at 1080p and one short export sequence. It does not establish a crossover for screen-filling private windows or long exports.

High and Ultra now call [one dispatch helper](../../crates/bevy_animated_pointclouds/src/render/standard.rs) for dense Standard windows, including private fades, F12 and Photographrwr. It uses the actual window width and falls back to four Z planes when packing the samples along X would exceed the device limit. Compact queues and actor-indexed Z dispatches keep their existing indexing.

**Production checks · working tree over `3558e9d`.** `cargo fmt --all --check` and strict renderer library Clippy passed with and without `visibility-probe`. The release renderer library suite passed 304 tests with 148 ignored by default. Built the renderer tests with `bevy/statically-linked-dxc` and the host tests and CLI with `static-dxc`, without the comparison feature.

The local runner `python -B $d/adoption.py` took `library`, `viewer` and `photos` in separate runs. All 58 supervised jobs under `$d/adopt/jobs/` passed on Vulkan and DX12. Each High and Ultra combination covered `verify_fade_stack`, `verify_windows`, `verify_regions`, `verify_capacity`, both F12 references, raster recovery, selection fading and six CLI cases. Ultra also passed `verify_split_dispatch` with a forced limit of 32 on each API. All 28 viewer frames matched the 3G adjacent variant. The 56 decoded F12 and CLI images matched Plan 46 references or the 3G glow-off controls. No new timings or interactive review.

### 3H — Compare tile-local sample planes

- [ ] If warranted, compare four contiguous sample records per pixel with four sample planes inside each 8 × 8 output tile. In the latter layout each sample group writes adjacent pixels. Keep the same record size and sample identities.
- [ ] Separate the effects of layout and dispatch order by testing each alone and together. Include all readers and writers, especially presentation, selection glow, fades and transparency resolve. Verify sample parity, peak storage and end-to-end time against the accepted 3E–3G paths.

**Review 3H** — Change the shared layout only if the full pipeline benefits. The isolated write controls in 3D cannot establish that. Keep [other locality experiments](plan_00043_voxel_renderer_follow_ups.md#other-workgroup-order-experiments) separate.

### Deferred Classic experiment

The original Stage 3 proposal still applies to compacted two-instance Classic. Only revisit it if that route warrants optimisation. Keep both footprints in depth generation. Let one mask invocation share the centre projection, test the main footprint first and skip the outline when the point already survives. Check outline-only winners, width and bias differences, divergence, register pressure and throughput. Keep both hardware instances.

## Stage 4 — Simplify interior coverage

**Deferred after 3C.** Use the retained Stage 3 path. Start only if edge tests or sample visits remain expensive. Compare against the same unfiltered hardware reference, including on DX12.

- [ ] Identify samples guaranteed to be inside the inset occluder. Skip triangle edge tests there only when the correct depth is known. Keep exact tests on boundaries and wherever the two triangles could yield different depths.
- [ ] Preserve the expanded candidate footprint, reverse-Z comparison, clipping, sample positions and current 1/256 px margin and four-ULP depth allowance. Test fractional edges and diagonals. Measure narrow and wide billboards independently.

**Checkpoint B** — Separate any coverage gain from the Stage 3 change in tested footprints. Use the sample counts to decide whether coarse depth, competing writes or another cost deserves the next experiment.

## Stage 5 — Try reduced-resolution depth

Keep 4× MSAA fixed for this experiment. [Plan 43’s deferred 2× versus 4× comparison](plan_00043_voxel_renderer_follow_ups.md#stage-5--check-visibility-and-sample-costs) changes the sample count at full resolution separately.

Start with a 400 × 300 visibility grid for an 800 × 600 image. A quarter as many cells does not guarantee a fourfold speedup. Keep the hardware draw at full resolution.

| Variant | Conservative rule | What it can save |
| --- | --- | --- |
| Reduce full-resolution depth | Take the reverse-Z minimum of all 16 nearest samples in each 2 × 2 block, including uncovered zeros. | Mask queries only. Include reduction cost. |
| Build coarse depth directly | Allow an opaque footprint to occlude a cell only if it covers every sample. Use its farthest guaranteed depth and combine guarantees with reverse-Z maximum. | Full-resolution depth construction. Small distant points may occlude no cells. |

- [ ] Reject a tested footprint only when its nearest possible depth is strictly behind every touched cell’s guarantee after tolerance. Retain or refine ambiguous cases. Test odd dimensions, border cells, thin contours and holes.
- [ ] Compare memory, generation cost, queries, extra survivors and redraw time. Check whether the small projected footprints in the distant grid erase the benefit.

## Stage 6 — Reduce competing atomic writes

- [ ] Bin actual depth updates and mask writes by projected width and tested layer. Existing visit and early-exit counters do not measure collisions. Compare spread-out and stacked footprints with matched sample visits. Measure updates per distinct pixel and sample, plus mask writes per word. Use timings to establish whether collisions actually stall the GPU.
- [ ] Try an atomic load before `atomicMax` to skip already beaten depth updates. Measure the extra load on sparse scenes. Preserve equal-depth ownership rules in any diagnostic path.
- [ ] Where supported, combine depths targeting the same pixel **and sample** within a subgroup. Separately combine mask bits targeting the same word. Compare each with the portable implementation. Reuse the [Plan 38 probes](archive/plan_00038_subgroup_and_wave_research.md#stage-3--reduce-atomic-contention) and compare with [Plan 25’s per-actor winner experiment](archive/plan_00025_compute_rasterisation.md#8d6b--test-wave-cooperation).

**Checkpoint C** — Choose whether tile ownership is worth its setup cost. Record adapter requirements and the fallback. Revisit fusion only if scan time or intermediate traffic remains material.

## Stage 7 — Give each tile one owner

Here the owner is the workgroup responsible for opaque visibility. Exclude fading clouds from the opaque occluder depth. Keep [independent fade winners](archive/plan_00047_multiple_fading_characters.md#stage-7--production-adoption) separate. Compare the cost of building new High bins with the [regional binning trade-offs](archive/plan_00025_compute_rasterisation.md#97e--bin-oversized-voxels-by-region) already measured on Ultra.

- [ ] Bin projected bounds into 8 × 8 and 16 × 16 pixel tiles. Give each tile one workgroup and each sample one owner. Resolve the tile locally and write completed depths once.
- [ ] Include bin construction, duplicated large footprints, list storage, imbalance and overflow recovery. Force a hotspot and list overflow. Fall back safely without consuming partial results.
- [ ] Consult [Plan 25’s hierarchical depth trial](archive/plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection) before adding a hierarchy to High. Separate points skipped before skinning from projected samples rejected in a tile. The hybrid draw can leave extra contenders to hardware. A full compute rasteriser must resolve the actual winning sample and draw-order ties.

## Stage 8 — Fuse the mask and compaction

- [ ] Keep depth generation separate so all occluders are complete before testing. Compare the [existing ordered scan](../../crates/bevy_animated_pointclouds/src/render/diagnostics/compact.wgsl) with testing points and scanning local survivor bits in the same workgroup. Preserve character-local order across batches and write the indirect command once.
- [ ] Test empty commands, partial workgroups and large models. Measure saved mask traffic and dispatch cost against synchronisation, occupancy and lost parallelism. Recheck the best combination against shipping High and unfiltered Standard, including full draw and contour time. Enable cache or bypass only if separately adopted.

**Checkpoint D** — Recommend what to keep, defer or discard. Report negative results too. Return adoption decisions to [Plan 43, Stage 6](plan_00043_voxel_renderer_follow_ups.md#stage-6--verify-and-decide) and any portability constraints to [Plan 27](plan_00027_point_cloud_render_strategies.md#opt-in-high).

## Review log

| Checkpoint | Revision and evidence | Decision and next experiment |
| --- | --- | --- |
| A · Reuse and bypass | [Original sweep](#controlled-camera-sweep) | Deferred. Retain 16 px. |
| Stage 3 scope | Source review at `6fe16e1` | Establish an unfiltered Standard control before removing Classic footprint tests from High. No adoption decision. |
| 3A · Reference and baseline | `6fe16e1` plus instrumentation · 20 supervised processes · both APIs lost the same eight samples | Approved · Use unfiltered Standard as the reference. Match visibility layers to the actual draw in 3B. |
| 3B · Body-only candidate | `20c4c2e` plus change · Vulkan and DX12 exact sample parity · zero outline work across 96 stops | Keep for 3C qualification. Frame cost remains unmeasured. |
| 3C · Body-only visibility | `34fe670` · 17 exact comparisons per API · 72 headless measurements and 40 windowed checks | Approved · Retain body only for Standard, defer Stage 4 and profile contours next. |
| 3D · Standard filter | `bacc5e8` · 40 matching reordered captures · two APIs | Approved · Test neighbouring MSAA groups on opaque High. |
| 3E · Opaque High | `2c963b6` plus integration · 70 matching sample and colour comparisons · 116 supervised processes | Approved · Retain for opaque High at all sizes. |
| 3F · Opaque Ultra | `f3d01a0` plus integration · 84 matching comparisons · 120 successful supervised processes | Approved · Retain at all sizes. Defer investigation of the 800 × 600 DX12 partial-grid regression. |
| 3G · Fades and captures | `3558e9d` plus isolated probe · 76 fade-stack matches · 159 supervised runs | Approved · Share adjacent scheduling across compatible Standard windows for simplicity. |
| B · Interior coverage | | |
| C · Depth and contention | | |
| D · Combined results | | |
