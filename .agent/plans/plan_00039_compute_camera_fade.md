# animatrwr — Near-camera fading in the compute rasteriser

**Status** — Proposed after [Plan 25 · 9.6B.3F](plan_00025_compute_rasterisation.md#96b3f--verify-the-viewer-and-lab-bench) · Baseline `4c76419`

Walk through a character in LAB BENCH without losing the characters behind it or changing the outline style of the grid. Keep the viewer on Standard compute rasterisation as the nearest character fades. Start behind the existing `compute-rasterisation` feature and `--near-camera-fade` flag. Discuss defaults separately.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| [1](#1--reproduce-and-set-the-reference) | Distinguish clipping, manual opacity and camera proximity | Next · Checkpoint A |
| [2](#2--classify-visible-draws-per-camera) | Keep fully opaque and hidden draws on the compute path | Pending |
| [3](#3--compose-one-fading-surface) | Verify a single foreground fade over a live grid | Pending · Checkpoint B |
| [4](#4--qualify-overlap-and-effects) | Multiple surfaces and manual effects | Pending |
| [5](#5--verify-cost-and-review) | Verification, resource limits and interactive review | Pending · Checkpoint C |

## What the viewer does today

- The original review command enabled Medium compute rasterisation. Without the proximity flag the camera can cross individual billboards abruptly. The [F8 opacity preview](../../src/plugins/viewer/opacity.rs) is a separate single-view effect. It cannot exercise LAB BENCH proximity.
- The [viewer](../../src/main.rs) installs `VoxelCameraFade` on request. [Raster extraction](../../crates/bevy_voxel_anim/src/render/raster.rs) currently excludes the camera whenever the marker is present, even when no actor is close. The [billboard implementation](../../crates/bevy_voxel_anim/src/render/surface.rs) already computes per-view factors. Testing the flag alone cannot prove that compute performed the fade.
- [Plan 18 · 7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) established the distance curve. [Plan 25 · 9.3](plan_00025_compute_rasterisation.md#93-results) proved a single private compute surface in a test adapter. The integrated renderer now has one shared opaque winner per sample. Applying alpha after that selection would lose the rear character.

## Recommended path

Reuse the opaque batch for the background. Give each partially visible character its own nearest surface, including Standard outlines. Reuse [the overlap fixture](../../src/plugins/viewer/tests/offscreen/colour/raster.rs) to verify that the rear character shows through the fading silhouette and its ink. Follow the [renderer’s independent surface rule](../../crates/bevy_voxel_anim/docs/render-architecture.md) before resolving MSAA.

```mermaid
flowchart TD
    V[Visible draws per camera] --> C{Combined opacity}
    C -->|Zero| H[Skip for this view]
    C -->|Fully opaque| O[Shared opaque raster and depth]
    C -->|Partial| P[Private character winners and contours]
    P --> F[Apply opacity once to surface and ink]
    O --> B[Depth-test and blend per sample]
    F --> B
    B --> R[Resolve MSAA]
```

### 1 — Reproduce and set the reference

- [ ] Capture the pink cowboy and a rear actor from the same paused pose, camera and viewport. Compare current compute with the flag off, ordinary Medium with it on and the experimental build with it on. Record actual submissions, camera distance and opacity. Keep F8 off for this comparison.
- [ ] Reuse [the existing fade test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/fade.rs) and the [billboard controls](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity.rs). Check entry and exit, side approaches, feet, torso, head and a stationary camera during playback. Include a large model and an outstretched arm. Record whether the near plane clips either before the capsule can hide the character.

**Checkpoint A** — Agree on one partially fading actor per view for the pilot. Use explicit whole-view fallback for unsupported combinations. A temporary billboard handoff at both thresholds could change every visible silhouette. Avoid it as the normal transition.

### 2 — Classify visible draws per camera

- [ ] Share the [capsule calculation](../../crates/bevy_voxel_anim/src/proximity.rs) with the existing effect request. The smoothstep factor is 0 at 12.5 world units, 0.5 at 18.75 and 1 at 25. Use the transformed bind axis and camera position. Keep this uniform per character and view. Do not rewrite voxel alpha or shared poses.
- [ ] Partition visible draws before opaque binning. Remove hidden actors from colour, outlines, depth and occluders. Preserve shared work needed by another view. A camera with only hidden actors must clear old winners and report intentional skips.
- [ ] Report opaque, partial, hidden and ordinary submissions separately. Require exact membership, current frame and device generation. Keep fallback exclusive and wait for complete pipelines before suppressing normal draws.

### 3 — Compose one fading surface

- [ ] Adapt the 9.3 path to resident point and pose pages. Keep the opaque scene and character depth available. Limit the private work to conservative projected bounds with a four-pixel contour margin. Admit the full viewport when the near plane cuts those bounds.
- [ ] Resolve the nearest voxel of the fading character at each of four samples. Compute its own internal and exterior contours. Multiply body and ink opacity once, then blend premultiplied linear colour into RGBA16F with reverse-Z testing and depth writes disabled. Keep opaque rear surfaces visible and nearer walls authoritative.
- [ ] Compare full-view and bounded results over clear colour, another actor and a wall. Check exact endpoints, midpoint colour, dense self-overlap, nearly hidden outlines, mixed coverage and two cameras. Verify no stale image or double draw at either threshold. Test the all-hidden case and recovery.

**Checkpoint B** — Review the camera sweep and route reports. Require a native compute fade with a stable opaque background and no billboard submissions in supported cases.

### 4 — Qualify overlap and effects

- [ ] Combine F8 uniform opacity or boots-to-hat coverage with proximity once. Retain the winning point’s posed height for the sweep. At full proximity strength preserve any independent effect.
- [ ] Use [independent storage](archive/plan_00035_surface_storage.md) and [shared ordering](archive/plan_00037_unified_transparency.md) for overlapping fades and transparent meshes. Avoid character-centre sorting for intersections. Two half-opacity actors over a wall should contribute 50%, 25% and 25% in linear colour at full coverage.
- [ ] Keep the pilot limit explicit until exact ordering is verified. Never silently omit actors or truncate a deep stack. Leave F12 and Photographrwr independent of viewer proximity.

### 5 — Verify cost and review

- [ ] Recheck [3A admission](plan_00025_compute_rasterisation.md#96b3a--calculate-resource-requirements) for concurrent views, private surfaces, replacement peaks, resize and teardown. Fully opaque scenes should avoid private allocations. Verify budget refusal and recovery.
- [ ] Follow the [benchmark skill](../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12. Compare hashes before timing. Measure no nearby actors, one fade, fully hidden, full and partial grids separately. Track extra allocations and camera threshold spikes.
- [ ] Ask for interactive review in single view and LAB BENCH using the command below after integration. Confirm active compute through the report. Keep ordinary builds, exports and benchmark defaults unchanged.

```powershell
cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --graphics medium --near-camera-fade
```

**Checkpoint C** — Record supported combinations, outstanding fallbacks, measurements and the decision on keeping the option experimental.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Scope | | |
| B · Single fade | | |
| C · Integration | | |
