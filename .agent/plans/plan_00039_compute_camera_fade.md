# animatrwr — Near-camera fading in the compute rasteriser

**Status** — One mid-fade character per camera verified on High and Ultra in [Plan 27 · 2.5C](plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829) · Further qualification pending after [Plan 25 · 9.6B.3F](plan_00025_compute_rasterisation.md#96b3f--verify-the-viewer-and-lab-bench) · Baseline `4c76419`

Walk through a character in LAB BENCH without losing the characters behind it or changing the outline style of the grid. Enable `--near-camera-fade` in the viewer. High uses hardware Standard in ordinary builds. Ultra uses compute Standard with `--features compute-rasterisation`. Both keep their own outlines during a supported fade.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| [1](#1--reproduce-and-set-the-reference) | Distinguish clipping, manual opacity and camera proximity | Partial evidence · Checkpoint A |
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
- [ ] Repeat the matched Ultra comparison with proximity disabled to isolate near-plane clipping.
- [ ] Reuse [the existing fade test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/fade.rs) and the [billboard controls](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs). Check entry and exit, side approaches, feet, torso, head and a stationary camera during playback. Include a large model and an outstretched arm. Record whether the near plane clips either before the capsule can hide the character.

**Checkpoint A** — Agree on one partially fading actor per view for the pilot. Use explicit whole-view fallback for unsupported combinations. A temporary billboard handoff at both thresholds could change every visible silhouette. Avoid it as the normal transition.

### 2 — Classify visible draws per camera

- [x] Share the [capsule calculation](../../crates/bevy_voxel_anim/src/proximity.rs) with the existing effect request. The smoothstep factor is 0 at 12.5 world units, 0.5 at 18.75 and 1 at 25. Use the transformed bind axis and camera position. Keep this uniform per character and view. Do not rewrite voxel alpha or shared poses.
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

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Scope | | |
| B · Single fade | | |
| C · Integration | | |
