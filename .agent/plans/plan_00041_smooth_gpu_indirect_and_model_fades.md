# animatrwr — Smooth GPU-indirect fading and model-specific distances

**Status** — Proposed · Follow-up to [Plan 39](archive/plan_00039_compute_camera_fade.md#review-log) · Reference `937cb95`

**Handover** — Investigate [intermittent near-camera popping in Ultra LAB BENCH](#high-versus-ultra-near-camera-pop). The skeleton remained visible and neither resizing nor switching fullscreen restored the voxels or fade. Next, trace one actor from the camera distance calculation to the completed Ultra frame. Keep High as the control and retain the signed-off 15–30 unit range.

Can Medium's GPU-built indirect path blend nearby characters smoothly while keeping the rest of the scene on GPU submission? Separately, can large models fade early enough to hide near-plane clipping without making small characters disappear too soon?

Keep the signed-off viewer defaults until each experiment earns adoption. Either improvement can ship independently.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| [1](#stage-1--establish-controls) | Does Ultra pop more than High, and can we separate clipping from blending and grain? | Next |
| [2](#stage-2--smooth-gpu-built-indirect-fading) | Can a private surface replace exactly one opaque actor? | Pending · Checkpoint A |
| [3](#stage-3--model-specific-fade-distances) | Which stable distance rule helps oversized models? | Pending · Checkpoint B |
| [4](#stage-4--verify-interactions) | Which changes are safe to adopt together? | Pending · Checkpoint C |

## Stage 1 — Establish controls

### High versus Ultra near-camera pop

During [Plan 46’s glow review](archive/plan_00046_enhanced_outlines.md#viewer-glow-scaling-trial) at `74d0e41` with the 4–16 px viewer trial, the user reported smooth near-camera fading on High but individual voxels popping in and out on Ultra. The exact pose, route, camera speed and backend are unknown. [Plan 39’s snowman](archive/plan_00039_compute_camera_fade.md#large-rig-control-and-visible-pop) showed a different surface becoming visible at the near plane while opacity remained correct. High and Ultra matched there. The [6D checks](archive/plan_00046_enhanced_outlines.md#6d--regression-checks-and-adoption) verified selected frames against each route’s own controls. A transient difference during movement could still pass.

**User observations** — The defect comes and goes in Ultra LAB BENCH. High has faded correctly in every grid run the user observed, including with glow enabled. Single view generally works on both profiles.

**Three subsequent LAB BENCH screenshots** — The closest two foreground figures appear to be missing upper body parts. In the third image, cyan follows a fragment of the pink selection and a detached square. The [glow seed pass](../../crates/bevy_voxel_anim/src/shaders/raster/selection.wesl) reads surface coverage before final colour composition. Check for missing coverage separately from an incorrect fade factor. The screenshots alone do not establish the active route, camera depth or cause.

**Repeat occurrence** — After roughly five normal Ultra launches, the user saw the problem again. Pausing playback and switching fade off and back on in Settings produced no visible change. In two further screenshots one foreground actor looks opaque as voxels pop during camera travel, while background figures show through part of another actor deeper into the approach. The toggle test was not confirmed at both positions. Neither screenshot establishes the distance to the bind axis or which actor owns each sample.

**Selected cowboy reference** — A further screenshot shows the legs with a black contour and cyan halo wrapping across the apparent waist, with open background above. Use that boundary to compare the body samples that seed the glow against the expected pose. The image alone cannot establish whether the torso is in front of the camera.

- [x] Compare the cut with the [CPU skeleton overlay](../../src/plugins/viewer/debug.rs). The user enabled G and reported that the skeleton remained visible as the voxels popped. The screenshot shows green segments extending through the empty area above the surviving pink leg. The black contour and cyan glow follow the remaining voxels. This weakens the whole-character clipping explanation. Joint depths and GPU point coverage remain unmeasured.
- [x] Try resizing the window and entering and leaving fullscreen during a failure. The user reported that neither restored missing voxels or visible fading. A simple projected-size threshold is less likely. The affected points' actual tile spans were not measured, so a bin transition remains unverified.
- [ ] Compare fresh launches and repeated passes within one launch. Freeze the same grid cell, model, clip time and camera transform on a working and failing run. Include the first frames after entering the grid and replay on High. Record backend, frame, visible actor count and effective route.
- [ ] At a fixed camera position verify the [live toggle](../../src/plugins/viewer/ui/tools/menu/settings.rs) reaches the active camera and its [extracted requests](../../crates/bevy_voxel_anim/src/render/surface.rs). Log the foreground model, main and render entity IDs, transformed bind axis, distance, range and opacity. At 22.5 units the [default curve](../../crates/bevy_voxel_anim/src/proximity.rs) predicts 50% with fading enabled and full opacity with it disabled. At or beyond 30 units both settings look identical even if a limb clips. Repeat on the second actor and toggle glow separately.
- [ ] Follow the same draw into Ultra. Match its opaque, private or hidden assignment to the [completed camera report](../../crates/bevy_voxel_anim/src/render/raster.rs) by camera, generation and frame. The [viewer log](../../src/plugins/viewer/camera.rs) reports route or issue changes, so a stable route can conceal changes in the partial and hidden counts. Verify actor identity as well as totals. Check for fallback or a duplicate opaque copy. Compare background-only, opaque and faded samples at the same pixel.
- [ ] If the actor takes the expected route, trace a missing torso point and a surviving leg point on the same draw. Compare CPU and GPU posed positions, [projected bounds](../../crates/bevy_voxel_anim/src/shaders/raster/footprint.wesl), fine tile count, [regional or global bin membership](../../crates/bevy_voxel_anim/src/shaders/raster/atlas.wesl) and raw winners. Ultra routes footprints covering more than 64 fine tiles through larger bins. Check whether the loss follows that boundary before attributing it to fading.
- [ ] Compare a solo Ultra fade with the grid’s [opaque batch plus private pass](../../crates/bevy_voxel_anim/src/render/raster.rs). At the first bad frame check whether the actor was still opaque, had moved into the private pass or was on fallback. Verify point counts, offsets and pose slots across that transition. Record [tile capacity and overflow recovery](../../crates/bevy_voxel_anim/src/render/raster/capacity.rs) separately for each pass. Treat these as hypotheses until a matched replay distinguishes them.
- [ ] Replay [the moving sweep](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) at identical camera positions on High and Ultra. Start paused with glow off, using the cowboy and snowman over the unit-scale panda. Repeat with animation, glow and normal-speed grid travel. Record frame times to distinguish a missed intermediate view from a different image at the same position.
- [ ] At the first disagreement, compare the camera fade factor, private and opaque membership, effective path and fallback reason. Capture the adjacent opaque, faded and rear-only frames. Check whether linear colour follows the expected opacity even when the winning voxel changes.
- [ ] If only Ultra changes winners early, compare [projected coverage and near-plane rejection](../../crates/bevy_voxel_anim/src/shaders/raster/footprint.wesl) with High’s hardware coverage. Check large-square regional bins against direct traversal. If winners match but blending differs, inspect [private presentation](../../crates/bevy_voxel_anim/src/shaders/raster/camera.wesl) and compare with `7f8d438` before deferred resolves. If both routes clip together, carry the example into [Stage 3](#stage-3--model-specific-fade-distances).

### Dithering and reach controls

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
