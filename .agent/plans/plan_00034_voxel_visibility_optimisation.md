# animatrwr — Optimise GPU voxel visibility

**Status** — Keep 16 px · High promoted · Adaptive bypass and caching deferred

When is it cheaper to identify hidden voxels than to draw them all? Keep the distant grid’s GPU savings, avoid paying for expensive close-up visibility tests and preserve every visible main and outline sample.

## Progress

| Stage | Experiment | Status |
| --- | --- | --- |
| 1 | [Measure the work](#stage-1--measure-the-work) | [Sweep results](#controlled-camera-sweep) ready · Live checks remain |
| 2 | [Reuse or bypass visibility](#stage-2--reuse-or-bypass-visibility) | Deferred · [Plan 43](plan_00043_voxel_renderer_follow_ups.md#stage-5--check-visibility-and-sample-costs) · A |
| 3 | [Test both layers together](#stage-3--test-both-layers-together) | Ready after [High promotion](archive/plan_00018_voxel_rendering.md#pre-7c7--promote-voxel-visibility) |
| 4 | [Simplify interior coverage](#stage-4--simplify-interior-coverage) | Proposed · B |
| 5 | [Try reduced-resolution depth](#stage-5--try-reduced-resolution-depth) | Proposed |
| 6 | [Reduce competing atomic writes](#stage-6--reduce-competing-atomic-writes) | Proposed · C |
| 7 | [Give each tile one owner](#stage-7--give-each-tile-one-owner) | Conditional |
| 8 | [Fuse the mask and compaction](#stage-8--fuse-the-mask-and-compaction) | Conditional · D |

Start from [High with Standard contours](plan_00027_point_cloud_render_strategies.md#25b--give-high-standard-contours). [Plan 18’s promotion checkpoint](archive/plan_00018_voxel_rendering.md#pre-7c7--promote-voxel-visibility) predates this change. Distinguish the historical two-layer control from the current main-only Standard draw. Recheck the active path and 16 px cutoff before comparing shader changes. Keep Medium indirect as the unfiltered control. Stop at each lettered checkpoint and revise the shortlist together. The later experiments can proceed independently of [surface opacity](archive/plan_00018_voxel_rendering.md#7c7--preview-surface-opacity-in-the-viewer).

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

```mermaid
flowchart LR
    S[Posed centres] --> V{View decision}
    V -->|Recompute| D[Clear and build depth for both layers]
    D --> M[Keep points visible in either layer]
    M --> C[Compact ordered indices and write commands]
    C --> H[Full-resolution hardware draw]
    V -->|Exact cache hit| R[Reuse remap and commands]
    R --> H
    V -->|Bypass| U[Unfiltered indirect commands]
    U --> H
```

Reuse and cost-based bypass are proposed additions to the [current submission path](../../crates/bevy_voxel_anim/src/render/indirect/hybrid.rs). Preserve the existing fallback for unsupported views. Keep Auto, F12 and Photographrwr unchanged.

- **Compare three paths.** Use unfiltered Medium indirect for image correctness and the cost of drawing everything. Use forced full-resolution High for the existing visibility cost. Change one decision per candidate, then remeasure combinations that earned their place.
- **Protect every winner.** Run the [visibility probe with `--redraw`](../../tools/voxel-visibility/README.md#test-the-indirect-redraw) and exercise the candidate in the [viewer comparison](../../tests/voxel_submission/interactive.rs). Verify the intended path ran. Require zero missing hardware winners, identical resolved RGBA, stable point order and valid indirect commands. Count extra survivors separately. Include one-sample gaps, outline-only winners, ties, near-plane crossings, empty views and subpixel movement.
- **Time separately.** Follow the [LAB BENCH workflow](../skills/benchmark-lab-bench/SKILL.md) in release builds. Alternate matched runs, establish same-path noise and keep blocking readback and diagnostic counters out of timings. Record GPU stages, CPU preparation, frame median and p95, warm entry and peak scratch allocation. Confirm consequential regressions in windowed runs.
- **Record evidence.** Save reproducible settings, revision, adapter, driver, commands and raw results under `target/voxel-visibility/<revision>/<experiment>/`. Summarise findings at each checkpoint. Keep rejected variants reproducible without adding permanent switches.

## Stage 1 — Measure the work

- [x] Compare the running pink cowboy interactively. The [7C.4 user review](archive/plan_00018_voxel_rendering.md#7c4--try-high-in-the-viewer) found roughly 400 → 30 FPS on High while Medium indirect stayed fast at close range. Exact Medium timings were not recorded.
- [x] Try a 64 px per-layer cutoff before timing. In the [visibility shader](../../crates/bevy_voxel_anim/src/render/diagnostics/visible.wgsl), keep a point if either layer exceeds 64 px along either axis. Skip that layer’s depth and mask traversal. Preserve the 127 px arithmetic guard and both hardware layers. Based on `a5f0ca2`, all 12 paired RGBA shots matched Medium indirect, including two closer views at 421 × 613. Verified with `cargo test --locked --features visibility-probe --test voxel_submission high_matches_medium_through_camera_and_grid_changes -- --ignored --test-threads=1`.
- [x] Repeat the interactive zoom with High. The user observed a slowdown followed by recovery at extreme zoom. See the [64 px trial](#64-px-trial).
- [x] Try [16 px](#16-px-trial) next and verify image parity across the transition.
- [x] Repeat the interactive zoom and check LAB BENCH. The user reported frame times at or below 3 ms during the single-view zoom, with about 1 ms variation across the range. LAB BENCH also worked. Keep 16 px for now and defer 32 px.
- [ ] Compare High and Medium indirect at the same extreme close-up and inside the model. Check outlines and clipping in both zoom directions. Distinguish a visibility mismatch from the camera intersecting the geometry before changing how it renders.
- [x] Replay a fixed camera sweep in release with Medium indirect, original High (127 px) and the 64 px and 16 px trials, then hold identical close poses. Record physical viewport size, active path, estimated widths at the target, depth and mask times and frame times. Look for a crossover independently of the safety limit.
- [x] Add an [offscreen camera sweep](../../tools/voxel-visibility/README.md#sweep-camera-distance) with separate frame, GPU and work counter modes. Verify that every sampled view used native indirect drawing and the requested compaction path.
- [x] Reconcile the sweep with [7C.5 live statistics](archive/plan_00018_voxel_rendering.md#7c5--inspect-live-visibility). The 800 × 600 full and partial grid counts matched the separate atomic counters. The live counts measure retained points across both layers. Use the offline probe for true winners.
- [x] Reproduce full and partial grids and move the camera towards a single paused character with a fixed submitted roster. Hold each camera still at 800 × 600 and 1920 × 1080.
- [ ] Compare a continuous camera pan with a stationary pause at fixed roster to evaluate reuse.
- [ ] Count depth updates and mask writes per layer and bin by actual projected width before testing contention. The sweep records depth bounding pixels and mask exits by layer, total sample visits per pass, on-screen skips by layer and offscreen bounds separately.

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

Working tree based on `a5f0ca2`. High and compacted benchmarks use a 16 px per-layer limit in the [hybrid pipeline](../../crates/bevy_voxel_anim/src/render/indirect/hybrid.rs). The [reference probe](../../tools/voxel-visibility/README.md#try-high-in-the-viewer) keeps the 127 px safety limit for its exact point-list comparison. Skipping a layer can retain extra points even when the final image is identical.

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

- [ ] **Adaptive bypass first.** Estimate work before dispatch from submitted point counts and projected main and outline areas. Use CPU-side inputs without GPU readback. When unfiltered drawing wins, skip the visibility clear, depth, mask and compaction passes for the entire view. Keep High selected.
- [ ] Sweep in both directions with separate enter and exit thresholds. Check that close-up frame times approach Medium indirect within measured noise, the distant grid still compacts and neither transition flickers or reuses stale commands. Record prediction cost and bypass frequency.
- [ ] Follow [7C.6](archive/plan_00018_voxel_rendering.md#7c6--reuse-or-bypass-compaction) and its [invalidation checklist](archive/plan_00018_voxel_rendering.md#visibility-reuse-and-projected-footprint). On an exact per-view hit reuse the remap and commands, skip visibility and compaction, and still draw. Compare with forced recomputation after camera motion, pose changes, slot reuse, resize and buffer replacement.
- [ ] Invalidate the whole view when an occluder moves. Test a stationary character emerging behind it. Consider caching static depth separately only if measurements justify retesting affected masks.
- [ ] **Optional mixed submission.** If one large foreground character makes whole-view bypass wasteful, draw large characters unfiltered and compact distant ones. Preserve draw order. Omitting a bypassed occluder from depth may keep extra points. Verify no contributor disappears and count extra draw calls.

**Checkpoint A** — Decide which policies to retain. Identify the most expensive remaining camera cases. Force recomputation for subsequent kernel comparisons so caching or bypass cannot hide their cost.

## Stage 3 — Test both layers together

- [ ] Keep both layers in depth generation. In the mask pass let one invocation own a point, share the centre projection, test main first and skip the outline test as soon as main survives.
- [ ] Verify outline-only survivors and different widths and depth offsets. Compare avoided outline work and mask writes against branch divergence, register pressure and reduced parallelism. Keep both hardware instances.

## Stage 4 — Simplify interior coverage

- [ ] Identify samples guaranteed to be inside the inset occluder. Skip triangle edge tests there only when the correct depth is known. Keep exact tests on boundaries and wherever the two triangles could yield different depths.
- [ ] Preserve the expanded candidate footprint, reverse-Z comparison, clipping, sample positions and current 1/256 px margin and four-ULP depth allowance. Test fractional edges and diagonals. Measure narrow and wide billboards independently.

**Checkpoint B** — Review each change separately and together. Use the sample counts to decide whether coarse depth, competing writes or another cost deserves the next experiment.

## Stage 5 — Try reduced-resolution depth

Keep 4× MSAA fixed for this experiment. [Plan 43’s deferred 2× versus 4× comparison](plan_00043_voxel_renderer_follow_ups.md#stage-5--check-visibility-and-sample-costs) changes the sample count at full resolution separately.

Start with a 400 × 300 visibility grid for an 800 × 600 image. A quarter as many cells does not guarantee a fourfold speedup. Keep the hardware draw at full resolution.

| Variant | Conservative rule | What it can save |
| --- | --- | --- |
| Reduce full-resolution depth | Take the reverse-Z minimum of all 16 nearest samples in each 2 × 2 block, including uncovered zeros. | Mask queries only. Include reduction cost. |
| Build coarse depth directly | Allow an opaque footprint to occlude a cell only if it covers every sample. Use its farthest guaranteed depth and combine guarantees with reverse-Z maximum. | Full-resolution depth construction. Small distant points may occlude no cells. |

- [ ] Reject a layer only when its nearest possible depth is strictly behind every touched cell’s guarantee after tolerance. Retain or refine ambiguous cases. Test odd dimensions, border cells, thin contours and holes.
- [ ] Compare memory, generation cost, queries, extra survivors and redraw time. Check whether the small projected footprints in the distant grid erase the benefit.

## Stage 6 — Reduce competing atomic writes

- [ ] Compare spread-out and stacked footprints with matched sample visits. Measure updates per distinct pixel and sample, plus mask writes per word. Use timings to establish whether collisions actually stall the GPU.
- [ ] Try an atomic load before `atomicMax` to skip already beaten depth updates. Measure the extra load on sparse scenes. Preserve equal-depth ownership rules in any diagnostic path.
- [ ] Where supported, combine depths targeting the same pixel **and sample** within a subgroup. Separately combine mask bits targeting the same word. Compare each with the portable implementation. Reuse the [Plan 38 probes](archive/plan_00038_subgroup_and_wave_research.md#stage-3--reduce-atomic-contention) and compare with [Plan 25’s per-actor winner experiment](archive/plan_00025_compute_rasterisation.md#8d6b--test-wave-cooperation).

**Checkpoint C** — Choose whether tile ownership is worth its setup cost. Record adapter requirements and the fallback. Revisit fusion only if scan time or intermediate traffic remains material.

## Stage 7 — Give each tile one owner

Here the owner is the workgroup responsible for opaque visibility. Exclude fading clouds from the opaque occluder depth. [Plan 35](archive/plan_00035_surface_storage.md#stage-3--prototype-sparse-tiled-independent-surfaces) can reuse the binning work, but overlapping translucent clouds each need an independent winner per sample.

- [ ] Bin projected bounds into 8 × 8 and 16 × 16 pixel tiles. Give each tile one workgroup and each sample one owner. Resolve the tile locally and write completed depths once.
- [ ] Include bin construction, duplicated large footprints, list storage, imbalance and overflow recovery. Force a hotspot and list overflow. Fall back safely without consuming partial results.
- [ ] Share [coverage and contention findings](archive/plan_00025_compute_rasterisation.md#coarse-visibility-and-atomic-contention) with [Plan 25’s hierarchical depth trial](archive/plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection). Separate points skipped before skinning from projected samples rejected in a tile. The hybrid draw can leave extra contenders to hardware. A full compute rasteriser must resolve the actual winning sample and draw-order ties.

## Stage 8 — Fuse the mask and compaction

- [ ] Keep depth generation separate so all occluders are complete before testing. Compare the [existing ordered scan](../../crates/bevy_voxel_anim/src/render/diagnostics/compact.wgsl) with testing points and scanning local survivor bits in the same workgroup. Preserve character-local order across batches and write the indirect command once.
- [ ] Test empty commands, partial workgroups and large models. Measure saved mask traffic and dispatch cost against synchronisation, occupancy and lost parallelism. Recheck the best combination against both original baselines with normal cache and bypass policies.

**Checkpoint D** — Recommend what to keep, defer or discard. Report negative results too. Return adoption decisions to [Plan 43, Stage 6](plan_00043_voxel_renderer_follow_ups.md#stage-6--verify-and-decide) and any portability constraints to [Plan 27](plan_00027_point_cloud_render_strategies.md#opt-in-high).

## Review log

| Checkpoint | Revision and evidence | Decision and next experiment |
| --- | --- | --- |
| A · Reuse and bypass | | |
| B · Layer and coverage costs | | |
| C · Depth and contention | | |
| D · Combined results | | |
