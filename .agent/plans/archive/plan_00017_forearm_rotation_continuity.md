# animatrwr — Forearm rotation continuity near a half-turn

**Status** — Archived 17 December 2026 · All six stages complete · Viewer review passed

Can we keep the forearm voxels moving smoothly when a stick points almost opposite its bind direction? In vanilla clip 50 the left forearm swings just **6.90°** while the attached points roll **175.74°** in one frame. Find out when that motion is visible and whether we can reduce it while keeping the sleeve aligned with the elbow and hand.

**Decision** — Use **local transport at 150°–175°** by default throughout. Keep [shortest arc](plan_00016_investigate_bone_rotational_anomalies.md#stage-7--restore-shortest-arc-rotation-in-production) and corrected SLERP available through `--rotation`. The interactive rotation controls require `--show-rot-cycle`. [Stage 6](#stage-6--decide-together) records the trade-offs and implementation checks. The prototypes remain under `experiments/` and rebuildable evidence under `target/bone-rotation/`.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1 | [Reproduce the numerical and visual baseline](#stage-1--reproduce-the-baseline) | Complete · A approved |
| 2 | [Compare NLERP and SLERP between authored keys](#stage-2--interpolate-rotations-between-keys) | Complete · Both models |
| 3 | [Try rotation-minimising transport](#stage-3--transport-the-previous-orientation) | Complete · Both models |
| 4 | [Try a gradual correction near reversal](#stage-4--blend-in-a-correction-near-reversal) | Complete · B favours local transport at 150°–175° |
| 5 | [Verify motion, playback consistency and cost](#stage-5--verify-the-shortlist) | Complete · Local transport introduced new flips |
| 6 | [Choose the supported rotation methods](#stage-6--decide-together) | Complete · C decided |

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

The [OGRE source notes](plan_00016_investigate_bone_rotational_anomalies.md#future-possibilities) distinguish interpolation between orientations from alignment between directions. RWR's actual soldier rotation rule remains unknown. Treat OGRE as a comparison, with no assumption that it reproduces the game.

**Local evidence** — [Audit notes](../../../target/bone-rotation/vanilla-audit-8412483/README.md) · [42 flagged clips](../../../target/bone-rotation/vanilla-audit-8412483/flagged.csv) · [Per-stick measurements](../../../target/bone-rotation/vanilla-audit-8412483/peaks.tsv) · [Dense samples](../../../target/bone-rotation/vanilla-audit-8412483/fine.tsv) · [Frames 17–20 with joint overlay](../../../target/bone-rotation/vanilla-audit-8412483/frames-17-20.png) · [Slow preview](../../../target/bone-rotation/vanilla-audit-8412483/run50-slow.webp). These ignored files may disappear during cleanup. The preview plays the original 60 Hz samples at 10 FPS.

## Stage 1 — Reproduce the baseline

- [x] Record the revision, dependency versions, installation, input hashes and model-to-rig mapping. Group by ordered bind coordinates and directed stick endpoints. Track actual voxel bindings separately for each model rendered.
- [x] Reuse the [local audit](../../../target/bone-rotation/vanilla-audit-8412483/src/main.rs) if present. Otherwise parse the library with `rwr_data` and match [shared playback](../../../crates/bevy_voxel_anim/src/animation.rs). Apply clip speed, honour the authored end, include loop interpolation and record seam jumps separately. The baseline had 52 clips with keys past their end. Keep authored key statistics separate from reachable poses.
- [x] Search inside every reachable linear segment. For bind unit vector `r` and interpolated endpoint difference `p + t q`, minimise `dot(r, normalize(p + t q))` over the segment endpoints and interior stationary points. Flag collapsed sticks separately. Around peaks above 179.85°, check every representable `f32` clip time within ±5 ms of playback for fallback activation.
- [x] At 60 Hz measure swing between successive stick directions. Carry the preceding orientation through that swing, then measure the remaining signed twist about the new direction. Record its absolute peak, timing and the largest displacement of a bound voxel centre relative to swing alone. Flag ambiguous opposite successive directions separately.
- [x] Recreate the primary view with [Photographrwr](../../skills/photographrwr/SKILL.md). Repeat with `--sticks --joint-markers`. Inspect both at normal speed, in slow motion and around frames 0017–0020. Also render the chick at the peak and immediately either side of the fallback interval.

```powershell
cargo run --release --locked -- --render --package game/vanilla `
    --model soldier_cowboy_pink --animation 50 --sequence --fps 60 `
    --width 512 --height 512 --yaw 32 --pitch 18 --fov 25 `
    --output target/bone-rotation/plan-00017/baseline/run50
```

### Stage 1 results · `3bcb3fb`

The locked release build used Rust 1.97.1, animatrwr 0.4.2, Bevy 0.20.1, both Bevy workspace crates at 0.1.1, `rwr_data` 0.1.0 and `glam` 0.33.12. Photographrwr used Vulkan on an RTX 5070 Ti. The installation was `C:\Program Files (x86)\Steam\steamapps\common\RunningWithRifles`. The animation library hash matched the original audit.

- The [input hashes and binding counts](../../../target/bone-rotation/plan-00017/baseline/inputs.tsv) cover all 267 models. The [five rigs](../../../target/bone-rotation/plan-00017/baseline/rigs.tsv) group 250 models with the cowboy, 7 with the banana chick, 5 with the dog, 4 with the elf and 1 with the old test chick.
- The original audit reproduced its rig list, [peaks](../../../target/bone-rotation/plan-00017/baseline/peaks.tsv), [dense fallback checks](../../../target/bone-rotation/plan-00017/baseline/fine.tsv) and 60 Hz fallback log byte for byte. There were 52 clips with keys past the declared end. The largest authored angle was 178.8241°. Interpolation took 17 clips beyond 179°. The minimum stick length was 0.0323 model units. No stick collapsed to zero.
- A [second pass](../../../experiments/plan-00017/audit/src/bin/trace.rs) recorded [signed roll, swing, displacement and seams](../../../target/bone-rotation/plan-00017/baseline/steps.tsv) separately. All 42 flagged clip IDs remained after separating end-to-start jumps. No successive directions triggered the ambiguous half-turn branch. The largest absolute in-clip step was 179.26° on the banana chick rig, clip 393, stick 13, from 0.08333 to 0.10000 s.

#### Clip 50 · Inspect frames 0018 → 0019

[Normal speed](../../../target/bone-rotation/plan-00017/baseline/review-60.webp) · [One-sixth speed](../../../target/bone-rotation/plan-00017/baseline/review-10.webp) · [Tracked points in frames 0017–0020](../../../target/bone-rotation/plan-00017/baseline/track.png) · [Per-voxel measurements](../../../target/bone-rotation/plan-00017/baseline/trace.tsv) · [Render commands](../../../target/bone-rotation/plan-00017/baseline/commands.txt)

All 34 clean cowboy frames and 34 joint overlays matched the earlier captures byte for byte. The previews retain the same 34 samples. The tracked comparison uses a separate shared camera with target `0.5,29,0.5` and distance 164. Cyan marks the projected centre of an existing voxel, including when occluded. Yellow marks where it would land with the same elbow translation and swing alone. Distances below are in 3D model units.

| Model | Left forearm voxels | Tracked XML index (zero-based) | Displacement due to roll |
| --- | ---: | ---: | ---: |
| `soldier_cowboy_pink` | 39 | 1700 | 4.319 |
| `soldier_agent_female` | 87 | 1630 | 12.195 |

Both models show **−175.735° of roll around the elbow-to-hand direction for 6.902° of swing** from 0.28333 to 0.30000 s. The stick length changes from 7.035 to 6.798 units. The cowboy's sleeve partly hides the twist. The agent's asymmetric silhouette swings from below the wrist to above it in one step. The left forearm's end-to-start swing and roll are both zero. Neither fallback activates here.

#### Clip 398 · Check the threshold separately

The [three production shots](../../../target/bone-rotation/plan-00017/baseline/boundary.png) use playback times 1.65353, 1.6537775 and 1.65403 s. The peak image matched the earlier capture. The chick's right forearm has 23 bound voxels. Its outline changes across the three shots as the direction approaches 179.9527°. The simulated OGRE threshold fired at 2,497 sampled timestamps per chick rig within the dense window. Production `glam` never took that branch. The images show only production playback.

**Checkpoint A · Approved** — Use the agent's visible jump in clip 50 alongside the cowboy measurements. Reserve clip 398 for threshold checks. Keep the source models and animations unchanged.

## Stage 2 — Interpolate rotations between keys

- [x] Derive a bind-to-pose shortest-arc quaternion for each stick at each authored key. Align quaternion signs for the shorter interpolation path, including the loop seam. Use the same sampled particle positions, pivot and inverse bind transform in every variant.
- [x] Compare normalised linear interpolation (NLERP) and spherical interpolation (SLERP) at identical times. NLERP is simpler. SLERP gives a constant angular speed within each key interval. Either can inherit abrupt changes already present at keys.
- [x] Measure angular error between the rotated bind direction and the interpolated stick. Measure the gap at the rigid tip separately from shortening caused by particle interpolation. If the axes diverge, test a second pass that applies the smallest swing needed to align them. Report raw and corrected results separately.

### Stage 2 results · Isolated build based on `ef70cbc`

[Five-way comparison at 60 FPS](../../../target/bone-rotation/plan-00017/stage2/compare-60.webp) · [One-sixth speed](../../../target/bone-rotation/plan-00017/stage2/compare-10.webp) · [Agent frames 0018–0019](../../../target/bone-rotation/plan-00017/stage2/agent-18-19.png) · Corrected SLERP on the [cowboy](../../../target/bone-rotation/plan-00017/stage2/soldier_cowboy_pink-slerp-fit.webp) and [agent](../../../target/bone-rotation/plan-00017/stage2/soldier_agent_female-slerp-fit.webp)

The [experimental calculation](../../../experiments/plan-00017/keys/crates/bevy_voxel_anim/src/trial.rs) used a shortest arc at each authored key. For a negative quaternion dot product it negated the second quaternion before interpolation. Clip 50 had two such key pairs across the skeleton. The first and last poses coincide. All five methods preserved the authored orientations within 0.000001 units on transformed basis vectors and showed zero measured seam roll.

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
- **Checks** — Both shortest-arc controls matched all 68 Stage 1 fixed-camera PNGs byte for byte. Across 340 frames the sampled particles matched exactly and the camera-planning skin matrices matched the numerical run. All four WebPs decoded to their source frames. See the [checks](../../../target/bone-rotation/plan-00017/stage2/checks.tsv), [summary](../../../target/bone-rotation/plan-00017/stage2/summary.csv), [measurements](../../../target/bone-rotation/plan-00017/stage2/measurements.tsv) and [commands](../../../target/bone-rotation/plan-00017/stage2/commands.txt).

**Recommendation** — Carry corrected SLERP forward as the comparison for transport and hybrid experiments. Corrected NLERP remains a close alternative and performed slightly better on the original 0018 → 0019 step. These results cover one loop on a shared rig. Cross-fades, other clips, other rigs and cost remain untested. Production playback still uses shortest arc.

## Stage 3 — Transport the previous orientation

- [x] Start from the first key's shortest arc. At each step apply the smallest rotation that takes the previous direction onto the next. Keep the pivot anchored to the sampled first endpoint. Log any zero-length or opposite-direction fallback.
- [x] First measure sequential transport as a reference for low incidental twist. Quantify loop drift after one and ten cycles, reverse playback and differences between direct seeks and sequential samples.
- [x] If the motion improves, precompute transported orientations at authored keys. Reconstruct each sample from its preceding key and current direction. For a closed direction loop, test distributing residual seam twist over the clip by elapsed clip time. Keep open seams separate. Check whether the correction introduces visible roll elsewhere.

### Stage 3 results · Isolated build based on `f92d03a`

[Four-way comparison at 60 FPS](../../../target/bone-rotation/plan-00017/stage3/compare-60.webp) · [One-sixth speed](../../../target/bone-rotation/plan-00017/stage3/compare-10.webp) · [Agent frames 0018–0019](../../../target/bone-rotation/plan-00017/stage3/agent-18-19.png) · [Loop boundary](../../../target/bone-rotation/plan-00017/stage3/seam.png)

#### Why carrying the previous frame is insufficient

The [sequential trial](../../../experiments/plan-00017/audit/src/bin/seq.rs) started each stick at the first key's shortest arc and applied the smallest swing between successive sampled directions. On clip 50 the left forearm showed effectively zero twist within a pass. It returned to the same direction with a different roll. Both models share this rig and gave the same [drift measurements](../../../target/bone-rotation/plan-00017/stage3/drift.tsv).

| Playback rate | One loop | Ten continuous loops | One loop backwards | Largest direct seek difference |
| --- | ---: | ---: | ---: | ---: |
| 60 Hz | +2.98° | +29.83° | −2.98° | 42.87° |
| 600 Hz | +3.09° | +30.87° | −3.09° | 43.44° |

Each cycle included the exact end pose. Reverse playback started afresh at that endpoint. Reversing from the actual forward result and retracing the same samples returned within 0.001° of the start. A direct seek applied one swing from the opening orientation to the requested direction, skipping the intervening path. The preview repeats the first pass. The ten-loop test carried orientation across every boundary.

#### Reconstructing a pose from time

The [key transport trial](../../../experiments/plan-00017/audit/src/bin/transport.rs) carried the first orientation through the authored directions once. Each seek used the preceding key's stored orientation and one swing to the sampled direction. **Closed transport** also applied the inverse of the accumulated start-to-end roll around the current stick axis, scaled by elapsed clip time divided by duration. All 17 directions closed exactly in this clip. Open seams were excluded. Sampling in reverse order reproduced the same quaternions exactly for both keyed variants.

The table covers the left forearm at 60 Hz through the exact endpoint. The reset column measures the additional twist needed to replay the first pass. Displacement is peak movement due to roll alone in model units, excluding that reset.

| Method | Roll 0018 → 0019 | Peak absolute step | Sum of absolute steps | Reset | Cowboy displacement | Agent displacement |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Corrected SLERP | +18.13° | 22.70° | 360.35° | 0° | 0.851 | 2.401 |
| Sequential, first pass | 0° | <0.001° | <0.001° | −2.98° | <0.001 | <0.001 |
| Key transport | 0° | 0.138° | 0.207° | −3.09° | 0.005 | 0.015 |
| Closed transport | −0.091° | **0.143°** | **3.077°** | **0°** | **0.005** | **0.015** |

- **Visible difference** — The agent's left forearm moves through 0018–0019 without the original flip. At [0012](../../../target/bone-rotation/plan-00017/stage3/compare/0012.png) the agent's forearm silhouette lies flatter and the cowboy's hand sits lower against the shirt. At the nearby key (0.1875 playback seconds), closed transport differs by 79.00° from the shortest arc that corrected SLERP preserves. The XML specifies the joint positions and leaves this roll undetermined.
- **Other sticks** — The right shin (stick 0) required the largest reset with key transport, 22.75°. Closing the loop spread that twist over the pass. The maximum step across all sticks was 0.71° at 60 Hz, on that shin. The [late poses](../../../target/bone-rotation/plan-00017/stage3/compare/0029.png) show a change in boot angle, with no comparable abrupt flip in the reviewed frames. All 17 reset angles measured zero after correction.
- **Checks** — No zero-length or opposite-direction fallback occurred. All methods kept the pivot within 0.00001 model units and stick axes within 0.001°. The forearm's 60 Hz tip gap remained 0.978 units from length variation. At 600 Hz, closed transport peaked at 0.010° on the forearm with 3.087° total absolute roll.
- **Rendering** — The isolated Photographrwr build used precomputed 60 Hz rotations and the Stage 2 camera. All 68 corrected SLERP PNGs matched Stage 2 byte for byte. All 272 frames matched the original particles and the calculated camera-planning skin matrices. Both WebPs decoded to their 34 comparison frames. See the [summary](../../../target/bone-rotation/plan-00017/stage3/summary.csv), [measurements](../../../target/bone-rotation/plan-00017/stage3/measurements.tsv), [checks](../../../target/bone-rotation/plan-00017/stage3/checks.tsv) and [commands](../../../target/bone-rotation/plan-00017/stage3/commands.txt).

**Recommendation** — Carry closed transport and corrected SLERP into Stage 4. Test whether a local correction can preserve the motion away from reversal without concentrating twist at the blend boundaries. Keep sequential transport as a measurement reference. These trials cover one closed clip on one rig. Live seeking, cross-fades and runtime cost still need verification. Production playback remains unchanged.

## Stage 4 — Blend in a correction near reversal

- [x] Keep the current shortest arc outside the suspect range. Inside it, compare against a deterministic orientation from Stage 2 or 3, aligned to the same direction. Blend only the signed twist between them. Unwrap angles across keys to avoid jumps at ±180°.
- [x] Start with a smooth transition from 160° to 175° from bind. Treat these as experiment settings. Vary one boundary at a time and inspect entry, exit and repeated crossings. Check whether the change shifts a spike to the edge of the range.
- [x] Separately compare the `glam` fallback, OGRE's generated axis and the existing [rest axis](../../../crates/bevy_rwr_assets/src/skeleton.rs) at clip 398 and on a synthetic half-turn. Keep the same threshold when comparing axes. Test threshold changes independently.

### Stage 4 results · Isolated trials based on `26f0978`

[Six-way comparison at 60 FPS](../../../target/bone-rotation/plan-00017/stage4/compare-60.webp) · [One-sixth speed · archived WebP](../ref/plan_00017_stage4_compare-10.webp) · [Agent frames 0018–0021](../../../target/bone-rotation/plan-00017/stage4/exit.png)

#### Clip 50 · Local corrections

The [hybrid trial](../../../experiments/plan-00017/audit/src/bin/hybrid.rs) measured each stick's angle from bind. Below the lower boundary it returned production shortest arc exactly. Above the upper boundary it returned corrected SLERP or closed transport. In between it applied a smoothstep fraction of the signed twist about the sampled stick. The trial sampled 256 subdivisions per key interval to unwrap twist across keys, following the branch from the zero-weight edge of each transition. It evaluated the rotation at the requested time independently of playback history.

Both models share the same left forearm angles. The table covers one 60 Hz pass including the exact endpoint. The last column measures peak displacement due to roll alone among the agent's 87 forearm voxels, in model units.

| Method | Roll 0018 → 0019 | Peak absolute step | Ends at frame | Total absolute roll | Agent displacement |
| --- | ---: | ---: | ---: | ---: | ---: |
| Production shortest arc | −175.74° | 175.74° | 0019 | 592.68° | 12.19 |
| Corrected SLERP, full clip | +18.13° | 22.70° | 0016 | 360.35° | 2.40 |
| Closed transport, full clip | −0.09° | 0.14° | 0030 | 3.08° | 0.02 |
| Local SLERP, 160°–175° | +19.05° | 59.83° | 0020 | 388.59° | 6.09 |
| Local transport, 160°–175° | +0.66° | 37.53° | 0020 | 299.39° | 3.93 |
| Local SLERP, 150°–175° | +18.47° | 36.45° | 0020 | 362.91° | 3.82 |
| Local transport, 150°–175° | +0.18° | **25.57°** | 0021 | **260.89°** | **2.70** |

Both default blends removed the agent's upward flip at 0019. The largest step moved to **0020**, where the arm leaves full correction. On entry, the local SLERP and transport variants also rolled 47.93° and 33.74° respectively in a single step. The cowboy's sleeve shows a subtler change. At 160°–175° only the left forearm changed, and 26 of 34 PNGs per model matched production byte for byte.

#### Changing one boundary at a time

| Range | Peak local SLERP, 60 Hz | Peak local transport, 60 Hz | Peak local SLERP, 600 Hz | Peak local transport, 600 Hz |
| --- | ---: | ---: | ---: | ---: |
| 160°–175° | 59.83° | 37.53° | 6.83° | 4.78° |
| 150°–175° | 36.45° | 25.57° | 4.19° | 2.63° |
| 165°–175° | 88.39° | 63.72° | 10.47° | 7.71° |
| 160°–170° | 62.65° | 56.10° | 8.84° | 7.39° |
| 160°–176° | 60.32° | 38.32° | 6.54° | 4.42° |

- **Wider range** — Starting at 150° reduced the exit spike but reached the right forearm around the loop seam. Local transport differed there from production by up to 2.11° at 600 Hz. The left forearm still moved faster on exit than with full-clip corrected SLERP.
- **Repeated crossings** — At 600 Hz the arm crossed 176° four times. Two six-sample stretches of full correction surrounded five partially corrected samples. Unwrapping carried the SLERP twist past 216° without a branch flip. The largest step still occurred during the final exit.
- **Verification** — All 13 methods reproduced their sampled rotations in reverse query order. All 17 sticks stayed within 0.001° of their sampled directions, with pivot error below 0.00001 units and zero measured reset roll. The Stage 3 Photographrwr build rendered 884 frames. All particles and camera-planning skin matrices matched the expected values. All 204 control PNGs matched the earlier shortest arc, corrected SLERP and closed transport runs. Both WebPs decoded to the 34 source comparison frames.

[Summary by stick](../../../target/bone-rotation/plan-00017/stage4/summary.csv) · [Sample traces](../../../target/bone-rotation/plan-00017/stage4/measurements.tsv) · [Render checks](../../../target/bone-rotation/plan-00017/stage4/checks.tsv) · [Capture commands](../../../target/bone-rotation/plan-00017/stage4/commands.txt)

#### Clip 398 · Fallback axis and threshold

The [numerical trial](../../../experiments/plan-00017/audit/src/bin/axis.rs) held the dot product and ordinary shortest arc fixed. It varied the half-turn axis at each of two thresholds, using `glam` 0.33.12's perpendicular, OGRE 1.7.4's generated axis (`OgreVector3.h` lines 666–681) and the chick's projected rest axis. The dense window matched the Stage 1 separate scan of 54,531 representable clip times around 1.65378 playback seconds.

| Test | Peak step with glam axis | OGRE axis | Rest axis |
| --- | ---: | ---: | ---: |
| Clip 398, production threshold | 0.21° | 0.21° | 0.21° |
| Clip 398, OGRE threshold | 90.83° | 134.49° | 129.39° |
| Synthetic turn about rest axis, production threshold | 176.93° | 5.10° | <0.001° |
| Synthetic turn about an axis 45° away, production threshold | 86.93° | 84.90° | 90.00° |

These are adjacent **dense samples**, separate from the 60 Hz playback results. Production's `dot < −1 + 2 × f32::EPSILON` never triggered in clip 398. With `dot < −1 + 10⁻⁶`, 2,497 samples triggered and the branch switched 76 times as the rounded dot product crossed the threshold. The synthetic sweeps moved ±0.2° around an exact half-turn in 0.0001° increments. The rest axis worked best when the sweep followed that same axis. Changing the approach plane removed that advantage. [Fallback results](../../../target/bone-rotation/plan-00017/stage4/fallback.tsv) · [Switch log](../../../target/bone-rotation/plan-00017/stage4/switches.tsv)

**Checkpoint B · Visual review** — The user observed a significant shoulder artefact with full-clip closed transport and preferred **local transport at 150°–175°**. The forearm roll measurements missed this defect. In the [slow-motion comparison](../ref/plan_00017_stage4_compare-10.webp), compare the shoulder in the third column (full-clip closed transport) with the rightmost column (local transport at 150°–175°).

Carry local transport at 150°–175° into wider verification. Retain production shortest arc as the control and corrected SLERP as the reference for preserving key orientations. Keep the existing fallback axis and threshold. The evidence covers one closed clip on one shared rig plus numerical boundary cases. Other clips, live playback and runtime cost remain open.

## Stage 5 — Verify the shortlist

- [x] Recheck both shoulders on the cowboy and agent against the [Stage 4 reference](../ref/plan_00017_stage4_compare-10.webp). Inspect the shoulder silhouette throughout the loop alongside the forearm's entry into and exit from the correction range.
- [x] Recheck the flagged clips, then rescan the full library on all five rigs. Report cleared, persistent and new flags by clip and bone. Inspect peak roll, cumulative absolute roll over the same playback interval, voxel displacement and the complete loop. A smaller single-frame peak can hide the same unwanted twist spread over more frames.
- [x] Inspect vanilla `walking`, `running`, `salute`, `still` and `celebrating` plus the [approved invisible lasso](plan_00016_investigate_bone_rotational_anomalies.md#reference-case--pink-cowboy) if its original inputs are available. Match camera, full geometry, outlines, rig, sample time and view scale across variants. Include both forearms and control bones outside the affected range.
- [x] Compare poses at identical timestamps across 30, 60 and 120 FPS, direct seeks, pauses, reverse playback, loops and cross-fades. Check finite matrices, bind identity, pivot placement, stick alignment, animated bounds and agreement between live playback and headless sampling.
- [x] Run matched [LAB BENCH](../../skills/benchmark-lab-bench/SKILL.md) comparisons for finalists. Report median and p95 frame times, preparation cost and any per-rig, per-clip or per-instance storage. Include cache invalidation on asset reload if a variant precomputes rotations.

### Stage 5 results · Isolated trials based on `24f76cb`

**Local transport at 150°–175° fixes the reported shoulder problem in clip 50, but introduces visible forearm flips elsewhere.** The [agent in clip 376](../../../target/bone-rotation/plan-00017/stage5/flip-10.webp) is the clearest counterexample. Watch frames 0020 → 0021.

#### Catalogue scan

The [scan](../../../experiments/plan-00017/audit/src/bin/scan.rs) rechecked the flagged clips first, then the remaining clips. All 556 vanilla clips on five bind rigs yielded 4,765,015 stick samples per method at 60 Hz. Production reproduced every Stage 1 flag. One flag means a distinct **rig, clip and forearm** with at least one step over 90° absolute roll while swinging less than 10°. As in Stage 1, loop resets and the terminal sample of a loop are excluded from the flag test.

| Forearm | Original flags | Cleared | Persistent | New | Local transport flags |
| --- | ---: | ---: | ---: | ---: | ---: |
| Left · 11 | 99 | 62 | 37 | 35 | 72 |
| Right · 13 | 81 | 56 | 25 | 8 | 33 |
| Both | 180 | 118 | 62 | 43 | 105 |

Across **distinct clips**, 27 of the original 42 cleared completely, 15 remained flagged and 13 previously clear clips became flagged.

| Clip ID | Newly flagged animation |
| ---: | --- |
| 56 | `change weapon in` |
| 92 | `reloading, imi-negev` |
| 93 | `reloading, stoner_lmg` |
| 134 | `reloading, muzzle loader` |
| 169 | `melee, bayonet` |
| 196 | `pistol whip 3` |
| 207 | `recoil, knife` |
| 208 | `stabbing, fast` |
| 385 | `reloading, flamethrower` |
| 387 | `reloading, ultimax` |
| 392 | `zweihander slash 3` |
| 438 | `fast grinch attack` |
| 459 | `changing barrel` |

Two previously flagged clips gained flags on additional rigs — 376 (`reloading, double barrel shotgun`) and 408 (`mount suppressor, fd338`).

The [per-rig and bone report](../../../target/bone-rotation/plan-00017/stage5/flags.csv) gives the verdict and whole-pass peaks. The [individual events](../../../target/bone-rotation/plan-00017/stage5/events.tsv) identify the exact qualifying steps, which can differ from the peaks.

| Method | Median peak roll | Median total absolute roll | Median maximum voxel displacement |
| --- | ---: | ---: | ---: |
| Production | 129.34° | 721.29° | 5.01 |
| Local transport | 81.06° | 523.17° | 3.57 |
| Corrected SLERP reference | 16.92° | 355.79° | 0.87 |

Medians cover the original 180 flagged combinations over matching playback intervals through the endpoint. Displacement measures roll alone in model units for each representative rig's bound voxels. Corrected SLERP produced **zero flags** under this definition. It still rolled 171.01° in clip 145 during a 29.05° swing. The [full scan](../../../target/bone-rotation/plan-00017/stage5/scan.tsv) records loop resets separately. On the two chick rigs, clip 160's left forearm reset increased from 123.01° to 176.23° with local transport.

#### Visual verification

- [Shoulder comparison at one-sixth speed](../../../target/bone-rotation/plan-00017/stage5/shoulders-10.webp) — The live calculation reproduced all 136 Stage 4 control and local frames on the agent and cowboy. Only forearm matrices changed across the 34 samples per model. Both shoulders kept their production shape through entry and exit. The centre column reuses Stage 4's full-clip transport for reference.
- [Control poses](../../../target/bone-rotation/plan-00017/stage5/controls.png) — On both models, walking, running and salute changed only the right forearm. The hand sits higher in the salute. Still matched exactly. Celebrating changed both forearms and brought the agent's attached voxels across the face at 0036. The right forearm peak increased from 59.71° to 77.91°. The original pink cowboy and lasso XML hashes matched plan 00016. All 40 lasso frames matched production pixel for pixel.
- [New regressions](../../../target/bone-rotation/plan-00017/stage5/regressions.png) — In clip 376, the agent's left forearm rolled **164.54°** during a 7.02° swing. Production rolled 19.43° on that step and corrected SLERP measured 5.06°. Local correction weight fell from 0.61 to 0.24. The banana chick in clip 169 rolled 136.85° at 0006 → 0007 while production rolled 0.92°. Both events occurred while leaving the correction range.

Photographrwr rendered 2,072 accepted PNGs in 15 matched pairs with full geometry and outlines. Each pair had identical sampled particles and a fixed camera. The 512 × 512 vanilla sequences used 60 FPS, yaw 32°, pitch 18° and FOV 25°. The first two framings clipped raised limbs in celebrating, so both variants were recaptured at target `0.5,40,0.5` and distance 232. The lasso used its original 640 × 640 camera at 40 FPS. Both comparison WebPs decoded to their source frames. [Frame checks](../../../target/bone-rotation/plan-00017/stage5/checks.csv) · [Commands](../../../target/bone-rotation/plan-00017/stage5/commands.txt) · [Additional captures](../../../target/bone-rotation/plan-00017/stage5/extra.txt)

#### Playback and storage

The [scratch Bevy build](../../../experiments/plan-00017/verify/crates/bevy_voxel_anim/src/animation.rs) evaluated the candidate during playback. It transported through reachable keys, appended the sampled endpoint when necessary and spread residual twist only when the loop directions matched. For cross-fades it aligned both clip rotations to the blended stick and interpolated their signed twist. This is an experimental blend convention.

- The ECS playback system and paused camera sampler agreed exactly on skin matrices for **7,614 poses per method** across six models, nine clips, direct seeks, paused poses and forward and reverse steps at 30, 60 and 120 Hz. Shared timestamps agreed across rates. Four fixed-pose transitions sampled at 61 weights on each model added 1,464 blend checks per method. Both endpoints matched. These probes cover fixed source poses during fades. Moving cross-fades still need review.
- Bind identity, finite matrices, pivot and direction checks passed. Posed bounds enclosed all transformed voxel centres in the probes. Across the scan, production and local transport both peaked at 0.041° direction error and below 0.00001 units of pivot error. [Production probes](../../../target/bone-rotation/plan-00017/stage5/probe-arc.txt) · [Candidate probes](../../../target/bone-rotation/plan-00017/stage5/probe-local.txt)
- The prototype lazily built a table for each active stick from its bind direction, clip timing and endpoint keys. Across 1,992 [cold preparations](../../../target/bone-rotation/plan-00017/stage5/prep.tsv), median construction took 50 µs and the largest took 2.01 ms. Median storage was 12,964 bytes per table, maximum 190,552 bytes, excluding allocator overhead. Running needed one active stick per rig. Each worker retained up to 32 tables, with no new per-character state. Lookup checked source values on reuse. Changing an animation key in memory produced a new pose identical to a cold rebuild. Filesystem hot reload was not exercised.

#### Standard LAB BENCH

Four fresh release processes ran `--benchmark --standard --package game/vanilla` sequentially in the order below. The full grid used 267 models, local running, Faces, 522,838 GPU points, 800 × 600, AutoNoVsync, sticks off and Vulkan on an RTX 5070 Ti with driver 617.42. Each playback state used 120 warmup and 500 measured frames. Each run completed ten grid cycles. Values are median / p95 milliseconds except the single cold entry. Transitions cover five frames.

| Run | Playing | Paused | Cold entry | Entry | Exit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Production 1 | 16.328 / 17.709 | 8.910 / 9.627 | 136.220 | 52.299 / 57.008 | 13.708 / 15.113 |
| Local 1 | 16.357 / 17.777 | 8.769 / 9.545 | 133.760 | 53.741 / 59.627 | 13.518 / 15.541 |
| Local 2 | 16.298 / 17.888 | 8.687 / 9.412 | 137.507 | 53.030 / 70.219 | 13.587 / 16.405 |
| Production 2 | 16.088 / 17.825 | 8.880 / 9.823 | 132.210 | 53.424 / 56.117 | 13.877 / 15.789 |

Playback ranges overlapped. Both local runs had higher entry p95, which is the single slowest transition in ten cycles. Two runs per method cannot establish a repeatable cost. Every run recorded zero paused material writes, 267,000 playing writes and 2,680 geometry cache hits by the last grid. Misses stayed at 268 and mesh and buffer counts stayed at 191 and 268. [Benchmark CSV](../../../target/bone-rotation/plan-00017/stage5/bench.csv)

## Stage 6 — Decide together

- [x] Compare the visual results, alignment, repeatability, playback cost and implementation complexity.
- [x] Agree which methods to support and how to preserve existing playback.

**Checkpoint C · Updated decision** — Support all three methods. Local transport supersedes the initial shortest-arc default from `ebf2bdb`. Full-clip transport remains an experiment because of the [shoulder artefact](../ref/plan_00017_stage4_compare-10.webp).

| Method | Behaviour and evidence | Implementation and cost |
| --- | --- | --- |
| **Shortest arc** · baseline | Rotate from the bind direction to the sampled stick. Preserves existing playback, including the 175.74° roll in clip 50. | Stateless. Keep the existing `glam` fallback axis and threshold. Baseline for timing and rendering. |
| **Local transport** · default | Blend towards the transported orientation near reversal. At 150°–175° it preserved the clip 50 shoulders and the lasso, but introduced 43 flags including clips 376 and 169. | Reconstruct from authored keys for repeatable seeks. The prototype cached tables. Standard playback timings overlapped the baseline. |
| **Corrected SLERP** · reference | Interpolate the shorter quaternion path between key orientations, then apply the smallest swing that aligns the result to the sampled stick. Preserves key orientations. Zero Stage 5 flags, though clip 145 still rolled 171.01° during a larger swing. | Evaluate from the surrounding keys and sample time. See the implementation results below for moving cross-fades and LAB BENCH timings. |

The Stage 5 scan measured peak stick alignment error of 0.041° for shortest arc and local transport, and below 0.001° for corrected SLERP. Keep the same particle interpolation, pivot and inverse bind transform across methods.

### Local transport angle range

Measure the angle between each stick's bind direction and its current sampled direction. Expose **low** and **high** in degrees. Start with the visually preferred **150° → 175°** as the default range when local transport is selected.

| Angle from bind | Rotation |
| --- | --- |
| At or below low | Use production shortest arc exactly. |
| Between low and high | Apply the Stage 4 smoothstep weight to the unwrapped signed twist about the sampled stick. |
| At or above high | Use the transported orientation aligned to the sampled stick. |

Require finite values satisfying `0° ≤ low < high ≤ 180°`. The range applies only to local transport. Keep it independent of the near-opposite fallback threshold.

### Implementation and verification

**Agreed controls** — Only `--show-rot-cycle` enables F6, the Special button and the help entry in the interactive viewer. Cycle local transport → corrected SLERP → shortest arc, with a notification. Set the initial method with `--rotation shortest-arc|local-transport|corrected-slerp` and the range with `--transport-range 150,175`. Remember the startup range when cycling. Timed benchmarks keep the requested method fixed.

- [x] Expose one shared rotation setting in `bevy_voxel_anim`. Default to shortest arc without preparing transport tables. Returning to shortest arc must restore the baseline at the same pose.
- [x] Use the same selection for viewer playback, LAB BENCH, Photographrwr camera planning and capture. Agree on viewer controls and CLI spelling before implementation. Record the method and any active range in benchmark and capture diagnostics.
- [x] Test invalid ranges, exact boundaries, repeated crossings, twist unwrapping, loop seams, seeking, reverse playback, moving cross-fades and cache invalidation after asset reload.
- [x] Compare all three methods at matched times on clip 50, the invisible lasso, clips 169 and 376, the larger swing in clip 145 and the near-half-turn in clip 398. Check shoulder silhouettes as well as forearm roll, joint alignment and animated bounds.
- [x] Verify unchanged defaults against production captures and run matched Standard benchmarks for all three methods. Document the options, known artefacts and how to return to shortest arc.

### Implementation results · `ebf2bdb`

The measurements below used shortest arc as the original default. Use `--rotation shortest-arc` to reproduce that baseline today.

[Rotation settings and sampling](../../../crates/bevy_voxel_anim/src/rotation.rs) are shared by playback and offline framing. The default calls the original shortest arc directly. [Local transport](../../../crates/bevy_voxel_anim/src/rotation/transport.rs) lazily caches up to 32 guides per sampler. Each guide checks the bind direction, key times and endpoints, duration and effective looping. Changing the settings clears the live cache. During a moving cross-fade both orientations follow the blended particle direction before interpolating the remaining twist.

The [viewer and CLI instructions](../../../README.md#bone-rotation) cover F6, the Special button, startup options and restoring shortest arc. The notification shows the configured angles whenever local transport becomes active.

#### Matched captures

Release Photographrwr commands, PNGs, test reports and benchmark logs are under `target/bone-rotation/plan-00017/implementation/` locally. The first comparison used the Stage 4 and 5 cameras and rates. Clip 398 used automatic framing at 1.65353, 1.6537775 and 1.65403 seconds. All **1,608** images had visible content and at least 16 pixels of clearance from the nearest edge.

| Case | Frames per method | Result |
| --- | ---: | --- |
| 50 · agent and pink cowboy | 68 | All 204 images matched the corresponding Stage 4 results pixel for pixel. The shoulder silhouettes held while the forearms differed. |
| Invisible lasso · pink cowboy | 40 | Default and local transport matched the Stage 5 previews. The raised arm and hat were clear at frame 31. |
| 169 · banana chick and 376 · agent | 160 | Default and local transport matched Stage 5, reproducing the known local transport regressions. |
| 145 · agent | 265 | Compared the larger swing around frame 16. Retain the Stage 5 warning about rapid roll with corrected SLERP. |
| 398 · banana chick | 3 | All three default captures matched Stage 1. At the middle sample the two alternatives gave a different forearm orientation from shortest arc. |

After adjusting loop handling for clips whose first key is after zero and aligning both cross-fade orientations to the blended stick, the release build repeated all 204 clip 50 captures byte for byte. Using `--transport-range 125,167` changed 27 of 34 local transport PNGs on each model.

#### Automated verification

- `cargo fmt --all --check`, workspace all-target checks, strict Clippy and `cargo test --workspace --locked` passed (216 tests). The final workspace run included the popup change allowing a fresh F6 notification to replace an older capture result.
- The sampler tests cover invalid ranges, exact thresholds, repeated transitions, signed twist unwrapping, loop seams, seeking in both directions, moving cross-fades, off-axis bounds, changed keys and restoration of the original matrices.
- Viewer tests exercise F6, the Special button, the localised notification, pausing, search suppression and switching views. CLI tests cover all three launch modes and invalid combinations.
- The ten additional installed-content and GPU tests passed with `cargo test -p animatrwr --locked --lib --bin animatrwr -- --ignored --test-threads=1`, including F12 and Photographrwr.

#### Standard LAB BENCH

Six fresh release processes ran `--benchmark --standard --package game/vanilla --rotation <method>` in the order below. As in Stage 5, the 267-model running grid used Faces, 522,838 GPU points, 800 × 600, AutoNoVsync and ten cycles on the RTX 5070 Ti. Each run reported 268 cache misses and 267,000 playing / zero paused material writes. Times are median / p95 milliseconds for 500 frames per playback state and ten five-frame transitions. Cold entry is a single five-frame measurement.

| Run and method | Playing | Paused | Cold entry | Entry | Exit |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 · `shortest-arc` | 16.013 / 17.873 | 8.746 / 10.021 | 132.740 | 51.846 / 54.726 | 13.064 / 14.320 |
| 2 · `local-transport` | 15.974 / 17.782 | 8.721 / 9.511 | 128.516 | 53.498 / 58.879 | 13.518 / 15.481 |
| 3 · `corrected-slerp` | 16.853 / 18.344 | 9.534 / 11.083 | 140.605 | 56.252 / 61.165 | 13.514 / 14.948 |
| 4 · `corrected-slerp` | 17.250 / 19.075 | 9.413 / 10.284 | 136.022 | 56.942 / 58.352 | 13.585 / 15.244 |
| 5 · `local-transport` | 15.823 / 17.132 | 8.676 / 9.367 | 137.002 | 53.085 / 55.076 | 13.662 / 14.467 |
| 6 · `shortest-arc` | 16.045 / 17.330 | 8.653 / 9.307 | 141.274 | 52.703 / 64.696 | 13.606 / 14.539 |

Local transport at 150°–175° was within 0.23 ms of the default playback median. Corrected SLERP cost about 0.8–1.2 ms more per frame in these runs. No method kept p95 below 16.67 ms. This workload measures the running grid and does not establish the cost of every clip or custom range.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Reproduction | `3bcb3fb` · 42 flagged clips reproduced, 68 matching cowboy frames and three chick captures | Approved. Compare NLERP and SLERP on both the pink cowboy and female agent in clip 50. |
| Stage 2 · Interpolation | `ef70cbc` · 340 frames across five variants and two models | Corrected SLERP had the lowest full-loop peak among the aligned variants on clip 50. Retain both corrected results for Checkpoint B. |
| Stage 3 · Transport | `f92d03a` · 272 frames across four variants and two models, numerical drift and seek tests | Closed transport removed the seam and reduced peak roll. Review the changed orientation at authored keys alongside corrected SLERP at Checkpoint B. |
| B · Candidate comparison | `26f0978` · 884 frames, ten blends, three controls and separate fallback tests | User preferred local transport at 150°–175°. Full-clip closed transport caused a significant shoulder artefact. |
| Stage 5 · Verification | `24f76cb` · Five rigs, 556 clips, 2,072 accepted PNGs and four Standard runs | Local transport preserved the lasso and clip 50 shoulders but introduced 43 flags, including clips 376 and 169. |
| C · Decision | `372ff2c` · Stage 5 results and user decision | Keep production shortest arc as the default. Support configurable local transport and corrected SLERP alongside it. |
| Implementation | Based on `8a32cef` · 1,608 matched images, 272 repeat and custom-range images, six Standard runs | All automated checks above passed. The original build exposed F6 and the Special button. |
| Default change | Based on `ebf2bdb` · User decision | Use local transport at 150°–175° by default. User confirmed `cargo dev`. All 217 workspace tests passed, including the optional controls with and without `--show-rot-cycle`. |
