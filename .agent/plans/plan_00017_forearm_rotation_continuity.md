# animatrwr — Forearm rotation continuity near a half-turn

**Status** — Stage 1 complete · Checkpoint A approved · Stage 2 next

Can we keep the forearm voxels moving smoothly when a stick points almost opposite its bind direction? In vanilla clip 50 the left forearm swings just **6.90°** while the attached points roll **175.74°** in one frame. Find out when that motion is visible and whether we can reduce it while keeping the sleeve aligned with the elbow and hand.

Keep the [shortest-arc playback restored in plan 00016](archive/plan_00016_investigate_bone_rotational_anomalies.md#stage-7--restore-shortest-arc-rotation-in-production) as the production baseline. Prototype locally under `experiments/` and save rebuildable evidence under `target/bone-rotation/`. This plan ends with a recommendation. Any production change needs separate approval.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1 | Reproduce the numerical and visual baseline | Complete · A approved |
| 2 | Compare NLERP and SLERP between authored keys | |
| 3 | Try rotation-minimising transport | |
| 4 | Try a gradual correction near reversal | B · Choose candidates |
| 5 | Verify motion, playback consistency and cost | |
| 6 | Recommend an approach or retain shortest arc | C · Decide together |

## Starting evidence · 15 December 2026

The local audit at `8412483` used `game/vanilla`, `rwr_data` and `glam 0.33.12`. The installed `soldier_animations.xml` had SHA-256 `23F7486195FC4CB532B56BC89E6DBD64BCC3488C02CC79195B024FA7E141E5B5`.

| Measure | Result |
| --- | --- |
| Catalogue | 556 clips · 3,382 authored keys · 267 models · 5 distinct bind skeletons |
| Continuous search between keys | 17 clips came within 1° of reversal on at least one rig |
| 60 Hz scan including terminal checks | 4,765,015 stick samples · zero half-turn fallback hits for either threshold |
| Forearm roll over 90° with swing under 10° in one step | 42 distinct clips · 33 on the cowboy rig, 34 on the chick rig, 25 on both |

These flags identify moments to inspect. A nearly symmetric sleeve may hide even a large roll. A change in the silhouette can also come from occlusion, a shortened stick or the camera angle.

### Two different problems

| Case | Evidence | What it tests |
| --- | --- | --- |
| **Primary** · `soldier_cowboy_pink`, clip 50 (`running, no weapon?`), left forearm 11 | Frames 0018 → 0019 at 60 FPS, 0.28333 → 0.30000 playback seconds. Peak bind angle 176.6069° at 0.28908 s. Roll alone displaced one of 39 bound voxel centres by 4.32 model units. | The shortest rotation axis can change rapidly **before** a fallback runs. The current method, simulated OGRE rule and OGRE rule with the rest axis all gave the same 175.74° roll. |
| **Boundary** · `chick_bananchick`, clip 398, right forearm 13 | Peak bind angle 179.9527° at 1.65378 playback seconds. Dense sampling found OGRE fallback hits between 1.65354 and 1.65402 s. No `glam` hits. | Isolate the effect of the threshold and fallback axis. A 60 FPS preview alone misses this event. |

The [OGRE source notes](archive/plan_00016_investigate_bone_rotational_anomalies.md#future-possibilities) distinguish interpolation between orientations from alignment between directions. RWR's actual soldier rotation rule remains unknown. Treat OGRE as a comparison, with no assumption that it reproduces the game.

**Local evidence** — [Audit notes](../../target/bone-rotation/vanilla-audit-8412483/README.md) · [42 flagged clips](../../target/bone-rotation/vanilla-audit-8412483/flagged.csv) · [Per-stick measurements](../../target/bone-rotation/vanilla-audit-8412483/peaks.tsv) · [Dense samples](../../target/bone-rotation/vanilla-audit-8412483/fine.tsv) · [Frames 17–20 with joint overlay](../../target/bone-rotation/vanilla-audit-8412483/frames-17-20.png) · [Slow preview](../../target/bone-rotation/vanilla-audit-8412483/run50-slow.webp). These ignored files may disappear during cleanup. The preview plays the original 60 Hz samples at 10 FPS.

## Stage 1 — Reproduce the baseline

- [x] Record the revision, dependency versions, installation, input hashes and model-to-rig mapping. Group by ordered bind coordinates and directed stick endpoints. Track actual voxel bindings separately for each model rendered.
- [x] Reuse the [local audit](../../target/bone-rotation/vanilla-audit-8412483/src/main.rs) if present. Otherwise parse the library with `rwr_data` and match [shared playback](../../crates/bevy_voxel_anim/src/animation.rs). Apply clip speed, honour the authored end, include loop interpolation and record seam jumps separately. The baseline had 52 clips with keys past their end. Keep authored key statistics separate from reachable poses.
- [x] Search inside every reachable linear segment. For bind unit vector `r` and interpolated endpoint difference `p + t q`, minimise `dot(r, normalize(p + t q))` over the segment endpoints and interior stationary points. Flag collapsed sticks separately. Around peaks above 179.85°, check every representable `f32` clip time within ±5 ms of playback for fallback activation.
- [x] At 60 Hz measure swing between successive stick directions. Carry the preceding orientation through that swing, then measure the remaining signed twist about the new direction. Record its absolute peak, timing and the largest displacement of a bound voxel centre relative to swing alone. Flag ambiguous opposite successive directions separately.
- [x] Recreate the primary view with [Photographrwr](../skills/photographrwr/SKILL.md). Repeat with `--sticks --joint-markers`. Inspect both at normal speed, in slow motion and around frames 0017–0020. Also render the chick at the peak and immediately either side of the fallback interval.

```powershell
cargo run --release --locked -- --render --package game/vanilla `
    --model soldier_cowboy_pink --animation 50 --sequence --fps 60 `
    --width 512 --height 512 --yaw 32 --pitch 18 --fov 25 `
    --output target/bone-rotation/plan-00017/baseline/run50
```

### Stage 1 results · `3bcb3fb`

The locked release build used Rust 1.97.1, animatrwr 0.4.2, Bevy 0.20.1, both Bevy workspace crates at 0.1.1, `rwr_data` 0.1.0 and `glam` 0.33.12. Photographrwr used Vulkan on an RTX 5070 Ti. The installation was `C:\Program Files (x86)\Steam\steamapps\common\RunningWithRifles`. The animation library hash matched the original audit.

- The [input hashes and binding counts](../../target/bone-rotation/plan-00017/baseline/inputs.tsv) cover all 267 models. The [five rigs](../../target/bone-rotation/plan-00017/baseline/rigs.tsv) group 250 models with the cowboy, 7 with the banana chick, 5 with the dog, 4 with the elf and 1 with the old test chick.
- The original audit reproduced its rig list, [peaks](../../target/bone-rotation/plan-00017/baseline/peaks.tsv), [dense fallback checks](../../target/bone-rotation/plan-00017/baseline/fine.tsv) and 60 Hz fallback log byte for byte. There were 52 clips with keys past the declared end. The largest authored angle was 178.8241°. Interpolation took 17 clips beyond 179°. The minimum stick length was 0.0323 model units. No stick collapsed to zero.
- A [second pass](../../experiments/plan-00017/audit/src/bin/trace.rs) recorded [signed roll, swing, displacement and seams](../../target/bone-rotation/plan-00017/baseline/steps.tsv) separately. All 42 flagged clip IDs remained after separating end-to-start jumps. No successive directions triggered the ambiguous half-turn branch. The largest absolute in-clip step was 179.26° on the banana chick rig, clip 393, stick 13, from 0.08333 to 0.10000 s.

#### Clip 50 · Inspect frames 0018 → 0019

[Normal speed](../../target/bone-rotation/plan-00017/baseline/review-60.webp) · [One-sixth speed](../../target/bone-rotation/plan-00017/baseline/review-10.webp) · [Tracked points in frames 0017–0020](../../target/bone-rotation/plan-00017/baseline/track.png) · [Per-voxel measurements](../../target/bone-rotation/plan-00017/baseline/trace.tsv) · [Render commands](../../target/bone-rotation/plan-00017/baseline/commands.txt)

All 34 clean cowboy frames and 34 joint overlays matched the earlier captures byte for byte. The previews retain the same 34 samples. The tracked comparison uses a separate shared camera with target `0.5,29,0.5` and distance 164. Cyan marks the projected centre of an existing voxel, including when occluded. Yellow marks where it would land with the same elbow translation and swing alone. Distances below are in 3D model units.

| Model | Left forearm voxels | Tracked XML index (zero-based) | Displacement due to roll |
| --- | ---: | ---: | ---: |
| `soldier_cowboy_pink` | 39 | 1700 | 4.319 |
| `soldier_agent_female` | 87 | 1630 | 12.195 |

Both models show **−175.735° of roll around the elbow-to-hand direction for 6.902° of swing** from 0.28333 to 0.30000 s. The stick length changes from 7.035 to 6.798 units. The cowboy's sleeve partly hides the twist. The agent's asymmetric silhouette swings from below the wrist to above it in one step. The left forearm's end-to-start swing and roll are both zero. Neither fallback activates here.

#### Clip 398 · Check the threshold separately

The [three production shots](../../target/bone-rotation/plan-00017/baseline/boundary.png) use playback times 1.65353, 1.6537775 and 1.65403 s. The peak image matched the earlier capture. The chick's right forearm has 23 bound voxels. Its outline changes across the three shots as the direction approaches 179.9527°. The simulated OGRE threshold fired at 2,497 sampled timestamps per chick rig within the dense window. Production `glam` never took that branch. The images show only production playback.

**Checkpoint A · Approved** — Use the agent's visible jump in clip 50 alongside the cowboy measurements. Reserve clip 398 for threshold checks. Keep the source models and animations unchanged.

## Stage 2 — Interpolate rotations between keys

- [ ] Derive a bind-to-pose shortest-arc quaternion for each stick at each authored key. Align quaternion signs for the shorter interpolation path, including the loop seam. Use the same sampled particle positions, pivot and inverse bind transform in every variant.
- [ ] Compare normalised linear interpolation (NLERP) and spherical interpolation (SLERP) at identical times. NLERP is simpler. SLERP gives a constant angular speed within each key interval. Either can inherit abrupt changes already present at keys.
- [ ] Measure angular error between the rotated bind direction and the interpolated stick. Measure the gap at the rigid tip separately from shortening caused by particle interpolation. If the axes diverge, test a second pass that applies the smallest swing needed to align them. Report raw and corrected results separately.

## Stage 3 — Transport the previous orientation

- [ ] Start from the first key's shortest arc. At each step apply the smallest rotation that takes the previous direction onto the next. Keep the pivot anchored to the sampled first endpoint. Log any zero-length or opposite-direction fallback.
- [ ] First measure sequential transport as a reference for low incidental twist. Quantify loop drift after one and ten cycles, reverse playback and differences between direct seeks and sequential samples.
- [ ] If the motion improves, precompute transported orientations at authored keys. Reconstruct each sample from its preceding key and current direction. For a closed direction loop, test distributing residual seam twist over the clip by elapsed clip time. Keep open seams separate. Check whether the correction introduces visible roll elsewhere.

## Stage 4 — Blend in a correction near reversal

- [ ] Keep the current shortest arc outside the suspect range. Inside it, compare against a deterministic orientation from Stage 2 or 3, aligned to the same direction. Blend only the signed twist between them. Unwrap angles across keys to avoid jumps at ±180°.
- [ ] Start with a smooth transition from 160° to 175° from bind. Treat these as experiment settings. Vary one boundary at a time and inspect entry, exit and repeated crossings. Check whether the change shifts a spike to the edge of the range.
- [ ] Separately compare the `glam` fallback, OGRE's generated axis and the existing [rest axis](../../crates/bevy_rwr_assets/src/skeleton.rs) at clip 398 and on a synthetic half-turn. Keep the same threshold when comparing axes. Test threshold changes independently.

**Checkpoint B** — Compare synchronised previews and traces for each method against the same baseline. Shortlist only improvements that retain joint alignment and can reproduce a pose at an arbitrary time. Keep shortest arc if the trade-offs outweigh the visible benefit.

## Stage 5 — Verify the shortlist

- [ ] Recheck the flagged clips, then rescan the full library on all five rigs. Report cleared, persistent and new flags by clip and bone. Inspect peak roll, cumulative absolute roll over the same playback interval, voxel displacement and the complete loop. A smaller single-frame peak can hide the same unwanted twist spread over more frames.
- [ ] Inspect vanilla `walking`, `running`, `salute`, `still` and `celebrating` plus the [approved invisible lasso](archive/plan_00016_investigate_bone_rotational_anomalies.md#reference-case--pink-cowboy) if its original inputs are available. Match camera, full geometry, outlines, rig, sample time and view scale across variants. Include both forearms and control bones outside the affected range.
- [ ] Compare poses at identical timestamps across 30, 60 and 120 FPS, direct seeks, pauses, reverse playback, loops and cross-fades. Check finite matrices, bind identity, pivot placement, stick alignment, animated bounds and agreement between live playback and headless sampling.
- [ ] Run matched [LAB BENCH](../skills/benchmark-lab-bench/SKILL.md) comparisons for finalists. Report median and p95 frame times, preparation cost and any per-rig, per-clip or per-instance storage. Include cache invalidation on asset reload if a variant precomputes rotations.

## Stage 6 — Decide together

- [ ] Record a comparison table covering visible improvements, new defects, alignment error, repeatability, playback cost and implementation complexity. Include a failure example for each rejected approach where available.
- [ ] Recommend retaining shortest arc or propose a separate production change with regression fixtures, rollout criteria and a way to restore the baseline.

**Checkpoint C** — Review the evidence together before changing shared playback. Prefer the simplest method that visibly improves the agreed cases, preserves the accepted lasso motion and remains deterministic for the viewer and Photographrwr.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Reproduction | `3bcb3fb` · 42 flagged clips reproduced, 68 matching cowboy frames and three chick captures | Approved. Compare NLERP and SLERP on both the pink cowboy and female agent in clip 50. |
| B · Candidate comparison | | |
| C · Recommendation | | |
