# animatrwr — Smooth GPU-indirect fading and model-specific distances

**Status** — Stage 1 in progress · Follow-up to [Plan 39](archive/plan_00039_compute_camera_fade.md#review-log) · Reference `937cb95`

**Handover** — The user confirmed that resetting the [grid near plane](#orbit-near-plane-carryover) fixed the observed Ultra clipping. Two Full entries verified the reset. High remains an optional cross-check. Keep the signed-off 15–30 unit fade range and resume [dithering and reach controls](#dithering-and-reach-controls). Revisit the remaining clipping diagnostics if the symptom returns with a normal near plane.

Can Medium's GPU-built indirect path blend nearby characters smoothly while keeping the rest of the scene on GPU submission? Separately, can large models fade early enough to hide near-plane clipping without making small characters disappear too soon?

Keep the signed-off viewer defaults until each experiment earns adoption. Either improvement can ship independently.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| [1](#stage-1--establish-controls) | Does Ultra pop more than High, and can we separate clipping from blending and grain? | [Grid fix verified](#orbit-near-plane-carryover) · Dithering and reach pending |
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
- [x] The user observed one recovery after leaving and re-entering LAB BENCH without restarting the application. The exact camera path and pose were not matched. Repeated switching as a trigger remains unconfirmed.
- [x] Confirm a second recovery without trace features. The user reported a broken first entry and healthy second entry in `target/ultra-fade-baseline-20261231-070831-180-28556.log` on 31 December 2026 (Vulkan, RTX 5070 Ti, Ultra, pink cowboy running). The log shows 274 models at 07:08:40.536 UTC, exit at 07:09:11.720 and 274 models again at 07:09:12.087. The [route logger](../../src/plugins/viewer/camera.rs) reported compute rasterisation with Standard outlines before the first entry and no subsequent fallback. Baseline records neither actor opacity nor the camera path. PowerShell logging alone still allows reproduction. The effect of diagnostic readbacks remains unknown.
- [ ] Compare two passes through the same actor before switching, then repeat after X → single view → X. The [grid](../../src/plugins/viewer/stress_test.rs) respawns the actors and [pose slots](../../crates/bevy_voxel_anim/src/poses.rs) can be reused. The [camera](../../src/plugins/viewer/camera.rs) keeps its entity but resets its controller and transform. Match by model, grid cell, clip time and camera transform. Compare draw IDs, pose slots, point offsets, opacity and route across entries. Changed IDs alone are expected. Repeat on High and across fresh launches if needed.
- [ ] At a fixed camera position verify the [live toggle](../../src/plugins/viewer/ui/tools/menu/settings.rs) reaches the active camera and its [extracted requests](../../crates/bevy_voxel_anim/src/render/surface.rs). Log the foreground model, main and render entity IDs, transformed bind axis, distance, range and opacity. At 22.5 units the [default curve](../../crates/bevy_voxel_anim/src/proximity.rs) predicts 50% with fading enabled and full opacity with it disabled. At or beyond 30 units both settings look identical even if a limb clips. Repeat on the second actor and toggle glow separately.
- [ ] Follow the same draw into Ultra. Match its opaque, private or hidden assignment to the [completed camera report](../../crates/bevy_voxel_anim/src/render/raster.rs) by camera, generation and frame. The [viewer log](../../src/plugins/viewer/camera.rs) reports route or issue changes, so a stable route can conceal changes in the partial and hidden counts. Verify actor identity as well as totals. Check for fallback or a duplicate opaque copy. Compare background-only, opaque and faded samples at the same pixel.
- [ ] If the actor takes the expected route, trace a missing torso point and a surviving leg point on the same draw. Compare CPU and GPU posed positions, [projected bounds](../../crates/bevy_voxel_anim/src/shaders/raster/footprint.wesl), fine tile count, [regional or global bin membership](../../crates/bevy_voxel_anim/src/shaders/raster/atlas.wesl) and raw winners. Ultra routes footprints covering more than 64 fine tiles through larger bins. Check whether the loss follows that boundary before attributing it to fading.
- [ ] Compare a solo Ultra fade with the grid’s [opaque batch plus private pass](../../crates/bevy_voxel_anim/src/render/raster.rs). At the first bad frame check whether the actor was still opaque, had moved into the private pass or was on fallback. Verify point counts, offsets and pose slots across that transition. Record [tile capacity and overflow recovery](../../crates/bevy_voxel_anim/src/render/raster/capacity.rs) separately for each pass. Treat these as hypotheses until a matched replay distinguishes them.
- [ ] Replay [the moving sweep](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) at identical camera positions on High and Ultra. Start paused with glow off, using the cowboy and snowman over the unit-scale panda. Repeat with animation, glow and normal-speed grid travel. Record frame times to distinguish a missed intermediate view from a different image at the same position.
- [ ] At the first disagreement, compare the camera fade factor, private and opaque membership, effective path and fallback reason. Capture the adjacent opaque, faded and rear-only frames. Check whether linear colour follows the expected opacity even when the winning voxel changes.
- [ ] If only Ultra changes winners early, compare [projected coverage and near-plane rejection](../../crates/bevy_voxel_anim/src/shaders/raster/footprint.wesl) with High’s hardware coverage. Check large-square regional bins against direct traversal. If winners match but blending differs, inspect [private presentation](../../crates/bevy_voxel_anim/src/shaders/raster/camera.wesl) and compare with `7f8d438` before deferred resolves. If both routes clip together, carry the example into [Stage 3](#stage-3--model-specific-fade-distances).

### Orbit near-plane carryover

- [x] Inspect `target/ultra-fade-cpu-20261231-071214-428-28556.log` from 31 December 2026. The user saw clipping across several models and suspected zooming out and back in. The screenshot cannot be matched to a particular frame or visit. Across three Vulkan grid visits, 59 private, 23 hidden and 29 opaque samples agreed with the expected CPU opacity. All 170 grid reports matched the sampled frame and expected draw count with no reported fallback. The other 59 nearest actors had no partition entry, including seven inside the fade band. A nearby actor may be outside the frustum. There are no samples beyond the default 60-unit search radius.
- [x] Check the shared camera in a temporary windowless test on `63b0c00`. Bevy 0.20.1's `pan_orbit_camera/controller/projections.rs` sets perspective near to 5% of absolute anchor depth in PreUpdate. [Grid entry](../../src/plugins/viewer/camera.rs) removes the orbit controller in Update and changes only the far plane. Set `last_anchor_depth = -2000.` on the fixture's orbit camera, press X, advance three PreUpdate/Update pairs, then return to single view and repeat without moving. `cargo test --locked -p animatrwr --lib --features ultra-fade-trace-cpu probe_grid_projection_after_orbit_zoom -- --nocapture` passed. The first entry retained near 100 and the second had near 0.1. A point 50 units straight ahead had clip (z, w) of (100, 50) then (0.1, 50). Only the first fails [Ultra's projection test](../../crates/bevy_voxel_anim/src/shaders/raster/footprint.wesl). The temporary assertion captured the defect and was removed.
- [x] Confirm the carryover during a reported failure. In `target/ultra-fade-full-20261231-072252-552-28556.log`, the user zoomed far out in single view and entered the grid on Vulkan Ultra at 07:23:01 UTC. The single grid entry recorded near 761.0656, far 7,735 and 45° vertical FOV. Geometry closer than 761 units along the view axis was clipped long before the fade band. There were no close-range grid samples in this launch. Two entries in the preceding `072019-983-28556` log recorded near 0.8544 and 1.2836 with the same far plane and FOV. These were separate visits, not a matched route.
- [x] Reset the grid near plane to Bevy's perspective default (0.1) when switching controllers, preserving single-view zoom and grid far distance. The [windowless regression](../../src/plugins/viewer/tests.rs) starts with an anchor depth of −15,220, checks the incoming near plane exceeds 760 and verifies a point at 22.5 units survives projection on both grid visits. On `63b0c00` plus working changes, `cargo test --locked -p animatrwr --lib --features ultra-fade-trace-cpu -- grid_resets_the_orbit_near_plane_before_rendering viewer_loads_fallback_and_round_trips_the_grid automated_grid_requests_coalesce fade_trace_labels` passed four tests, none ignored. Full and Baseline dynamic-linking checks and formatting passed. Application Clippy completed with existing warnings outside the changed lines.
- [x] Verify the Ultra fix interactively. The user reported the disappearance resolved. In `target/ultra-fade-full-20261231-072642-666-28556.log` the two entries inherited orbit near values of 106.29507 and 842.08984. Both used 0.1 in LAB BENCH, with far 7,735 and 45° vertical FOV. All 26 GPU samples returned status zero. All 14 paired private opacity uniforms matched CPU opacity to the logged four decimal places. The launch exited cleanly.
- [ ] Optional cross-check on High with the same distant orbit. If clipping recurs, also try travelling far away and back entirely within the grid. The [grid wheel](../../src/plugins/viewer/camera/grid.rs) adjusts movement speed.

### Ultra fade trace

Working tree on `ce75158`. Keep the interactive [trace](../../crates/bevy_voxel_anim/src/render/raster/trace.rs) opt-in and independent of the offline `visibility-probe` feature. Exclude it from performance measurements. Retire the diagnostic once the failure is understood and a smaller regression test covers its cause.

- [x] Record the nearest character on each Ultra viewer camera, including proximity-hidden and frustum-culled draws. Compare the expected opacity with the factor that reaches partitioning, the pose slot and the dense point range. Join to the previous frame's completed report after publication.
- [x] Sample GPU projection records, tile status, the private opacity uniform and raw winning samples asynchronously. Allow one mapping in flight. Keep the rendering shaders unchanged.
- [x] Validate the trace against a known opaque → partial → hidden → opaque transition and compare captures against Plan 46.
- [x] Separate CPU routing diagnostics from extra GPU work. Look up names by root from the viewer catalogue and current grid or selection, leaving character archetypes unchanged. Two roots can share a model asset.
- [ ] Compare matched launches in each mode. Record failures per fresh launch separately from re-entries in the same process. Keep camera route, actor, settings and backend consistent. An intermittent failure can disappear by chance.
- [ ] Compare a failing interactive grid trace with a healthy launch. Establish whether the first divergence is in pose, projection, actor assignment or presentation before changing rendering.

**Interactive capture.** From the repository root, run once per launch in PowerShell. Press X, approach the cowboy and hold the camera still for a second if the defect appears. Keep logging through the next grid entry. The `Stress test enabled` and `Stress test disabled` lines separate attempts within one log. An instance launched before the trace build cannot emit these diagnostic samples.

| [Launcher](../../scripts/Trace-UltraFade.ps1) | Cargo feature | What changes |
| --- | --- | --- |
| `.\scripts\Trace-UltraFade.ps1 -Mode Baseline` | No trace feature | Ordinary Ultra viewer with the same PowerShell console logging |
| `.\scripts\Trace-UltraFade.ps1 -Mode CPU` | `ultra-fade-trace-cpu` | Adds model lookup, camera and draw extraction, partition and report logs |
| `.\scripts\Trace-UltraFade.ps1 -Mode Full` (default) | `ultra-fade-trace` | Adds [GPU readbacks](../../crates/bevy_voxel_anim/src/render/raster/trace/readback.rs) to CPU mode |

The launcher starts `view soldier_cowboy_pink -a running --graphics ultra` and mirrors both output streams to `target/ultra-fade-<mode>-*.log`. Use `-Paused` for a fixed pose or `-DryRun` to preview the command and path. The older logs without a mode in their filenames used the original Full trace, which attached a `Name` component to grid roots.

**Instrumentation effects.** The initial 15 traced Vulkan launches contained 580 GPU samples with status zero. All 384 paired private opacity values agreed with the CPU log to its four decimal places. One busy sample skipped GPU capture. No failing launch was reported in this set. The [extra buffer usages and copies](../../crates/bevy_voxel_anim/src/render/raster/pass.rs) in Full can change GPU transitions and timing. The mapping is asynchronous and does not gate the next frame. All three builds retain Ultra's normal adaptive capacity feedback. If Baseline fails, try CPU on the same route. If CPU also fails, compare the actor and route with Full before attributing the difference to readbacks.

Match `ultra-fade` lines by `sample` and `view`. The nearest actor within 60 units (or the configured outer distance if greater) can change during travel. Capture on actor, enablement and fade phase changes, otherwise every 250 ms. Compare `expected_alpha`, `partition`, `private_alpha` and the completed report. A pending route can fall back before submission. A hidden actor has no GPU draw. `gpu=busy` skips a readback.

The readback samples the first 8,192 projection records at most and up to 16 strips of 32 tiles of raw MSAA winners, capped at 1,245,192 bytes including the header. `oversized` counts projected bounds spanning over 64 fine tiles. `sampled_wins` counts the actor's winning samples inside those strips before colour composition. Zero sampled wins can miss a small silhouette. The uniform proves the uploaded opacity, not the final blended colour.

**Vulkan control.** Build with `cargo test --locked -p animatrwr --features ultra-fade-trace --lib --no-run`. Run the exact `plugins::viewer::tests::offscreen::colour::raster::raster_fade` test with [Plan 46 supervision](archive/plan_00046_enhanced_outlines.md#6d--regression-checks-and-adoption), 4,866 MiB peak including staging, 0 MiB resize and 2,048 MiB reserve. The first attempt traced an explicitly hidden actor at the same position. Filter by inherited visibility while retaining actors hidden by proximity. In `target/gpu-benchmark/41-trace-b` all six 800 × 600 RGBA hashes matched `46ze/vulkan-ultra-hd-travel-1`. At 30 units the actor was opaque. At 22.5 units the request, private partition and GPU uniform agreed at 0.5 with 885 of 1,923 points projected and 91,461 of 131,072 sampled wins. At 15 units the report counted one hidden actor. Returning to 30 restored the original sampled counts.

**Checks.** The supervised `raster_selection_fade` run in `41-trace-glow` matched all seven hashes from `46ze/vulkan-ultra-hd-fade-1`. The GPU uniform was 0.535503 against 0.5355 expected for the fixture's custom range. Both Vulkan checks recovered. These two-actor controls do not establish the cause of the intermittent full-grid failure. DX12 and the interactive comparison remain untested with the trace.

`cargo fmt --all --check` and `cargo check --locked -p animatrwr` passed, including a second check with `--features bevy/dynamic_linking,ultra-fade-trace`. Strict renderer Clippy passed with `--lib --tests --features ultra-fade-trace`. With that feature, `cargo test --locked --lib` passed 297 renderer tests (137 ignored) and 222 application tests (34 ignored) using the respective package selectors.

**Mode split checks on `ce75158` plus working changes.** For the three feature sets above (each with `bevy/dynamic_linking`), `cargo check --locked -p animatrwr` passed and `cargo tree -i bevy_voxel_anim -e features` confirmed the intended feature graph. Launcher dry runs checked the default and each named mode, model, pause flag, log prefix and invalid mode rejection. Formatting passed. The two focused runs passed five tests with none ignored. The viewer fixture verifies distinct labels on shared assets, unchanged root components and label replacement on two grid re-entries.

```powershell
cargo test --locked -p animatrwr --lib --features ultra-fade-trace-cpu -- fade_trace_labels grid_defers_poses
cargo test --locked -p bevy_voxel_anim --lib --features ultra-fade-trace -- render::raster::trace
```

Strict renderer Clippy passed. Strict application Clippy reported existing catalogue warnings and, with `--no-deps`, existing application and test lints outside the changed lines. No new GPU run during interactive reproduction. The earlier Vulkan controls predate the mode split.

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
