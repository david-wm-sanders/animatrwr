# animatrwr — Near-camera fading in the compute rasteriser

**Status** — [15–30 unit trial](#shared-1530-unit-range) · [Interactive Ultra report](#interactive-review--a3e016f) · Static one-character fade verified on High and Ultra in [Plan 27 · 2.5C](plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829) · Further qualification pending after [Plan 25 · 9.6B.3F](plan_00025_compute_rasterisation.md#96b3f--verify-the-viewer-and-lab-bench) · Baseline `4c76419`

Walk through a character in LAB BENCH without losing the characters behind it or changing the outline style of the grid. Enable `--near-camera-fade` in the viewer. High uses hardware Standard in ordinary builds. Ultra uses compute Standard with `--features compute-rasterisation`. Both keep their own outlines during a supported fade.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| [1](#1--reproduce-and-set-the-reference) | Distinguish clipping, manual opacity and camera proximity | Moving comparison complete · Checkpoint A review |
| [2](#2--classify-visible-draws-per-camera) | Keep fully opaque and hidden draws on the compute path | Implemented · hidden-only test pending |
| [3](#3--compose-one-fading-surface) | Verify a single foreground fade over a live grid | Full-view prototype · Checkpoint B |
| [4](#4--qualify-overlap-and-effects) | Multiple surfaces and manual effects | Pending |
| [5](#5--verify-cost-and-review) | Verification, resource limits and interactive review | Pending · Checkpoint C |

## Baseline at `4c76419`

- The original review command enabled Medium compute rasterisation. Without the proximity flag the camera can cross individual billboards abruptly. The [F8 opacity preview](../../src/plugins/viewer/opacity.rs) is a separate single-view effect. It cannot exercise LAB BENCH proximity.
- The [viewer](../../src/main.rs) installs `VoxelCameraFade` on request. [Raster extraction](../../crates/bevy_voxel_anim/src/render/raster.rs) at that revision excluded the camera whenever the marker is present, even when no actor is close. The [billboard implementation](../../crates/bevy_voxel_anim/src/render/surface.rs) already computes per-view factors. Testing the flag alone cannot prove that compute performed the fade.
- [Plan 18 · 7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) established the distance curve. [Plan 25 · 9.3](plan_00025_compute_rasterisation.md#93-results) proved a single private compute surface in a test adapter. That renderer used one shared opaque winner per sample. Applying alpha after that selection would lose the rear character.

## Plan 27 integration

At `1504829` plus the profile split, [the offscreen fade probe](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) exercised Medium, the historical compacted Classic control, High and Ultra on Vulkan and DX12. Each 800 × 600 view used the paused pink cowboy over a panda. The camera sampled 25, 18.75, 12.5 and 25 units from the bind axis. On both Standard routes the rear actor alone exactly reproduced the hidden frame and the final opaque capture matched the first. Ultra kept the shared opaque surface and charged a separate full-view reservation for a partial actor. The midpoint reported one private actor and no billboard draws. This verifies the pilot, leaving continuous sweeps, bounded scratch, manual effects and intersections for this plan's checkpoints.

### Interactive review · `a3e016f`

The user reported pronounced pop-in and pop-out in Ultra while passing close to a character in LAB BENCH. In the supplied screenshot the foreground partly reveals the character behind it, yet nearby layers look fully opaque. The original fade felt smoother. The screenshot alone cannot establish which actor owns those samples or whether the active route changed. Keep Checkpoint A open.

**What we checked.** The [original test](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) settled at three distances. Comparing saved `mid.rgba` pixels under `target/profile-27/1504829/final-*-fade-*/images/` found 94 differing pixels out of 480,000 between High and Ultra on each API. On Vulkan, Medium, High and Ultra all produced green ink at RGB (16, 188, 19) over (26, 26, 31), consistent with 50% opacity in linear colour. This checks one settled blend. It cannot establish continuity during movement.

**Two mechanisms to separate.** [Projection](../../crates/bevy_voxel_anim/src/shaders/raster/footprint.wesl) rejects a whole square when its centre crosses the near plane. A protruding limb can reach that plane while the bind axis remains farther away. The next surface can then win abruptly. [Presentation](../../crates/bevy_voxel_anim/src/shaders/raster/camera.wesl) applies the same character factor to each winning sample. If a replacement from the same character really becomes fully opaque mid-fade, investigate classification, fallback and duplicate opaque draws before tuning the distance curve.

### How one fade works

The limit applies to characters with **opacity strictly between zero and one** in the same camera. Cropping, occlusion and the number of opaque neighbours do not count towards it. The [camera distance](../../crates/bevy_voxel_anim/src/proximity.rs) runs to a vertical segment fixed to the bind skeleton. This keeps a running arm from driving opacity.

Remove the fading character before selecting opaque winners. Otherwise it can win a sample and discard the panda behind it before we apply opacity. Both routes follow the [independent surface rule](../../crates/bevy_voxel_anim/docs/render-architecture.md).

| Route | How the private surface is produced |
| --- | --- |
| [High](../../crates/bevy_voxel_anim/src/render/indirect/standard.rs) | Present opaque neighbours first. Reuse the multisample attachments for a direct main-only hardware draw of the fading character and filter its own Standard contours. |
| [Ultra](../../crates/bevy_voxel_anim/src/render/raster.rs) | Reserve a second full-view compute pass for the fading character within the 2 GiB budget. Keep the background colour and depth available while computing the character’s own nearest voxels and contours. |

Apply the same factor to the winning surface and its ink once per MSAA sample. A second mid-fade character requires ordering the two surfaces at each sample. Until Stage 4, route that view through ordinary billboards.

```mermaid
flowchart TD
    V[Visible draws per camera] --> C{Proximity opacity}
    C -->|Zero| H[Skip for this view]
    C -->|Fully opaque| O[Shared opaque colour and depth]
    C -->|Partial| N{How many mid-fade actors?}
    N -->|One| P[Private winners and Standard contours]
    N -->|Two or more| X[Fallback for the entire view]
    P --> F[Apply opacity once to surface and ink]
    O --> B[Depth-test and blend per sample]
    F --> B
    B --> R[Resolve MSAA]
```

### 1 — Reproduce and set the reference

- [x] Compare the paused cowboy over the panda with proximity enabled on Medium, compacted Classic, High and Ultra. Record submissions at the endpoints and midpoint. Keep F8 off.
- [x] Replay the same continuous approach, sideways pass and retreat in Medium direct, High and Ultra with `--near-camera-fade` and F8 off. Start with a paused, outstretched character over a contrasting rear actor. Repeat in motion and at normal grid travel speed. Record every frame without settling between positions. Use the live view because F12 uses a separate camera.
- [x] Record camera position, distance to the bind axis, expected opacity, effective route, opaque/private membership, near-plane depth and the predicted foreground winner at the optical axis. Compare the entire frame with matched background-only and opaque controls in linear colour.
- [ ] If further differences suggest incorrect ownership, read back the affected GPU actor and point IDs. CPU centre-ray predictions cannot identify the exact four MSAA winners.
- [x] Compare 12.5–25 with 16–30 units in Ultra. Keep the outer distance below half the 65-unit grid spacing. Preserve one opacity per character.
- [x] Repeat the matched Ultra comparison with proximity disabled to isolate near-plane clipping.
- [x] Adapt the approach from [the existing fade test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/fade.rs) and the [billboard controls](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs). Check entry and exit, side approaches, feet, torso, head and a stationary camera during playback. Include a large model and an outstretched arm. Record whether the near plane clips either before the capsule can hide the character.

#### First moving comparison · `a3e016f` plus the probe

All 36 saved static reference hashes matched `target/profile-27/1504829/captures.csv`. The first Vulkan pilot replayed 122 positions on each profile, including a paused approach and retreat, a sideways crossing and a running approach and retreat. Each used three matching images per position (rear only, ordinary opaque pair, proximity on). The camera moved 80 units/s at 60 Hz over the same vanilla cowboy and panda. At 18.33 units on approach, six cowboy points were behind the near plane and measured opacity was 45.0%. The predicted winner on the optical axis was still point 857. This establishes clipping somewhere on the rig, but does not show that the six points covered a visible pixel.

The linear RGB comparison used `rear + opacity × (opaque − rear)`. No pixel exceeded 0.015 absolute error in any channel across the three pilot sweeps. The tolerance accommodates conversion back from 8-bit sRGB. The one-frame publication delay in the route reports matched the observed changes in foreground membership. Local pilot logs and statistics are under `target/fade-39/a3e016f/baseline-*-vulkan/`.

#### Hand crossing and range comparison

The [moving regression](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) uses the real offscreen LAB BENCH camera with no F8 effect. In addition to the walking path, pause `running` at 0.2 s and aim along −Z through the frontmost point. Move by 0.125 units per frame. Finish with the camera stationary while the pose advances. Compare rear-only, opaque and fading passes at identical camera positions and pose times.

| Frame | Distance to bind axis | Nearest centre depth | Predicted centre point | Current opacity | Trial opacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| 146 | 21.316 | 0.1625 | 1606 | 78.9% | 32.2% |
| 147 | 21.204 | 0.0375 | 1496 | 78.1% | 31.1% |
| 150 | 20.866 | −0.3375 | 1495 | 74.3% | 28.0% |

The first centre crossed the 0.1 near plane. Its replacement at frame 147 lay at depth 0.4049. Both voxels were similarly coloured, so a change of winner alone did not create a large colour jump. At that frame the orange hand filled the viewport, with the rear panda still visible through it. Medium and High also measured 78.1% opacity. The replacement retained the foreground fade.

- The extended runs used 187 camera samples per case. Vulkan covered all three profiles and the earlier Ultra curve. DX12 repeated both Ultra curves. All six cases passed the same 0.015 linear RGB tolerance. Opaque and rear controls matched byte-for-byte between curves. Across APIs, fading differences were at most one 8-bit step per channel. No Ultra report indicated a fallback.
- The earlier curve improves rear visibility near the hand. At 18.75 units it also reduces the stationary torso from 50% to about 10% opacity. This is a substantial change throughout the grid. This comparison used the original 12.5–25 curve as the baseline.
- The standalone [local comparison](../../target/fade-39/a3e016f/review.html) includes the six Vulkan views. Scrub the approach around frames 9–14 and compare the near-plane crossing around 146–150. Local cases `reach-*` and `early-*` contain the baseline and experimental results. The trial executable `32293A38` used a temporary `CameraCapsule::opacity` substitution of 16 and 30 for the two endpoints. No runtime switch ships.

#### Large-rig control and visible pop

The final route adds two passes through the lowest and highest regions of the character. It checks 253 frames per mode and reads each image by its submission index. With the production curve, the cowboy reproduced all 561 original Vulkan images in the shared part of the route. Both foreground models passed the linear RGB check. An aimed crossing yielded the following results on Ultra.

| Model | Frontmost point | Lower body | Upper body |
| --- | ---: | ---: | ---: |
| Pink cowboy | 78.1% | 0% | 3.1% |
| Snowman | 100% | 0% | 95.4% |

These are measured opacities on the first sampled frame after the targeted centre passes the 0.1 near plane. Both models have the same bind axis, but the snowman reaches about 29.6 units forward. The 16–30 trial would still give nearly 100% opacity at that distance. This last value is a prediction from the curve.

**Reproduction.** Open the [local snowman comparison](../../target/fade-39/a3e016f/snowman.html) at frames 9 and 10. The paused character stays fixed while the eye moves from 21 to 19.67 units from the axis. Predicted centre winner 1159 was at depth 0.965, then behind the near plane. Point 3063 took over at depth 6.641. The opaque control at pixel (400, 300) changed from RGB (238, 238, 238) to (69, 69, 180). The actual faded pixel went from (211, 211, 211) to (59, 59, 146). Both Ultra frames had one private surface, two composed members and zero billboards. The background stayed visible. This reproduces a pop without a return to full opacity. The exact subject, pose and camera path in the original screenshot are unknown.

**Profile cross-check.** High reproduced both Ultra centre pixel values. Medium direct produced (210, 210, 210) and (53, 53, 144) at the same two positions. All three Vulkan runs passed the 253-frame blend check. The transition occurs on the older billboard path too. This does not rule out additional issues specific to the original scene.

**Speed also matters.** At the [default grid speed](../../src/plugins/viewer/camera.rs) a straight approach traverses the current band in 156 ms, or 52 ms with Shift. The trial moves the transition earlier, but only extends those times to 175 ms and 58 ms. Increasing travel speed with the wheel shortens both intervals further.

**Repeat the test.** Follow [Plan 27’s supervised offscreen setup](plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829). Build with `cargo test --release --locked -p animatrwr --lib --features compute-rasterisation,static-dxc --no-run`. Use `plugins::viewer::tests::offscreen::colour::raster::sweep::moving_fade` as the exact ignored test. Set `RWR_FADE_MODEL` to `soldier_cowboy_pink` or `soldier_snowman`. Use a fresh `RWR_CAMERA_OUTPUT` for each case. Allow about 1.36 GiB of raw captures per run. Compare the same profile, model and backend separately. These are diagnostic captures, not performance runs.

**Verification.** RTX 5070 Ti, driver 617.42, 800 × 600, 4× MSAA. All 13 supervised runs recovered, with at most 489 MiB sampled board growth above idle. The last four production-curve controls used `D82B52A1` (Ultra cowboy and snowman) and `06B0DD86` (Medium and High snowman). The final callback extraction passed formatting and release Clippy with `--no-deps`. Existing warnings remain outside the new module. Local hashes are in `sweeps.json` and `controls.json` under `target/fade-39/a3e016f/`.

**Panda comparison caveat.** The [paired test](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) doubles the rear panda’s transform scale. Its voxel centres spread apart while the [billboard width](../../crates/bevy_voxel_anim/src/render.rs) stays at 1.5 world units. This can expose gaps and internal contours even in the rear-only image. The [normal LAB BENCH grid](../../src/plugins/viewer/stress_test.rs) uses translation alone. Use a unit-scale panda for future visual comparisons and move it closer if more overlap is needed. Keep the existing captures as blend controls.

#### Shared 15–30 unit range

The user found Ultra improved but Medium still felt slightly smoother. Use the same `smoothstep(15, 30, distance)` for Medium, High and Ultra. The effect remains opt-in through `--near-camera-fade`. At the default grid walking speed the band takes about 188 ms to cross head-on, or 63 ms with Shift. The outer radius leaves five units between adjacent fade regions at the standard 65-unit grid spacing. Long protrusions can still clip before the character disappears.

- [x] Update the shared distance curve, endpoint and midpoint assertions, the moving test and viewer documentation.
- [x] Verify the fade on Medium, High and Ultra, including fully hidden and restored opaque frames. Release test build `24246648` on Vulkan at 800 × 600 with 4× MSAA passed `raster_fade` for all three profiles. At 15 units the image matched the rear-only control. The foreground contributed at 22.5 and returning to 30 reproduced the original opaque image. Medium direct and Ultra also passed `sweep::moving_fade` across 253 positions each with the updated linear RGB reference. All five supervised cases recovered. See `target/fade-39/a3e016f/range15-*`. The earlier HTML viewers retain their original comparison curves.
- [ ] Compare perceived smoothness in the normal viewer and LAB BENCH, using the same model, pose, travel speed and backend.

**Checkpoint A** — Agree on one partially fading actor per view for the pilot. Use explicit whole-view fallback for unsupported combinations. A temporary billboard handoff at both thresholds could change every visible silhouette. Avoid it as the normal transition.

### 2 — Classify visible draws per camera

- [x] Share the [capsule calculation](../../crates/bevy_voxel_anim/src/proximity.rs) with the existing effect request. The smoothstep factor is 0 at 15 world units, 0.5 at 22.5 and 1 at 30. Use the transformed bind axis and camera position. Keep this uniform per character and view. Do not rewrite voxel alpha or shared poses.
- [x] Partition visible draws before opaque binning. Remove hidden actors from colour, outlines, depth and occluders.
- [ ] Verify shared work survives when only one camera hides an actor. A camera with only hidden actors must clear old winners and report intentional skips.
- [ ] Report opaque, partial, hidden and ordinary submissions separately. Require exact membership, current frame and device generation. Keep fallback exclusive and wait for complete pipelines before suppressing normal draws.

### 3 — Compose one fading surface

- [x] Adapt the 9.3 path to resident point and pose pages. Keep the opaque scene and character depth available.
- [ ] Limit the private work to conservative projected bounds with a four-pixel contour margin. Admit the full viewport when the near plane cuts those bounds.
- [x] Resolve the nearest voxel of the fading character at each of four samples. Compute its own internal and exterior contours. Multiply body and ink opacity once, then blend premultiplied linear colour into RGBA16F with reverse-Z testing and depth writes disabled. Keep opaque rear surfaces visible and nearer walls authoritative.
- [x] Check the hidden and restored opaque endpoints against the panda and initial pair on both APIs. Confirm a private submission at the midpoint.
- [ ] Compare full-view and bounded results over clear colour, another actor and a wall. Check exact endpoints, midpoint colour, dense self-overlap, nearly hidden outlines, mixed coverage and two cameras. Verify no stale image or double draw at either threshold. Test the all-hidden case and recovery.

**Checkpoint B** — Review the camera sweep and route reports. Require a native compute fade with a stable opaque background and no billboard submissions in supported cases.

### 4 — Qualify overlap and effects

- [ ] Combine F8 uniform opacity or boots-to-hat coverage with proximity once. Retain the winning point’s posed height for the sweep. At full proximity strength preserve any independent effect.
- [ ] Use [independent storage](archive/plan_00035_surface_storage.md) and [shared ordering](archive/plan_00037_unified_transparency.md) for overlapping fades and transparent meshes. Avoid character-centre sorting for intersections. Two half-opacity actors over a wall should contribute 50%, 25% and 25% in linear colour at full coverage.
- [x] Limit High and Ultra to one mid-fade character per camera pending exact ordering.
- [ ] Exercise the two-fade fallback and recovery. Never silently omit actors or truncate a deep stack. Leave F12 and Photographrwr independent of viewer proximity.

### 5 — Verify cost and review

- [ ] Recheck [3A admission](plan_00025_compute_rasterisation.md#96b3a--calculate-resource-requirements) for concurrent views, private surfaces, replacement peaks, resize and teardown. Fully opaque scenes should avoid private allocations. Verify budget refusal and recovery.
- [ ] Follow the [benchmark skill](../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12. Compare hashes before timing. Measure no nearby actors, one fade, fully hidden, full and partial grids separately. Track extra allocations and camera threshold spikes.
- [ ] Ask for interactive review in single view and LAB BENCH using the command below after integration. Confirm active compute through the report. Repeat with `--graphics high` to compare the hardware path. Keep ordinary builds, exports and benchmark defaults unchanged.

```powershell
cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --graphics ultra --near-camera-fade
```

**Checkpoint C** — Record supported combinations, outstanding fallbacks, measurements and the decision on keeping the option experimental.

## Future work

- [ ] Investigate model-specific fade distances. Compare a stable margin against 16–30 before changing defaults. Base it on representative posed reach, keep a single opacity for the entire character and avoid recomputing a radius from every arm swing. Include a stationary camera, Shift travel, and passing beside an outstretched hand. A radius large enough to cover the snowman may hide small details too early or overlap the next character’s fade in a 65-unit grid. Check for that explicitly before increasing the outer distance beyond 32.5 units.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Scope | [Interactive review](#interactive-review--a3e016f) at `a3e016f` | Awaiting review. A visible near-plane pop was reproduced. No failed blend was found. Trial [15–30](#shared-1530-unit-range) across profiles. Model-specific fade distances are deferred to [future work](#future-work). |
| B · Single fade | | |
| C · Integration | | |
