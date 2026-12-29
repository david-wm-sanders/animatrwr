# animatrwr — Smooth GPU-indirect fading and model-specific distances

**Status** — Proposed · Follow-up to [Plan 39](archive/plan_00039_compute_camera_fade.md#review-log) · Reference `937cb95`

Can Medium's GPU-built indirect path blend nearby characters smoothly while keeping the rest of the scene on GPU submission? Separately, can large models fade early enough to hide near-plane clipping without making small characters disappear too soon?

Keep the signed-off viewer defaults until each experiment earns adoption. Either improvement can ship independently.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| [1](#stage-1--establish-controls) | Can we reproduce grain and clipping independently? | Next |
| [2](#stage-2--smooth-gpu-built-indirect-fading) | Can a private surface replace exactly one opaque actor? | Pending · Checkpoint A |
| [3](#stage-3--model-specific-fade-distances) | Which stable distance rule helps oversized models? | Pending · Checkpoint B |
| [4](#stage-4--verify-interactions) | Which changes are safe to adopt together? | Pending · Checkpoint C |

## Stage 1 — Establish controls

- [ ] Reuse the [39C sweep and 39E comparisons](archive/plan_00039_compute_camera_fade.md#39e-measurement-method). Record revision, backend, effective path, settings, camera, pose, dimensions and hashes. Compare each route with its own opaque and rear-only controls. Keep the rear panda at unit scale.
- [ ] Hold the cowboy and camera fixed. Compare quarter, half and three-quarter opacity with Medium direct, CPU-built indirect and GPU-built indirect. Use Low as the ordered-dither control. Separate the visible 4 × 4 coverage pattern from changes in the nearest visible point.
- [ ] Reproduce the [snowman crossing](archive/plan_00039_compute_camera_fade.md#large-rig-control-and-visible-pop) on Medium direct. The snowman reaches about 29.6 units forward despite sharing the cowboy’s bind axis. Record the first clipped point, whole-character opacity and visible colour change as the camera passes it.

## Stage 2 — Smooth GPU-built indirect fading

Hold the [shared distance curve](../../crates/bevy_voxel_anim/src/proximity.rs) at 15–30 world units. Start with one partial actor on Vulkan. Keep the [DX12 GPU-counted issue](archive/plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) separate. Leave Low on ordered coverage.

- [ ] Trace [GPU run collection](../../crates/bevy_voxel_anim/src/render/indirect/gpu.rs), [command compaction](../../crates/bevy_voxel_anim/src/voxel_commands.wesl) and [surface ownership](../../crates/bevy_voxel_anim/src/render/surface/ownership.rs). Identify when the private draw is ready relative to command construction and direct fallback.
- [ ] Prototype a per-view exclusion mask at command compaction. Keep the original visibility data for shared skinning and other cameras. Compare filtering during CPU run collection if the extra binding or upload is costly. Preserve binding runs, tie order and membership accounting.

| Character in this view | Opaque command | Private draw |
| --- | --- | --- |
| Fully visible | Both Classic instances | None |
| Partially visible and ready | Exclude both instances | Reuse posed centres and blend the nearest surface including ink once |
| Fully hidden | Exclude both instances | None |

- [ ] Prewarm the private pipelines. Commit the route for the whole view before excluding actors. On pending pipelines, unsupported overlap or budget failure, retain the [dithered path](../../crates/bevy_voxel_anim/src/render/dither.rs) with its original commands. Verify direct fallback separately. A half-opacity actor must never leave an opaque copy behind.
- [ ] Exercise the first fade, a solo actor, empty runs, several binding runs, two views with different distances, a second partial actor, resize and recovery. Confirm unaffected actors still use GPU-built commands. Compare resolved linear colour against the smooth reference and time the no-fade path separately.

**Checkpoint A** — Review grain, first-frame continuity, CPU uploads, GPU time and extra memory. Choose smooth blending, retain dithering or revise the prototype.

## Stage 3 — Model-specific fade distances

Start on Medium direct so this study can proceed independently of Stage 2. Keep one opacity per actor per view, including outlines. Measure distance to the transformed bind axis. Avoid a changing radius that makes a stationary character pulse as its arms swing.

| Candidate | Benefit | Risk |
| --- | --- | --- |
| Shared 15–30 range | Existing controls and predictable grid spacing | Long protrusions can cross the near plane while still visible |
| Fixed model override | Simple control for the snowman | Requires maintenance across packages and variants |
| Cached reach margin | Can cover unfamiliar models automatically | A rare pose or long weapon may dominate the range |

- [ ] Compare bind geometry with representative posed reach. Try shifting both thresholds outward by a fixed margin that preserves the transition width. Compare against a wider band. Define how scale, missing data and explicit [viewer settings](archive/plan_00040_viewer_settings.md) affect the result. Keep any package lookup in the application.
- [ ] Test the cowboy, snowman, unit-scale panda, a small rig and an outstretched hand. Record stationary playback, head-on and sideways travel, retreat, Shift and wheel-adjusted speed. Compare opacity at clipping, visible pops, time in the band and premature disappearance.
- [ ] Test adjacent characters 65 units apart. Equal outer radii above 32.5 units can overlap. For mixed models check the sum of their radii. Compare a cap with the existing multiple-fade fallback and record when High or Ultra changes path.

**Checkpoint B** — Review matched clips and decide whether to keep the shared range, allow exceptions or derive a stable margin. Agree on override precedence before changing settings or public APIs.

## Stage 4 — Verify interactions

- [ ] Cross the accepted candidates with the original controls. Cover single view, interactive LAB BENCH, two cameras, manual fades and disabled proximity. Check that F12, Photographrwr and timed benchmarks remain independent.
- [ ] Follow the [supervised comparison workflow](../skills/benchmark-lab-bench/SKILL.md). Compare approved hashes first and capture changed frames for review. Report first-entry and steady-state costs, allocation peaks and recovery for supported routes on each backend.
- [ ] Record decisions and remaining limitations. Update the [render architecture](../../crates/bevy_voxel_anim/docs/render-architecture.md), settings guidance and regression tests for adopted changes.

**Checkpoint C** — Review visual results and cost before promoting either change. Keep overlapping surface composition and transparent mesh ordering separate unless the evidence makes them necessary.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · GPU-built indirect | | |
| B · Distance policy | | |
| C · Adoption | | |
