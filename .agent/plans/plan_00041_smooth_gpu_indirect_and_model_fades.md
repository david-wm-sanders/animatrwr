# animatrwr — Smooth GPU-indirect fading and model-specific distances

**Status** — Stage 4 complete · Checkpoint C approved · Stage 2 deferred by agreement · Follow-up to [Plan 39](archive/plan_00039_compute_camera_fade.md#review-log)

**Handover** — [Stage 4 verification](#stage-4-verification-on-the-merged-viewer) on `8f0ec15` plus the camera warm-up change supports the approved automatic range of 15–30 through 20–40. Explicit ranges take precedence. Keep private shader warm-up for live toggles on Medium and High. GPU-built indirect keeps ordered dithering until [Stage 2](#stage-2--smooth-gpu-built-indirect-fading) resumes.

Can Medium's GPU-built indirect path blend nearby characters smoothly while keeping the rest of the scene on GPU submission? Separately, can large models fade early enough to hide near-plane clipping without making small characters disappear too soon?

Keep the signed-off viewer defaults until each experiment earns adoption. Either improvement can ship independently.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| [1](#stage-1--establish-controls) | Does Ultra pop more than High, and can we separate clipping from blending and grain? | [Grid fix verified](#orbit-near-plane-carryover) · [Controls complete](#stage-1-results) |
| [2](#stage-2--smooth-gpu-built-indirect-fading) | Can a private surface replace exactly one opaque actor? | Code traced · Prototype and Checkpoint A deferred |
| [3](#stage-3--model-specific-fade-distances) | Which stable distance rule helps oversized models? | [Results](#stage-3-results) · Checkpoint B approved |
| [4](#stage-4--verify-interactions) | Is automatic forward reach safe to adopt? | [Verified](#stage-4-verification-on-the-merged-viewer) · Checkpoint C approved |

## Stage 1 — Establish controls

### High versus Ultra near-camera pop

During [Plan 46’s glow review](archive/plan_00046_enhanced_outlines.md#viewer-glow-scaling-trial) at `74d0e41` with the 4–16 px viewer trial, the user reported smooth near-camera fading on High but individual voxels popping in and out on Ultra. The exact pose, route, camera speed and backend are unknown. [Plan 39’s snowman](archive/plan_00039_compute_camera_fade.md#large-rig-control-and-visible-pop) showed a different surface becoming visible at the near plane while opacity remained correct. High and Ultra matched there. The [6D checks](archive/plan_00046_enhanced_outlines.md#6d--regression-checks-and-adoption) verified selected frames against each route’s own controls. A transient difference during movement could still pass.

**User observations** — The defect comes and goes in Ultra LAB BENCH. High has faded correctly in every grid run the user observed, including with glow enabled. Single view generally works on both profiles.

**Three subsequent LAB BENCH screenshots** — The closest two foreground figures appear to be missing upper body parts. In the third image, cyan follows a fragment of the pink selection and a detached square. The [glow seed pass](../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl) reads surface coverage before final colour composition. Check for missing coverage separately from an incorrect fade factor. The screenshots alone do not establish the active route, camera depth or cause.

**Repeat occurrence** — After roughly five normal Ultra launches, the user saw the problem again. Pausing playback and switching fade off and back on in Settings produced no visible change. In two further screenshots one foreground actor looks opaque as voxels pop during camera travel, while background figures show through part of another actor deeper into the approach. The toggle test was not confirmed at both positions. Neither screenshot establishes the distance to the bind axis or which actor owns each sample.

**Selected cowboy reference** — A further screenshot shows the legs with a black contour and cyan halo wrapping across the apparent waist, with open background above. Use that boundary to compare the body samples that seed the glow against the expected pose. The image alone cannot establish whether the torso is in front of the camera.

- [x] Compare the cut with the [CPU skeleton overlay](../../src/plugins/viewer/debug.rs). The user enabled G and reported that the skeleton remained visible as the voxels popped. The screenshot shows green segments extending through the empty area above the surviving pink leg. The black contour and cyan glow follow the remaining voxels. This weakens the whole-character clipping explanation. Joint depths and GPU point coverage remain unmeasured.
- [x] Try resizing the window and entering and leaving fullscreen during a failure. The user reported that neither restored missing voxels or visible fading. A simple projected-size threshold is less likely. The affected points' actual tile spans were not measured, so a bin transition remains unverified.
- [x] The user observed one recovery after leaving and re-entering LAB BENCH without restarting the application. The exact camera path and pose were not matched. Repeated switching as a trigger remains unconfirmed.
- [x] Confirm a second recovery without trace features. The user reported a broken first entry and healthy second entry in `target/ultra-fade-baseline-20261231-070831-180-28556.log` on 31 December 2026 (Vulkan, RTX 5070 Ti, Ultra, pink cowboy running). The log shows 274 models at 07:08:40.536 UTC, exit at 07:09:11.720 and 274 models again at 07:09:12.087. The [route logger](../../src/plugins/viewer/camera.rs) reported compute rasterisation with Standard outlines before the first entry and no subsequent fallback. Baseline records neither actor opacity nor the camera path. PowerShell logging alone still allows reproduction. The effect of diagnostic readbacks remains unknown.
- [ ] Compare two passes through the same actor before switching, then repeat after X → single view → X. The [grid](../../src/plugins/viewer/stress_test.rs) respawns the actors and [pose slots](../../crates/bevy_voxel_anim/src/poses.rs) can be reused. The [camera](../../src/plugins/viewer/camera.rs) keeps its entity but resets its controller and transform. Match by model, grid cell, clip time and camera transform. Compare draw IDs, pose slots, point offsets, opacity and route across entries. Changed IDs alone are expected. Repeat on High and across fresh launches if needed.
- [ ] At a fixed camera position verify the [live toggle](../../src/plugins/viewer/ui/tools/menu/settings.rs) reaches the active camera and its [extracted requests](../../crates/bevy_animated_pointclouds/src/render/surface.rs). Log the foreground model, main and render entity IDs, transformed bind axis, distance, range and opacity. At 22.5 units the [default curve](../../crates/bevy_voxel_anim/src/proximity.rs) predicts 50% with fading enabled and full opacity with it disabled. At or beyond 30 units both settings look identical even if a limb clips. Repeat on the second actor and toggle glow separately.
- [ ] Follow the same draw into Ultra. Match its opaque, private or hidden assignment to the [completed camera report](../../crates/bevy_animated_pointclouds/src/render/raster.rs) by camera, generation and frame. The [viewer log](../../src/plugins/viewer/camera.rs) reports route or issue changes, so a stable route can conceal changes in the partial and hidden counts. Verify actor identity as well as totals. Check for fallback or a duplicate opaque copy. Compare background-only, opaque and faded samples at the same pixel.
- [ ] If the actor takes the expected route, trace a missing torso point and a surviving leg point on the same draw. Compare CPU and GPU posed positions, [projected bounds](../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl), fine tile count, [regional or global bin membership](../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) and raw winners. Ultra routes footprints covering more than 64 fine tiles through larger bins. Check whether the loss follows that boundary before attributing it to fading.
- [ ] Compare a solo Ultra fade with the grid’s [opaque batch plus private pass](../../crates/bevy_animated_pointclouds/src/render/raster.rs). At the first bad frame check whether the actor was still opaque, had moved into the private pass or was on fallback. Verify point counts, offsets and pose slots across that transition. Record [tile capacity and overflow recovery](../../crates/bevy_animated_pointclouds/src/render/raster/capacity.rs) separately for each pass. Treat these as hypotheses until a matched replay distinguishes them.
- [ ] Replay [the moving sweep](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) at identical camera positions on High and Ultra. Start paused with glow off, using the cowboy and snowman over the unit-scale panda. Repeat with animation, glow and normal-speed grid travel. Record frame times to distinguish a missed intermediate view from a different image at the same position.
- [ ] At the first disagreement, compare the camera fade factor, private and opaque membership, effective path and fallback reason. Capture the adjacent opaque, faded and rear-only frames. Check whether linear colour follows the expected opacity even when the winning voxel changes.
- [ ] If only Ultra changes winners early, compare [projected coverage and near-plane rejection](../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl) with High’s hardware coverage. Check large-square regional bins against direct traversal. If winners match but blending differs, inspect [private presentation](../../crates/bevy_animated_pointclouds/src/shaders/raster/camera.wesl) and compare with `7f8d438` before deferred resolves. If both routes clip together, carry the example into [Stage 3](#stage-3--model-specific-fade-distances).

### Orbit near-plane carryover

- [x] Inspect `target/ultra-fade-cpu-20261231-071214-428-28556.log` from 31 December 2026. The user saw clipping across several models and suspected zooming out and back in. The screenshot cannot be matched to a particular frame or visit. Across three Vulkan grid visits, 59 private, 23 hidden and 29 opaque samples agreed with the expected CPU opacity. All 170 grid reports matched the sampled frame and expected draw count with no reported fallback. The other 59 nearest actors had no partition entry, including seven inside the fade band. A nearby actor may be outside the frustum. There are no samples beyond the default 60-unit search radius.
- [x] Check the shared camera in a temporary windowless test on `63b0c00`. Bevy 0.20.1's `pan_orbit_camera/controller/projections.rs` sets perspective near to 5% of absolute anchor depth in PreUpdate. [Grid entry](../../src/plugins/viewer/camera.rs) removes the orbit controller in Update and changes only the far plane. Set `last_anchor_depth = -2000.` on the fixture's orbit camera, press X, advance three PreUpdate/Update pairs, then return to single view and repeat without moving. `cargo test --locked -p animatrwr --lib --features ultra-fade-trace-cpu probe_grid_projection_after_orbit_zoom -- --nocapture` passed. The first entry retained near 100 and the second had near 0.1. A point 50 units straight ahead had clip (z, w) of (100, 50) then (0.1, 50). Only the first fails [Ultra's projection test](../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl). The temporary assertion captured the defect and was removed.
- [x] Confirm the carryover during a reported failure. In `target/ultra-fade-full-20261231-072252-552-28556.log`, the user zoomed far out in single view and entered the grid on Vulkan Ultra at 07:23:01 UTC. The single grid entry recorded near 761.0656, far 7,735 and 45° vertical FOV. Geometry closer than 761 units along the view axis was clipped long before the fade band. There were no close-range grid samples in this launch. Two entries in the preceding `072019-983-28556` log recorded near 0.8544 and 1.2836 with the same far plane and FOV. These were separate visits, not a matched route.
- [x] Reset the grid near plane to Bevy's perspective default (0.1) when switching controllers, preserving single-view zoom and grid far distance. The [windowless regression](../../src/plugins/viewer/tests.rs) starts with an anchor depth of −15,220, checks the incoming near plane exceeds 760 and verifies a point at 22.5 units survives projection on both grid visits. On `63b0c00` plus working changes, `cargo test --locked -p animatrwr --lib --features ultra-fade-trace-cpu -- grid_resets_the_orbit_near_plane_before_rendering viewer_loads_fallback_and_round_trips_the_grid automated_grid_requests_coalesce fade_trace_labels` passed four tests, none ignored. Full and Baseline dynamic-linking checks and formatting passed. Application Clippy completed with existing warnings outside the changed lines.
- [x] Verify the Ultra fix interactively. The user reported the disappearance resolved. In `target/ultra-fade-full-20261231-072642-666-28556.log` the two entries inherited orbit near values of 106.29507 and 842.08984. Both used 0.1 in LAB BENCH, with far 7,735 and 45° vertical FOV. All 26 GPU samples returned status zero. All 14 paired private opacity uniforms matched CPU opacity to the logged four decimal places. The launch exited cleanly.
- [ ] Optional cross-check on High with the same distant orbit. If clipping recurs, also try travelling far away and back entirely within the grid. The [grid wheel](../../src/plugins/viewer/camera/grid.rs) adjusts movement speed.

### Ultra fade trace

- [x] Retire the two trace features, diagnostic camera log, model labels, readbacks and PowerShell launcher after the user verified the projection fix. Preserve ordinary tile feedback, the independent `visibility-probe` feature and `grid_resets_the_orbit_near_plane_before_rendering`. The remaining diagnostic steps above apply only if clipping returns with the correct near plane.

**Historical replay.** Use revision `4fb86b7` for the [launcher](https://github.com/david-wm-sanders/animatrwr/blob/4fb86b73f4b0a65663f20707885a409e19714878/scripts/Trace-UltraFade.ps1), [CPU partition trace](https://github.com/david-wm-sanders/animatrwr/blob/4fb86b73f4b0a65663f20707885a409e19714878/crates/bevy_voxel_anim/src/render/raster/trace.rs) and [GPU readbacks](https://github.com/david-wm-sanders/animatrwr/blob/4fb86b73f4b0a65663f20707885a409e19714878/crates/bevy_voxel_anim/src/render/raster/trace/readback.rs). It includes both incoming and effective near planes. Its parent `63b0c00` has the original behaviour and three modes but predates the near-plane log. Both remain reachable from `main` through `5ab4961`.

At that revision, run `.\scripts\Trace-UltraFade.ps1 -Mode Full` for CPU routing and bounded asynchronous GPU samples, `CPU` for routing alone, or `Baseline` for ordinary console logging. Match by sample and view. The nearest actor can be offscreen. A skipped readback or no sampled winners cannot prove absence. The private uniform measures uploaded opacity before blending.

**Evidence.** The first 15 Vulkan launches yielded 580 successful GPU samples and 384 paired private opacities matching the CPU log to four decimal places. The original Full trace attached a name to grid roots. The three-mode version looked up names by root without changing archetypes. The supervised Vulkan controls matched six travel and seven selection hashes from Plan 46. The reported clipping later occurred in all three modes. The reproducible cause and post-fix checks are [above](#orbit-near-plane-carryover).

### Dithering and reach controls

- [x] Reuse the [39C sweep and 39E comparisons](archive/plan_00039_compute_camera_fade.md#39e-measurement-method). Record revision, backend, effective path, settings, camera, pose, dimensions and hashes. Compare each route with its own opaque and rear-only controls. Keep the rear panda at unit scale.
- [x] Hold the cowboy and camera fixed. Compare quarter, half and three-quarter opacity with Medium direct, CPU-built indirect and GPU-built indirect. Use Low as the ordered-dither control. Separate the visible 4 × 4 coverage pattern from changes in the nearest visible point.
- [x] Reproduce the [snowman crossing](archive/plan_00039_compute_camera_fade.md#large-rig-control-and-visible-pop) on Medium direct. The snowman reaches about 29.6 units forward despite sharing the cowboy’s bind axis. Record the first clipped point, whole-character opacity and visible colour change as the camera passes it.

### Stage 1 results

Based on `5ab4961` with the new controls and tracing removed. Vulkan, RTX 5070 Ti, driver 617.42, 4× MSAA, debug test builds. All five supervised runs recovered. These are image checks only. DX12, manual High versus Ultra replay and timings were outside this comparison.

**Stationary cowboy.** The [fixed-camera test](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery/cost.rs) holds `running` at zero, eye (0.5, 27.5, 23), 192 × 192. Slide a 12-unit smoothstep interval to vary opacity at the same geometry. Compare with each route's own opaque cowboy and rear-only unit panda at Z = −65. BLAKE3 prefixes below identify the three frames in order.

| Vulkan path | 25% / 50% / 75% | Result |
| --- | --- | --- |
| Medium direct | `453a8ad4` / `5f86519e` / `4326de54` | Peak absolute linear RGB error 0.00630, 0.00588, 0.00603 |
| Medium CPU-built indirect | Same full hashes as direct | Same errors, all below 0.015 |
| Medium GPU-built indirect | `a27029ac` / `48c23e60` / `0014a036` | Exact ordered coverage at 4, 8 and 12 of 16 sites |
| Low | `e4109444` / `99589fe9` / `da499cc7` | Same 4 × 4 mask against its own controls |

The 15-position sweep hashes matched both historical runs on all four paths. All 64 individual 800 × 600 resize hashes matched 39E (eight stops each for solo and pair). Compare `stderr.log` under `target/gpu-benchmark/41-levels-vulkan-fade-*` with `target/fade-39/2f8c888/final-vulkan-fade-*` and `target/fade-39/0e9c35f/review-vulkan-fade-*`.

**Snowman.** The [moving viewer test](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) passed the 0.015 linear RGB tolerance at all 253 positions on Medium direct, 800 × 600. The usual 15–30 range, 0.1 near plane and unit panda isolate changes in the front surface. Point IDs are CPU predictions. Pixel colours are GPU readbacks at (400, 300).

| Frames | Observation |
| --- | --- |
| 2 → 3 | First head-on clip at 29 units, one centre behind the plane, 98.73% opacity. The centre pixel stayed nearly white. |
| 9 → 10 | At 21 → 19.67 units, predicted winner 1159 gave way to 3063. Opaque RGB changed from `#eeeeee` to `#4545b4`. Faded RGB changed from `#d5cdcd` to `#b2a7b6` as opacity fell from 35.20% to 23.02%. |
| 146 → 147 | Aiming at the forward tip, point 4190 crossed from depth 0.1625 to 0.0375. Opacity was still 99.80% at 29.61 units. Point 4191 had the same centre colour, `#ba7d47`. The first clipped point need not cause a visible pop. |

**Repeat.** Build each test executable with `cargo test --locked -p PACKAGE --lib --no-run`. Set `RWR_DIR` to the installed game. Use the [supervisor](../skills/benchmark-lab-bench/SKILL.md) with `--backend vulkan --reserve-mib 2048 --deadline 300`, fresh output directories and `-- EXE --ignored --nocapture --test-threads=1 --exact TEST`.

- For `bevy_voxel_anim`, run `render::surface::tests::proximity::recovery::cost::camera_fade_levels` with `--peak-mib 3072 --resize-mib 256` and each of `--case fade-medium`, `fade-indirect`, `fade-gpu` and `fade-low` in turn.
- For `animatrwr`, run `plugins::viewer::tests::offscreen::colour::raster::sweep::moving_fade` with `--case 41-snow-unit --peak-mib 4864 --resize-mib 1024`. Set `RWR_VIEW_PROFILE=medium`, `RWR_FADE_MODEL=soldier_snowman`, `RWR_FADE_UNIT_REAR=1` and a fresh `RWR_CAMERA_OUTPUT`. Omitting the unit override preserves the old enlarged backdrop.

SHA-256 of concatenated raw RGBA frames 000–252 under `target/gpu-benchmark/41-snow-unit/images/` gives a comparison baseline for the new backdrop.

```text
rear    e7d74d5176785e36c0c1620343f79fba5ee460aa4babe35ac878bfcfb9017f32
opaque  5dd74ff7965bebdf01250514dd536f865d1e1be809d74835846bb3d8fc2a1ca4
fade    e8110f8bbcfab49e15c75824379265caf9407c40e5e125dec2c96bf1fc00f6dc
```

**Verification.** Locked library tests for `bevy_voxel_anim` and `animatrwr` passed 294 and 223 respectively, with 138 and 34 ignored by default. All 15 `playback` integration tests passed. The five supervised checks above ran separately. After moving the unit-panda setup into `prepare_pair`, the viewer library suite passed again. `cargo fmt --all --check`, strict renderer Clippy and `git diff --check` passed. Viewer Clippy still reports existing warnings. `python scripts/plans.py check` retained the same 33 existing link findings.

## Stage 2 — Smooth GPU-built indirect fading

Hold the [shared distance curve](../../crates/bevy_voxel_anim/src/proximity.rs) at 15–30 world units. Start with one partial actor on Vulkan. Keep the [DX12 GPU-counted issue](archive/plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) separate. Leave Low on ordered coverage.

- [x] Trace [GPU run collection](../../crates/bevy_animated_pointclouds/src/render/indirect/gpu.rs), [command compaction](../../crates/bevy_animated_pointclouds/src/voxel_commands.wesl) and [surface ownership](../../crates/bevy_animated_pointclouds/src/render/surface/ownership.rs). Identify when the private draw is ready relative to command construction and direct fallback.

**Feasibility.** [Registration](../../crates/bevy_animated_pointclouds/src/render/mod.rs) chooses either surfaces or dithering. Surface ownership freezes after render preparation, before GPU commands are collected at render graph begin. The GPU collector includes every eligible candidate, even those outside the CPU bin. The shader checks a per-camera visibility bit and emits both Classic instances. Filtering the CPU bin alone would let the GPU add a private actor back. The collector replaces the direct phase only on successful dispatch. Both direct fallback and the private pass must honour the same decision.

**Recommendation for review.** Try model reach first. It affects smooth paths too. GPU-built indirect is an opt-in route and the other two Medium paths already agree. If pursuing the prototype, gate private ownership and the dither fallback together per camera. Apply exclusions only to command generation and include changes in cached command invalidation. Account for multiple fully hidden actors even when only one is partial.

- [ ] Prototype a per-view exclusion mask at command compaction. Keep the original visibility data for shared skinning and other cameras. Compare filtering during CPU run collection if the extra binding or upload is costly. Preserve binding runs, tie order and membership accounting.

| Character in this view | Opaque command | Private draw |
| --- | --- | --- |
| Fully visible | Both Classic instances | None |
| Partially visible and ready | Exclude both instances | Reuse posed centres and blend the nearest surface including ink once |
| Fully hidden | Exclude both instances | None |

- [ ] Prewarm the private pipelines. Commit the route for the whole view before excluding actors. On pending pipelines, unsupported overlap or budget failure, retain the [dithered path](../../crates/bevy_animated_pointclouds/src/render/dither.rs) with its original commands. Verify direct fallback separately. A half-opacity actor must never leave an opaque copy behind.
- [ ] Exercise the first fade, a solo actor, empty runs, several binding runs, two views with different distances, a second partial actor, resize and recovery. Confirm unaffected actors still use GPU-built commands. Compare resolved linear colour against the smooth reference and time the no-fade path separately.

**Checkpoint A** — Review grain, first-frame continuity, CPU uploads, GPU time and extra memory. Choose smooth blending, retain dithering or revise the prototype.

## Stage 3 — Model-specific fade distances

Start on Medium direct so this study can proceed independently of Stage 2. Keep one opacity per actor per view, including outlines. Measure distance to the transformed bind axis. Avoid a changing radius that makes a stationary character pulse as its arms swing.

| Candidate | Benefit | Risk |
| --- | --- | --- |
| Shared 15–30 range | Existing controls and predictable grid spacing | Long protrusions can cross the near plane while still visible |
| Fixed model override | Simple control for the snowman | Requires maintenance across packages and variants |
| Cached reach margin | Can cover unfamiliar models automatically | A rare pose or long weapon may dominate the range |

- [x] Compare bind geometry with representative posed reach. Try shifting both thresholds outward by a fixed margin that preserves the transition width. Compare against a wider band. Define how scale, missing data and explicit [viewer settings](archive/plan_00040_viewer_settings.md) affect the result. Keep any package lookup in the application.
- [x] Test the cowboy, snowman, unit-scale panda, a small rig and an outstretched hand. Record stationary playback, head-on and sideways travel, retreat, Shift and wheel-adjusted speed. Compare opacity at clipping, visible pops, time in the band and premature disappearance.
- [x] Test adjacent characters 65 units apart. Equal outer radii above 32.5 units can overlap. For mixed models check the sum of their radii. Compare a cap with the existing multiple-fade fallback and record when High or Ultra changes path.

**Checkpoint B** — Review matched clips and decide whether to keep the shared range, allow exceptions or derive a stable margin. Agree on override precedence before changing settings or public APIs.

### Stage 3 results

**Checkpoint B finding.** The **20–32.5** range greatly reduces the snowman's observed head-on pop without crossing the grid's existing outer limit. It still leaves some near-plane clipping, especially at the nose. A 20–35 shift was smoother but can make two adjacent snowmen fade together. Keep 15–30 for ordinary models.

Open the [local comparison](../../target/gpu-benchmark/41-review/index.html) with the neighbouring WebP files in place. Start on snowman head-on steps **9 → 10**. Try stationary camera steps 14 → 15, then Shift and sideways travel. The crops in the original report came from other scenes. These tests isolate the fade on Medium direct with an unscaled rear actor. The reviewer shows one-third-size previews and the full-resolution centre colour.

#### Which models need help?

Distances below are in model units. Forward reach uses the furthest +Z centre from the bind axis. Radius measures the largest distance to its finite segment, including the ends. Sample 60 equally spaced clip times, excluding the endpoint. For the crossing, aim down −Z at the foremost point of the stated pose, within four units of joint 6 for the hand case. Report the opacity given by the default curve on the first step past that point. The pose at the crossing can fall between the 60 samples.

| Unit-scale actor and pose | Bind forward / radius | Sampled max forward / radius | Targeted clip opacity |
| --- | ---: | ---: | ---: |
| Pink cowboy, running 0.2 s | 4.5 / 24.5 | 20.7 / 27.4 | 37.2% |
| Snowman, running 0.2 s | 22.5 / 22.6 | 32.4 / 32.4 | 99.8% |
| Panda, running 0.2 s | 5.5 / 24.5 | 20.7 / 27.5 | 37.2% |
| Yellow chick, chicken idle 0.2 s | 4.8 / 13.4 | 4.9 / 13.4 | 0% |
| Cowboy, melee, quick knife 0.246642 s | 4.5 / 24.5 | 25.4 / 25.5 | 78.8% |

An XML screen of vanilla models with particle and voxel coordinates excluded `soldier_invisible`. Of 274 remaining files, 263 had a bind radius over 15, mostly because of spread arms. Only the snowman projected more than 15 units forward. The next largest forward reach was 8.5. A cached forward margin of `clamp(bind_forward - 15, 0, 5)` would select the same model here. This is a retrospective fit to one package. It misses the knife thrust and assumes consistent model axes. Avoid using animated reach as a per-frame threshold, which could change opacity with a stationary camera.

#### Snowman comparison

The foreground changed from white to blue at 21 → 19.67 units. The original centre pixels matched Stage 1. The tip column measures a different crossing at 29.61 units. To measure the head-on change, sample every seventh pixel of the 800 × 600 readback. Count a large change if any RGB byte differs by at least 32. The last column uses the largest frame-to-frame mean of the maximum absolute RGB byte change per sampled pixel over the entire head-on pass. It includes normal motion, changing coverage and background movement.

| Hidden → opaque | Opacity at tip | Opacity at 22.5 | Large changes at steps 9 → 10 | Peak mean change, head-on |
| --- | ---: | ---: | ---: | ---: |
| 15–30 shared | 99.8% | 50.0% | 68.5% | 83.3 |
| 17.5–32.5 capped shift | 90.3% | 25.9% | 70.7% | 52.1 |
| **20–32.5 bounded** | **86.4%** | **10.4%** | **1.4%** | **41.7** |
| 20–35 shift | 70.6% | 7.4% | 1.1% | 35.6 |
| 15–40 wider | 62.5% | 21.6% | 64.2% | 51.4 |
| 25–40 shift | 22.5% | 0% | 0.7% | 33.3 |
| 30–45 shift | 0% | 0% | 0.7% | 29.5 |
| 22.5–32.5 narrow | 79.8% | 0% | 0.7% | 44.8 |
| 25–32.5 steep | 66.9% | 0% | 0.7% | 55.7 |

The bounded option changed the centre from `#c6bab8` to `#c5b8b7`. Its largest head-on change moved earlier to steps 7 → 8, where the predicted centre winner stayed the same. At a fixed 22.5 units, the peak mean change during playback dropped from 138.3 to 59.0. Sideways at Z offset 18 it dropped from 41.9 to 24.3, with the actor fully hidden for 13 of 69 positions instead of zero. The larger 25–40 shift hid even the ordinary controls throughout stationary playback and for 27 sideways positions. Across all 26 comparisons, the centre pixel matched at every mirrored head-on approach and retreat position.

Camera travel used deterministic 60 Hz steps with the [grid speed formula](../../src/plugins/viewer/camera/grid.rs). Time in band is width divided by speed on a straight approach. These are simulated camera inputs, independent of GPU frame times.

| Travel | Speed, units/s | Time in band, shared → bounded | Largest opacity step, shared → bounded |
| --- | ---: | ---: | ---: |
| Walk | 80 | 188 → 156 ms | 13.3 → 15.9 percentage points |
| Shift | 240 | 63 → 52 ms | 37.5 → 42.6 percentage points |
| Ten positive wheel steps | 130.3 | 115 → 96 ms | 21.4 → 25.8 percentage points |

#### Adjacent actors and precedence

At 65 units between parallel axes, outer radii of 32.5 each just touch at full opacity. With one ordinary neighbour at 30, a 35-unit exception also just touches. Two 35-unit exceptions overlap by five units along the line between them. Require both actors to survive view culling and both to be partially faded before attributing a fallback to overlap.

- Place snowman and cowboy at X ±32.5, facing +Z. With a 45° vertical field of view most close samples culled one actor. At Z offset 26 both were admitted at 41.62 units and 30–45 triggered fallback. At 115° both stayed visible at more positions. The 20–35 pair switched at Z offset 12 (34.64 units each), 25–40 at 21 (38.69 each). The 17.5–32.5 control never switched. Retreat to Z offset 35 restored both paths.
- [High](../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) lost Standard and reported two compute draws with zero compacted draws. [Ultra](../../crates/bevy_animated_pointclouds/src/render/raster.rs) reported `Subject` and `ComputeDirect`. The same 11 of 84 observations switched on each profile, including the wide-angle stress case. These are sampled positions, not a gameplay rate.
- In a separate mixed control, offset the eye +4 in X and +5 in Z. The snowman was 36.84 units away and the cowboy 28.94. At 115° the bounded snowman needed no fade and the cowboy alone faded natively. Simulating a longer snowman range with manual opacity changed High's path when both actors faded. Ultra rejects manual opacity at camera admission (`Camera`) even with one partial actor. This workaround cannot establish native mixed-range parity. Confirm any adopted per-actor rule without manual opacity in Stage 4.

**Approved precedence.** Disabled proximity wins. Explicit camera ranges and live previews override model defaults, including an explicit 15–30. Reset restores inheritance. The [settings loader](../../src/plugins/viewer/settings.rs) records whether the user pinned `camera.fade_range`. Missing bind joints and non-unit scale retain the shared range. Do not infer a distance from the current animation.

#### Reproduction and limits

Vulkan RTX 5070 Ti, driver 617.42, 4× MSAA, revision `5ab4961` plus Stage 1 changes and temporary local fixture. All six supervised debug runs recovered. Sampled board growth above idle ranged from 221 to 490 MiB. No timings, DX12 tests or interactive viewer checks were performed in Stage 3.

1. Local fixture `experiments/plan41/reach.rs` (SHA-256 prefix `7039ce16ec97`) ran inside the [sweep test module](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) using a temporary `include!` from the workspace root. The include was removed after testing. Build with `cargo test --locked -p animatrwr --lib --no-run` and follow the [Stage 1 supervisor recipe](#stage-1-results) with 4,864 MiB peak, 1,024 MiB resize and 2,048 MiB reserve.
2. Set `RWR_VIEW_PROFILE` to `medium`, `high` or `ultra`. Use case `41-reach-PROFILE`, output under `target/gpu-benchmark/CASE/guard` and `RWR_CAMERA_OUTPUT` under `CASE/images`. Replace the final test name with `model_distance_study` for Medium or `model_overlap_study` for High and Ultra. Repeat with suffix `-bound` and `RWR_NARROW=1`. The first three runs preceded addition of the bounded variants.
3. Medium recorded 7,046 readbacks across 26 variants. Each used 271 positions, including 55 walk, 19 Shift, 35 wheel, 69 sideways, 31 stationary, 25 targeted and 37 matched head-on. Time in the clips was set directly. The rear actor was a unit panda at Z −65, or a unit cowboy for the panda. The foreground was the only actor in range. Retain the 15–30 baseline and wide diagnostic ranges separately from [viewer validation](../../src/plugins/viewer/settings.rs), which limits the outer distance to 32.5.
4. Rebuild the local viewer with `python -B experiments/plan41/review.py` and FFmpeg. The combined SHA-256 of sorted preview RGBA files in the baseline directory followed by the bounded directory is `ee96a59ae9203a2e4af7ffdc26bd524c456efa1024c7ef812b322b0751486858`. These local scripts and previews are ignored. Preserve the smallest regression for the selected rule at adoption.

## Stage 4 — Verify interactions

**Automatic rule.** Cache the furthest local +Z voxel centre relative to the bind axis using [existing per-bone bounds](../../crates/bevy_voxel_anim/src/cache.rs). The [capsule](../../crates/bevy_voxel_anim/src/proximity.rs) stores the resulting range. A forward reach of 16 gives 16–32, 18 gives 18–36 and anything at or above 20 gives 20–40. The rule ignores lateral and backward extensions. It assumes +Z is forward. It costs no extra point traversal and both smooth and dithered views use the same rule.

```text
margin = clamp(forward_reach - 15, 0, 5)
hidden = 15 + margin
opaque = 30 + 2 * margin
```

- [x] Trial the automatic range per actor. Check inherited versus explicitly saved 15–30, custom ranges, preview, Apply, Cancel and Reset. Retain the 32.5-unit limit for explicit viewer settings.
- [x] Verify native mixed-model routing on High and Ultra without substituting manual opacity.
- [x] Try doubling the outer margin for up to 20–40. Verify warm motion, the two-partial fallback and recovery on Vulkan.
- [x] Cross automatic reach with the original controls. Cover single view, interactive LAB BENCH, two cameras, manual fades and disabled proximity. Check that F12, Photographrwr and timed benchmarks remain independent.
- [x] Follow the [supervised comparison workflow](../skills/benchmark-lab-bench/SKILL.md). Compare approved hashes first and capture changed frames for review. Report first-entry and steady-state costs, allocation peaks and recovery for supported routes on each backend.
- [x] Record decisions and remaining limitations. Update the [render architecture](../../crates/bevy_voxel_anim/docs/render-architecture.md), settings guidance and regression tests for adopted changes.

**Checkpoint C** — Review visual results and cost before promoting automatic reach. Keep overlapping surface composition and transparent mesh ordering separate unless the evidence makes them necessary.

### Automatic reach trial

The first trial added the same margin to both distances and capped the outer distance at 32.5. The user requested a wider transition after reviewing the snowman.

On `5ab4961` plus the working changes, `cargo test --locked -p bevy_voxel_anim -p animatrwr --lib --bins` passed 296 renderer, 224 viewer and 44 CLI tests, with 178 ignored by default. Coverage includes intermediate forward margins, caps, translation of the bind axis, rotation, non-unit scale, missing joints, dithered camera overrides, saved 15–30 versus inheritance and Reset/Cancel/Apply. Formatting and strict renderer Clippy passed. Viewer Clippy retained its previous warnings.

Use the [Stage 1 supervisor recipe](#stage-1-results) and [viewer sweep tests](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs). Set `RWR_VIEW_PROFILE` to the profile below. Local outputs are under `target/gpu-benchmark/41-auto-PROFILE-CASE-vulkan/`. All final runs recovered. Sampled board growth was 221–477 MiB over idle on the same RTX 5070 Ti. These are untimed Vulkan checks.

| Test and case | Result |
| --- | --- |
| `moving_fade` · `moving` | With `RWR_FADE_MODEL=soldier_snowman` and `RWR_FADE_UNIT_REAR=1`, all 253 positions passed against each route's opaque and rear-only controls at 20–32.5. SHA-256 prefixes of the concatenated fade frames were `56649ef5603f` on Medium, `4cb9fb354ef4` on High and `8b3932f19cd0` on Ultra. Centre colours at steps 9 → 10 matched the bounded Stage 3 trial on all three. |
| `moving_fade` · `fixed` | Add `RWR_FADE_SHARED=1` on Medium. All three SHA-256 hashes matched Stage 1 exactly. An explicit 15–30 restores the old behaviour. |
| `mixed_model_fade` · `mixed-warm` | High and Ultra kept their native paths after warm-up. Snowman and panda stood 65 units apart at 115° vertical field of view. Only the snowman faded at 31.15 units. With the explicit default neither did. Both actors faded individually at closer positions. |

Two preliminary High checks recovered after assertion failures. The first saw indirect arguments pending. The second saw both draws opaque on the first partial stop even after the opaque path was ready. The final mixed fixture requires a known partial draw before comparing stable positions. It does **not** qualify cold-start continuity. Check startup and enabling fading from Settings separately. DX12 and release timings remain outstanding.

### Wider automatic range

At the user's request, trial 20–40 at forward reach 20 or greater. With a camera travelling directly towards the axis at 80 units/s the transition lasts 250 ms instead of 156 ms. At the nose crossing (frame 147, distance 29.61) the expected opacity drops from 86.4% to 47.1%. The near plane still clips geometry. The wider transition makes it less prominent.

On `5ab4961` plus working changes, rerun the commands and environment from the [first trial](#automatic-reach-trial) with case suffix `-40` before `-vulkan`, except Medium moving which uses `-40b`. The locked suites passed 564 tests with 178 ignored by default. Formatting and strict renderer Clippy passed. Viewer Clippy reported existing warnings.

- Medium, High and Ultra passed 253 moving samples each against the expected linear blend. Opaque and rear-only hashes matched the first trial on each profile. Fade SHA-256 prefixes in the same order were `0568e8c36018`, `b270ee69f4db` and `d68a48242c5c`. Compare the Ultra sweeps locally in `target/gpu-benchmark/41-review-40/index.html`.
- With 65 units between axes, X +6 and Z +10 put both actors inside their transitions. High and Ultra each reported two compute-direct draws. Both resumed their native path at the midpoint. This is a route check, not a proof of pixel ordering. The five final supervised runs recovered, with sampled growth of 222–581 MiB over board idle.
- **Cold start remains open.** The preliminary Medium run (`moving-40`) recovered after failing the blend check. Enabling fading at distance 33 produced an opaque first pixel for the first two samples. The old range started fully opaque there. For the steady-state comparison the fixture now starts at 45 for 20 updates before replaying the original route. This changes test setup only. Investigate readiness on Medium alongside the earlier High observation before claiming first-entry continuity.

### Stage 4 verification on the merged viewer

**Baseline** — `8f0ec15`, RTX 5070 Ti, static DXC release tests. Use the [Stage 1 supervisor](#stage-1-results) with each process in a fresh directory under `target/gpu-benchmark/41-stage4-8f0ec15/`. Separate image captures from serial timing. Use the approved [Plan 47 results](archive/plan_00047_multiple_fading_characters.md#6d--adoption-benchmarks) for the ten-actor comparison.

- [x] Repeat [camera recovery](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery.rs) on Low, Medium direct, Medium CPU indirect, High and Ultra on both APIs and GPU indirect on Vulkan. All 11 BLAKE3 sweep hashes matched the corresponding [39C controls](archive/plan_00039_compute_camera_fade.md) under `target/fade-39/2f8c888/final-*`. Two-view, overlap, hidden and restored cases passed. Medium direct also checked uniform and height effects with proximity. Peak linear error across smooth routes was 0.00734. DX12 GPU-counted submission remains deferred.
- [x] Repeat the same routes with [camera_fade_cost](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery/cost.rs), setting `RWR_FADE_SWEEP_HASH` from each approved control. These are the original cowboy checks before the viewer warm-up change. All 22 recovery and cost processes recovered. Peak sampled board use grew by at most 694 MiB.

The paired 800 × 600 control below reports the median first update entering the band at 29.5 units (eight entries), then median and p95 at 22.5 (200 updates), in ms. The shaders are already warm. These are wall times for a complete update, including CPU work. At the midpoint the two dithered routes needed 16 bytes of fade data for the pair. The smooth routes used 15.36 MB for the private owner and depth attachments, excluding common targets and raster scratch.

| Route | Vulkan entry / median / p95 | DX12 entry / median / p95 |
| --- | --- | --- |
| Low | 1.43 / 1.49 / 1.89 | 1.74 / 1.69 / 3.04 |
| Medium direct | 1.73 / 1.45 / 1.82 | 1.64 / 1.59 / 2.18 |
| Medium CPU indirect | 1.79 / 1.52 / 1.93 | 1.86 / 1.71 / 2.19 |
| Medium GPU indirect | 1.46 / 1.47 / 1.94 | Deferred |
| High | 2.63 / 2.49 / 3.05 | 2.98 / 3.02 / 3.63 |
| Ultra | 2.52 / 2.44 / 2.94 | 2.76 / 2.77 / 3.52 |

#### Enabling fade inside the band

Run [`sweep::entry::forward_reach`](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep/entry.rs) with the viewer sweep environment above, `RWR_CAMERA_HDR=1` and each of `medium`, `high` and `ultra`. Use one process per case. The viewer loads single view, enters LAB BENCH and holds the snowman and panda still at 0.2 s in `running`. Compare 12 consecutive submissions at 33 units after 20 setup updates. Tag screenshots on submission so readback latency cannot reorder them.

- [x] With fade enabled on approach from 45 units (`approach-pixels`), the first image already matched the settled result on both APIs. Enabling it while stationary (`toggle-pixels`) produced **8 opaque frames on Medium and 5 on High on Vulkan**, and **10 and 6 on DX12**. Each matched the disabled control exactly. Ultra had no delay.
- [x] Queue the Medium and High private shaders when the interactive camera is ready, even with fading disabled. The [prewarm marker](../../crates/bevy_voxel_anim/src/components.rs) requests no actor surfaces. The 24 repeats in `warm/` matched their settled images from `entry/` on every frame. Automatic predicts 71.825% opacity. Explicit 15–30 (`fixed-pixels`) matched disabled (`off-pixels`) and differed from automatic. All three Vulkan profiles matched their previous first sweep image. At this stop, High and Ultra each differed from Vulkan by one level in 866 DX12 colour channels. Medium matched exactly.

This verifies the first partial frame after the scene is ready. Compilation remains asynchronous. It cannot guarantee that a cold process opening directly inside the band has compiled every shader, or that the first simultaneous fade has no delay.

#### Automatic range cost

Run the same fixture without screenshots. Use `off-outer`, `fixed-outer`, `toggle-outer`, `approach-outer`, `fixed-inner` and `toggle-inner` in that order, then reverse the cases and backend order. The 72 supervised processes in `ab/` and `ba/` all recovered. The maximum sampled board increase was 603 MiB.

At **33 units**, fixed 15–30 draws an opaque snowman and automatic 20–40 blends one surface. Entry is the range of the two first update times when enabling automatic. After 30 updates, average the two runs’ medians and p95s over 121 complete viewer updates per run. Times are CPU wall times in ms for the offscreen viewer. Memory is the largest increase in live wgpu allocations over the same process before enabling fade, sampled on entry and during warm-up.

| API and profile | Auto entry | Fixed median / p95 | Auto median / p95 | Added at peak |
| --- | --- | --- | --- | --- |
| Vulkan Medium | 3.88–4.18 | 2.47 / 3.26 | 2.53 / 3.19 | 15.6 MiB |
| Vulkan High | 5.45–5.60 | 3.50 / 4.37 | 3.89 / 4.50 | 15.6 MiB |
| Vulkan Ultra | 5.32–5.78 | 3.16 / 3.90 | 3.62 / 4.43 | 16.7 MiB |
| DX12 Medium | 8.51–8.73 | 2.88 / 3.80 | 2.75 / 3.54 | 19.4 MiB |
| DX12 High | 6.08–6.44 | 3.86 / 4.76 | 4.41 / 5.37 | 16.3 MiB |
| DX12 Ultra | 5.57–6.18 | 3.50 / 4.32 | 3.83 / 4.58 | 20.1 MiB |

At **25 units** both policies blend. Median differences changed sign across routes (−0.59 to +0.16 ms). Two repeats cannot establish a small policy cost. Medium on DX12 also took 8.22–8.43 ms to enter with the explicit range at 25, and 8.39–8.75 ms on approach at 33. Investigate first use of the private surface if the delay becomes visible. These measurements do not isolate a driver or allocation cause.

#### Motion, overlap and isolation

- [x] Repeat `moving_fade` with the unit-scale panda on both APIs. All 1,518 positions passed the 0.015 linear RGB tolerance. All rear-only and opaque controls, every Vulkan fade and DX12 Medium matched the previous Vulkan hashes. DX12 High (`753ac4f30c4e`) and Ultra (`1f76e965bc5e`) each differed in 91 of 253 fade frames. The largest difference was one 8-bit level across the whole sweep.
- [x] Repeat `sweep::oit_pair_fade` with `--case sweep` on High and Ultra on both APIs. At X +6 the snowman and panda both faded automatically, only the panda faded with explicit 15–30, and neither faded when disabled. The native routes recovered after crossing.
- [x] Verify viewer-only settings, explicit defaults, Reset, Apply and Cancel. The [capture test](../../src/plugins/photographrwr/capture.rs) also excludes the warm-up marker from F12 and export cameras. The [CLI tests](../../src/cli/tests.rs) reject viewer fade switches for render and benchmark commands. Timed cameras skip prewarming. This used automated tests and the earlier visual review. No new interactive session or export batch was required for those checks.

The supervisor accepted 152 processes including before-change controls. The first DX12 High motion attempt reached the final boundary but telemetry stalled. Exclude it despite the clean child exit and memory recovery. The repeat in `motion-retry/` passed with the original limits after compilation finished. The largest accepted board increase was 703 MiB over idle.

`cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and strict renderer Clippy passed. `cargo test --workspace --locked` passed 723 tests with 203 ignored by default. The GPU runs above were separate. Both strict repository Clippy commands still report existing `rwr_catalog` lints in `discovery/roots.rs`, `lib.rs` or `discovery/steam.rs`. Viewer Clippy has existing warnings outside the changes.

**Regression check** — In interactive LAB BENCH with the snowman, hold the camera where automatic fade is partial but 15–30 is opaque. Toggle fading off and on in F10, then try a fixed range and reset. Check Medium and High for an opaque flash.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · GPU-built indirect | [Stage 1 controls](#stage-1-results) and code trace | User deferred Stage 2. Keep ordered coverage for now. |
| B · Distance policy | [Stage 3 results](#stage-3-results) · Six Vulkan runs on `5ab4961` plus local controls | Approved 31 December 2026. The user then chose automatic forward reach across packages to produce the same vanilla result without a model-name check. |
| C · Adoption | [Stage 4 verification](#stage-4-verification-on-the-merged-viewer) · Vulkan and DX12 | Approved 1 January 2027. Retain automatic forward reach, explicit range precedence and shader warm-up. Smooth GPU-built indirect fading remains deferred. |
