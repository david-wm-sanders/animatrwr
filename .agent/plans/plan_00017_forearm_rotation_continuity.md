# animatrwr — Forearm rotation continuity near a half-turn

**Status** — Checkpoint A approved · Stage 3 complete · Stage 4 next

Can we keep the forearm voxels moving smoothly when a stick points almost opposite its bind direction? In vanilla clip 50 the left forearm swings just **6.90°** while the attached points roll **175.74°** in one frame. Find out when that motion is visible and whether we can reduce it while keeping the sleeve aligned with the elbow and hand.

Keep the [shortest-arc playback restored in plan 00016](archive/plan_00016_investigate_bone_rotational_anomalies.md#stage-7--restore-shortest-arc-rotation-in-production) as the production baseline. Prototype locally under `experiments/` and save rebuildable evidence under `target/bone-rotation/`. This plan ends with a recommendation. Any production change needs separate approval.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1 | Reproduce the numerical and visual baseline | Complete · A approved |
| 2 | Compare NLERP and SLERP between authored keys | Complete · Both models |
| 3 | Try rotation-minimising transport | Complete · Both models |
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

- [x] Derive a bind-to-pose shortest-arc quaternion for each stick at each authored key. Align quaternion signs for the shorter interpolation path, including the loop seam. Use the same sampled particle positions, pivot and inverse bind transform in every variant.
- [x] Compare normalised linear interpolation (NLERP) and spherical interpolation (SLERP) at identical times. NLERP is simpler. SLERP gives a constant angular speed within each key interval. Either can inherit abrupt changes already present at keys.
- [x] Measure angular error between the rotated bind direction and the interpolated stick. Measure the gap at the rigid tip separately from shortening caused by particle interpolation. If the axes diverge, test a second pass that applies the smallest swing needed to align them. Report raw and corrected results separately.

### Stage 2 results · Isolated build based on `ef70cbc`

[Five-way comparison at 60 FPS](../../target/bone-rotation/plan-00017/stage2/compare-60.webp) · [One-sixth speed](../../target/bone-rotation/plan-00017/stage2/compare-10.webp) · [Agent frames 0018–0019](../../target/bone-rotation/plan-00017/stage2/agent-18-19.png) · Corrected SLERP on the [cowboy](../../target/bone-rotation/plan-00017/stage2/soldier_cowboy_pink-slerp-fit.webp) and [agent](../../target/bone-rotation/plan-00017/stage2/soldier_agent_female-slerp-fit.webp)

The [experimental calculation](../../experiments/plan-00017/keys/crates/bevy_voxel_anim/src/trial.rs) used a shortest arc at each authored key. For a negative quaternion dot product it negated the second quaternion before interpolation. Clip 50 had two such key pairs across the skeleton. The first and last poses coincide. All five methods preserved the authored orientations within 0.000001 units on transformed basis vectors and showed zero measured seam roll.

The corrected variants apply the smallest swing from the interpolated orientation's stick axis to the sampled elbow-to-hand direction. Each method uses the same particle interpolation, translated pivot and inverse bind transform. The fixed camera used target `0.5,29,0.5`, distance 164 and the Stage 1 lens and angles.

#### Left forearm · 60 Hz

Roll measures the twist left after accounting for the swing of the rendered stick axis. Axis error measures how far that axis points away from the sampled stick. The displacement columns give the largest movement due to roll alone among each model's bound forearm voxels, in model units.

| Method | Roll 0018 → 0019 | Peak absolute step | Sum of absolute steps | Peak axis error | Peak displacement, cowboy | Peak displacement, agent |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Shortest arc | −175.74° | 175.74° | 592.68° | <0.001° | 4.32 | 12.19 |
| NLERP | +16.49° | 24.29° | 345.47° | 9.79° | 0.91 | 2.57 |
| SLERP | +17.71° | 22.00° | 344.71° | 9.80° | 0.82 | 2.33 |
| NLERP + alignment | +16.88° | 25.02° | 361.08° | <0.001° | 0.94 | 2.64 |
| SLERP + alignment | +18.13° | **22.70°** | **360.35°** | <0.001° | **0.85** | **2.40** |

- **Visible motion** — The agent's abrupt upward flip at 0019 disappeared with both interpolation methods. The difference is subtler on the cowboy. The largest remaining step in each interpolated variant ends at 0016. Both corrected methods also reduced total absolute roll at 600 Hz, from 620.27° to 366.46° for NLERP and 366.31° for SLERP.
- **Alignment** — The rigid forearm length differed from the sampled stick length by up to 0.978 units. The maximum tip-to-hand gap reached 1.245 units with raw NLERP and 1.246 with raw SLERP. After correction the gap returned to 0.978 units, explained by length alone. Raw error reached 18.84° on the upper arm. Both corrected variants held all 17 sticks within 0.001° at 60 Hz.
- **Checks** — Both shortest-arc controls matched all 68 Stage 1 fixed-camera PNGs byte for byte. Across 340 frames the sampled particles matched exactly and the camera-planning skin matrices matched the numerical run. All four WebPs decoded to their source frames. See the [checks](../../target/bone-rotation/plan-00017/stage2/checks.tsv), [summary](../../target/bone-rotation/plan-00017/stage2/summary.csv), [measurements](../../target/bone-rotation/plan-00017/stage2/measurements.tsv) and [commands](../../target/bone-rotation/plan-00017/stage2/commands.txt).

**Recommendation** — Carry corrected SLERP forward as the comparison for transport and hybrid experiments. Corrected NLERP remains a close alternative and performed slightly better on the original 0018 → 0019 step. These results cover one loop on a shared rig. Cross-fades, other clips, other rigs and cost remain untested. Production playback still uses shortest arc.

## Stage 3 — Transport the previous orientation

- [x] Start from the first key's shortest arc. At each step apply the smallest rotation that takes the previous direction onto the next. Keep the pivot anchored to the sampled first endpoint. Log any zero-length or opposite-direction fallback.
- [x] First measure sequential transport as a reference for low incidental twist. Quantify loop drift after one and ten cycles, reverse playback and differences between direct seeks and sequential samples.
- [x] If the motion improves, precompute transported orientations at authored keys. Reconstruct each sample from its preceding key and current direction. For a closed direction loop, test distributing residual seam twist over the clip by elapsed clip time. Keep open seams separate. Check whether the correction introduces visible roll elsewhere.

### Stage 3 results · Isolated build based on `f92d03a`

[Four-way comparison at 60 FPS](../../target/bone-rotation/plan-00017/stage3/compare-60.webp) · [One-sixth speed](../../target/bone-rotation/plan-00017/stage3/compare-10.webp) · [Agent frames 0018–0019](../../target/bone-rotation/plan-00017/stage3/agent-18-19.png) · [Loop boundary](../../target/bone-rotation/plan-00017/stage3/seam.png)

#### Why carrying the previous frame is insufficient

The [sequential trial](../../experiments/plan-00017/audit/src/bin/seq.rs) started each stick at the first key's shortest arc and applied the smallest swing between successive sampled directions. On clip 50 the left forearm showed effectively zero twist within a pass. It returned to the same direction with a different roll. Both models share this rig and gave the same [drift measurements](../../target/bone-rotation/plan-00017/stage3/drift.tsv).

| Playback rate | One loop | Ten continuous loops | One loop backwards | Largest direct seek difference |
| --- | ---: | ---: | ---: | ---: |
| 60 Hz | +2.98° | +29.83° | −2.98° | 42.87° |
| 600 Hz | +3.09° | +30.87° | −3.09° | 43.44° |

Each cycle included the exact end pose. Reverse playback started afresh at that endpoint. Reversing from the actual forward result and retracing the same samples returned within 0.001° of the start. A direct seek applied one swing from the opening orientation to the requested direction, skipping the intervening path. The preview repeats the first pass. The ten-loop test carried orientation across every boundary.

#### Reconstructing a pose from time

The [key transport trial](../../experiments/plan-00017/audit/src/bin/transport.rs) carried the first orientation through the authored directions once. Each seek used the preceding key's stored orientation and one swing to the sampled direction. **Closed transport** also applied the inverse of the accumulated start-to-end roll around the current stick axis, scaled by elapsed clip time divided by duration. All 17 directions closed exactly in this clip. Open seams were excluded. Sampling in reverse order reproduced the same quaternions exactly for both keyed variants.

The table covers the left forearm at 60 Hz through the exact endpoint. The reset column measures the additional twist needed to replay the first pass. Displacement is peak movement due to roll alone in model units, excluding that reset.

| Method | Roll 0018 → 0019 | Peak absolute step | Sum of absolute steps | Reset | Cowboy displacement | Agent displacement |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Corrected SLERP | +18.13° | 22.70° | 360.35° | 0° | 0.851 | 2.401 |
| Sequential, first pass | 0° | <0.001° | <0.001° | −2.98° | <0.001 | <0.001 |
| Key transport | 0° | 0.138° | 0.207° | −3.09° | 0.005 | 0.015 |
| Closed transport | −0.091° | **0.143°** | **3.077°** | **0°** | **0.005** | **0.015** |

- **Visible difference** — The agent's left forearm moves through 0018–0019 without the original flip. At [0012](../../target/bone-rotation/plan-00017/stage3/compare/0012.png) the agent's forearm silhouette lies flatter and the cowboy's hand sits lower against the shirt. At the nearby key (0.1875 playback seconds), closed transport differs by 79.00° from the shortest arc that corrected SLERP preserves. The XML specifies the joint positions and leaves this roll undetermined.
- **Other sticks** — The right shin (stick 0) required the largest reset with key transport, 22.75°. Closing the loop spread that twist over the pass. The maximum step across all sticks was 0.71° at 60 Hz, on that shin. The [late poses](../../target/bone-rotation/plan-00017/stage3/compare/0029.png) show a change in boot angle, with no comparable abrupt flip in the reviewed frames. All 17 reset angles measured zero after correction.
- **Checks** — No zero-length or opposite-direction fallback occurred. All methods kept the pivot within 0.00001 model units and stick axes within 0.001°. The forearm's 60 Hz tip gap remained 0.978 units from length variation. At 600 Hz, closed transport peaked at 0.010° on the forearm with 3.087° total absolute roll.
- **Rendering** — The isolated Photographrwr build used precomputed 60 Hz rotations and the Stage 2 camera. All 68 corrected SLERP PNGs matched Stage 2 byte for byte. All 272 frames matched the original particles and the calculated camera-planning skin matrices. Both WebPs decoded to their 34 comparison frames. See the [summary](../../target/bone-rotation/plan-00017/stage3/summary.csv), [measurements](../../target/bone-rotation/plan-00017/stage3/measurements.tsv), [checks](../../target/bone-rotation/plan-00017/stage3/checks.tsv) and [commands](../../target/bone-rotation/plan-00017/stage3/commands.txt).

**Recommendation** — Carry closed transport and corrected SLERP into Stage 4. Test whether a local correction can preserve the motion away from reversal without concentrating twist at the blend boundaries. Keep sequential transport as a measurement reference. These trials cover one closed clip on one rig. Live seeking, cross-fades and runtime cost still need verification. Production playback remains unchanged.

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
| Stage 2 · Interpolation | `ef70cbc` · 340 frames across five variants and two models | Corrected SLERP had the lowest full-loop peak among the aligned variants on clip 50. Retain both corrected results for Checkpoint B. |
| Stage 3 · Transport | `f92d03a` · 272 frames across four variants and two models, numerical drift and seek tests | Closed transport removed the seam and reduced peak roll. Review the changed orientation at authored keys alongside corrected SLERP at Checkpoint B. |
| B · Candidate comparison | | |
| C · Recommendation | | |
