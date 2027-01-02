# animatrwr — Forearm twist, paw orientation and mirror symmetry

**Status** — Proposed · Stage 1 next · Reference revision `8275ba6`

The user reported an abrupt arm twist during playback and later spotted a dog's front paws pointing outwards in a seated pose. Investigate two questions independently. A pose can be perfectly symmetric and stable while both paws face the wrong way.

| Question | What to measure | Reference case |
| --- | --- | --- |
| **Static orientation** — Which way should the attached voxels face? | Paw heading relative to the body at one instant, checked against visible landmarks | Vanilla dog standing and sitting |
| **Temporal continuity** — Does roll change smoothly as the stick moves? | Signed roll, swing and off-axis voxel displacement between samples | Reported arm twist and vanilla clips 169 and 376 |

Identify the failing step before changing the rotation method. Keep local transport at **150°–175°** as the reference. This plan starts with diagnosis. Any production change needs a separate decision.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Identify the motion and rendering path](#stage-1--identify-the-motion-and-rendering-path) · [Check paw orientation](#stage-1a--check-paw-orientation) | Next |
| 2 | [Test mirror symmetry](#stage-2--test-mirror-symmetry) | Pending |
| 3 | [Trace the twist through the transition](#stage-3--trace-the-twist-through-the-transition) | Pending · Checkpoint A |
| 4 | [Compare targeted alternatives](#stage-4--compare-targeted-alternatives) · [Hybrid NLERP/SLERP](#future-experiment--hybrid-nlerpslerp) | Provisional · Checkpoint B |
| 5 | [Check regressions and decide](#stage-5--check-regressions-and-decide) | Provisional · Checkpoint C |

## What we already know

### Static orientation — Vanilla dogs

The user's screenshots suggest both front paws point roughly a quarter turn outwards. A read-only XML inspection at `793fbd4` found the same bind positions, directed sticks and bound voxel coordinates in `game/vanilla` models `dog_1` through `dog_5`. The front legs use the humanoid arm chains. Each lower leg and paw shares one elbow → hand stick with 27 bound voxels. There is no separate toe joint to specify forward.

The following estimates use the first authored key of each named clip. **Swing** is the angle from the bind direction. **Heading** is the estimated direction of the paw protrusion in the horizontal plane, measured from model +Z towards +X. The measurements use different axes.

| Clip | Left swing · 11 | Right swing · 13 | Left heading | Right heading |
| --- | ---: | ---: | ---: | ---: |
| `dog pose` | 81.7° | 81.8° | +95.9° | −96.1° |
| `dog sit` | 84.7° | 82.5° | +96.2° | −93.2° |

The toe shape extends towards +Y in the bind pose. For the estimate, project +Y perpendicular to the bind stick, normalise it, apply the shortest-arc rotation and take `atan2(x, z)` in degrees. This estimates a geometric direction. It does not establish the intended orientation or the exact axial correction required.

The elbow and hand positions stay fixed across all seven `dog sit` keys. In isolated playback the forearms therefore remain below the [150° transport threshold](../../crates/bevy_voxel_anim/src/rotation/transport.rs). Changing how the 150°–175° transition fades out cannot fix this particular pose. The exact clip shown in the screenshots and the original game's paw orientation remain unconfirmed.

### Temporal continuity — Earlier forearm scan

[Plan 00017](archive/plan_00017_forearm_rotation_continuity.md#catalogue-scan) sampled 556 vanilla clips on five bind rigs at 60 Hz. A flag counted one rig, clip and forearm combination with at least one step exceeding 90° of absolute roll during less than 10° of swing. Loop resets were assessed separately.

| Anatomical forearm | Shortest arc | Cleared by transport | Persisted | Newly flagged | Local transport |
| --- | ---: | ---: | ---: | ---: | ---: |
| Left · 11 | 99 | 62 | 37 | 35 | 72 |
| Right · 13 | 81 | 56 | 25 | 8 | 33 |
| Total | 180 | 118 | 62 | 43 | 105 |

**35 of 43 new flags were on the left.** The two arms follow different paths during actions such as reloading. The scan did not control for how often each arm entered the correction range or how quickly it left. A numerical flag also says little about how visible the twist is on a particular sleeve.

### Where rotation happens

The [CPU pose sampler](../../crates/bevy_voxel_anim/src/animation.rs) calculates a rotation for each directed stick and applies the inverse bind pose. The [pose table](../../crates/bevy_voxel_anim/src/poses.rs) supplies those matrices to both GPU paths. Ordinary `cargo dev` uses vertex skinning. Compute skinning is opt-in and can fall back to vertex skinning.

```mermaid
flowchart TD
    A[Bind direction and sampled particles] --> B[CPU rotation method]
    B --> C[Skin matrices in the pose table]
    C --> D[Vertex shader transforms each centre]
    C --> E[Compute shader writes posed centres]
    E --> F[Vertex shader reads posed centres]
    D --> G[World transform and both billboard layers]
    F --> G
```

[Plan 00018 · 7B.2](archive/plan_00018_voxel_rendering.md#7b2--skin-once-and-reuse-both-layers) recorded 21 matching PNGs on both builds. Its sample covered running and salute. The new report still needs a matched comparison at the affected times.

## Stage 1 — Identify the motion and rendering path

- [ ] Record the reported package, model, clip name or ID, approximate time, camera, playback direction, loop or cross-fade state, launch command and rotation settings. Distinguish anatomical left from screen left. From the front, the character's left normally appears on screen right. If details are unavailable, start with the known cases below and keep the user report open.
- [ ] Verify the selected rig's directed stick endpoints and voxel bindings. For the [vanilla humanoid](../skills/hand-author-rwr-animations/references/vanilla-humanoid.md), inspect left upper arm 10 and forearm 11 alongside right upper arm 12 and forearm 13. Confirm which segment actually twists.
- [ ] Follow the [Photographrwr skill](../skills/photographrwr/SKILL.md). Capture clean frames, bone overlays and joint markers at identical playback times with fixed framing. Follow a distinctive off-axis sleeve voxel or use an asymmetric test point. The stick endpoints alone cannot reveal roll.
- [ ] Compare the default build with `--features bevy_voxel_anim/experimental-compute-skinning` at the same revision and settings. Use `RUST_LOG=info,bevy_voxel_anim::render::skinning=trace` to confirm which path drew the affected frames after warm-up. Record any fallback. Check adjacent frames during motion as well as paused samples.
- [ ] If the paths disagree, compare the pose slot, bone index, uploaded matrix and transformed centre against the CPU result. Check [compute dispatch and reuse](../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs), [centre writes](../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) and [vertex lookup](../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl). Resolve a renderer mismatch before changing rotation maths.

| Case | What to inspect |
| --- | --- |
| Reported model and animation | Confirm the same visible symptom. Record missing details rather than guessing the clip. |
| 376 · reloading, double barrel shotgun | Agent and pink cowboy, left forearm around 0.30–0.35 s. The earlier agent comparison measured 164.54° roll during 7.02° swing, versus 19.43° with shortest arc and 5.06° with corrected SLERP. |
| 169 · melee, bayonet | Banana chick, frames 0006–0007 at 60 FPS. The earlier 136.85° roll also occurred on exit. |
| 50 · running, no weapon? | Protect the pink cowboy's improved left forearm around 0.283–0.300 s and the shoulder silhouette on both cowboy and agent. |
| 398 · near reversal | Banana chick, right forearm around 1.65378 s. Use dense samples to isolate the half-turn fallback. |

Reuse [previous capture settings](archive/plan_00017_forearm_rotation_continuity.md#visual-verification) where practical. Keep scratch code in `experiments/plan-00024/` and rebuildable evidence in `target/bone-rotation/plan-00024/<revision>/`. Record inputs, commands and results here so the decision survives local cleanup.

### Stage 1A — Check paw orientation

- [ ] Start with `dog_1` in `dog pose` and `dog sit`. Record the exact dog, clip and camera from the report if available. Capture bind, front, profile and overhead views. Pair clean images with `--skeleton overlay --joint-markers` overlays at the same pose.
- [ ] Confirm the toe direction using actual bound voxel landmarks near each hand. Compare the XML estimate with the runtime skin matrices and transformed centres on both GPU paths. Keep the original model, bindings and XML unchanged.
- [ ] Measure heading relative to body forward as well as model +Z. Use the horizontal hip-midpoint → shoulder-midpoint direction when well defined. Record degenerate projections separately. Compare shortest arc, local transport and corrected SLERP at the same times.
- [ ] Seek a matched in-game RWR screenshot or recording with a clear view of both paws. Record camera and pose differences. If no suitable reference is available, label forward-facing paws as a visual hypothesis and leave game fidelity open.

**Acceptance** — Establish which way each paw points, whether either side moves during the seated hold and whether the renderer agrees with the sampler. Keep the question of intended roll open where the evidence is inconclusive.

## Stage 2 — Test mirror symmetry

**Question** — Given exactly mirrored inputs, does the sampler give exactly mirrored motion within numerical tolerance?

- [ ] Build a paired test from one arm's bind endpoints and complete key history. Reflect positions about the rig's sagittal plane, preserving elbow → hand order. Reflect direction vectors without translation. For a full rig swap the corresponding joint and bone indices. Leave installed files unchanged.
- [ ] Run each original and synthetic mirror through the actual [rotation methods](../../crates/bevy_voxel_anim/src/rotation.rs) at identical times. Start with simple bends, a stationary direction, a sweep through 150° and 175° in both directions and the recorded failures. Include paths that enter the blend and turn back before full transport.
- [ ] Compare the transformed pivot, direction and two independent off-axis points. For a reflection matrix `M = diag(-1, 1, 1)`, expect the mirrored rotation to equal `M R M`. Compare orientations geometrically, allowing equivalent quaternion signs. With mirrored directed axes, signed roll should reverse and absolute roll should agree away from ambiguous half-turns.
- [ ] Measure floating-point error on well-conditioned controls and record tolerances before grading the difficult cases. Isolate exact reversal, nearly opposite directions, collapsed sticks, loop seams and cross-fades. At exact reversal the endpoints alone do not select a unique rotation axis.
- [ ] Repeat with a fresh sampler, a warmed cache, reverse traversal and random seeks. If only one order fails, inspect guide matching and reuse. If mirrored inputs agree, compare actual left and right trajectories and count flags per entry into the correction range.
- [ ] Mirror one dog's foreleg and its toe landmarks exactly in a scratch fixture. Report reflection error separately from each paw's heading relative to the body. A mirrored pair pointing outwards can pass the symmetry check.

**Acceptance** — Produce a minimal mirrored failure or report the tested range over which symmetry held. Separate geometric asymmetry, fallback ambiguity and differences in authored motion. Do not introduce a left/right flag based on catalogue counts alone.

## Stage 3 — Trace the twist through the transition

The [local transport guide](../../crates/bevy_voxel_anim/src/rotation/transport.rs) starts at the first reachable key. The correction is applied locally by angle, but its target can depend on much earlier motion. The current blend applies an unwrapped twist multiplied by a smooth weight. A change of one full turn in the twist can change the result at partial weight.

- [ ] Trace the current sampler around each suspect interval at 60 Hz, then subdivide around the largest changes. Record playback and clip time, key interval, stick length, bind angle, shortest-arc orientation, transported target, loop correction, raw signed twist, unwrapped phase, selected whole turns, weight and applied correction.
- [ ] Measure swing and signed roll separately by carrying the preceding transverse axis through the shortest swing before comparing orientations. Also record off-axis voxel displacement. Treat a quaternion sign change alone as equivalent orientation.
- [ ] For consecutive samples split the change in applied correction into `w₀ × (φ₁ − φ₀)` and `φ₁ × (w₁ − w₀)`, where `φ` is unwrapped twist and `w` is blend weight. Compare these terms with the base rotation and measured roll. This separates phase changes from the effect of releasing an accumulated correction.
- [ ] Inspect the 256 subdivisions per key interval, phase unwrapping at entry and exit, partial intervals crossing the loop seam and the branch chosen when a cross-fade changes the direction. Compare a denser reference to distinguish sparse sampling from a smooth but excessively fast roll.
- [ ] Compare clips with identical motion near the event and different lead-ins. Hold loop behaviour fixed or use one-shots to isolate history. Check whether the same local motion acquires different twist from earlier keys.

**Checkpoint A — Diagnosis.** Review matched frames, mirror errors and traces together. Record separate conclusions for paw orientation and moving forearms. Decide which question, if either, warrants a prototype. Redirect to rendering, interpolation or authored motion if appropriate.

## Stage 4 — Compare targeted alternatives

Prototype only the options selected at Checkpoint A. Vary one factor per trial. Keep the current local transport, shortest arc and corrected SLERP as reproducible controls.

### Static orientation candidates

| Candidate | What it tests | Main risk |
| --- | --- | --- |
| Opposing ±90° rolls around the posed lower legs | Try both sign assignments as a visual control. Check whether toes face forward while pivots and endpoints stay fixed. | Rotates the entire lower leg. A fixed offset can break the bind pose and other rigs. Keep this diagnostic local to the experiment. |
| Shoulder, elbow and hand bend plane | Test whether the bend supplies a useful secondary axis | A straight limb can lose or reverse the cue |
| Body-relative forward | Project torso forward across the lower leg to orient planted paws | Can overconstrain a lifted paw or become unstable when the axes align |
| Paired bind and posed frames | Map a bind-space transverse axis to a reliable posed reference, preserving bind identity | Poor reference conditioning can reintroduce the [earlier roll problem](archive/plan_00016_investigate_bone_rotational_anomalies.md) |
| Evidence from RWR and OGRE | Compare candidates against observed in-game poses and documented engine behaviour | The availability of an OGRE helper alone cannot identify RWR's convention |

### Temporal continuity candidates

| Candidate | When to try it | Main risk |
| --- | --- | --- |
| Correct a reflection or fallback inconsistency | An exact mirror pair diverges under controlled inputs | A fix for one axis can move the singularity elsewhere |
| Anchor transport at the start of each excursion | Earlier keys dominate a local correction | Multiple crossings within a key interval and loops starting inside the range need deterministic anchors |
| Choose the twist branch using both transition boundaries | A whole-turn choice produces excessive roll during release | Changing branches mid-blend can create a discontinuity |
| Adjust transition width or weight curve | Rapid weight changes dominate an otherwise stable phase | Spreads correction across more poses or moves the peak |
| Reassess corrected SLERP | It improves the confirmed failures without new visible artefacts | Check clip 145, large swings and playback cost |
| Hybrid NLERP/SLERP with alignment | Corrected SLERP gives good motion and interpolation cost warrants investigation | Uneven angular speed and changes in timing around the threshold |

Avoid per-frame smoothing that changes with playback history. Consider side-specific metadata only if a genuine anatomical constraint survives the mirror test and cannot be inferred from the available geometry.

### Future experiment — Hybrid NLERP/SLERP

Can we approximate [corrected SLERP](../../crates/bevy_voxel_anim/src/rotation.rs) more cheaply for small rotations? In [Plan 00017's clip 50 comparison](archive/plan_00017_forearm_rotation_continuity.md#stage-2--interpolate-rotations-between-keys), aligned NLERP and SLERP both held stick-axis error below 0.001° at 60 Hz. Peak forearm roll per step was 25.02° and 22.70° respectively. That trial left performance open. Keep local transport at 150°–175° as the default.

- [ ] Check the pinned quaternion implementation for an existing small-angle shortcut. Measure the distribution of **rotation differences between neighbouring keys**. The transport range measures swing from bind and serves a different purpose.
- [ ] Choose once per stick and key interval. For unit quaternions, negate the second when the dot product is negative. Use normalised linear interpolation when the absolute dot is at least `cos(θ / 2)` for a trial rotation threshold θ, and SLERP otherwise. Precompute the cutoff. Apply the same final alignment to the sampled stick direction in both branches.
- [ ] Compare against corrected SLERP and corrected NLERP at matched times, including quarter intervals where timing differs, both sides of each cutoff, loop seams and cross-fades. Measure angular deviation, roll steps, axis error and off-axis voxel movement. Inspect the Stage 1 cases and clip 145. Interpolating identical keys cannot resolve a stationary paw's heading.
- [ ] Choose the cutoff from measured error and release-build pose timings. Keep corrected SLERP if the saving is negligible or the motion visibly degrades. If [GPU pose evaluation](plan_00043_voxel_renderer_follow_ups.md#stage-4--evaluate-poses-on-the-gpu) proceeds, measure mixed-branch cost separately on the GPU.

**Checkpoint B — Visual comparison.** Review fixed poses alongside normal-speed and slow-motion pairs, traces and unaffected controls. Select at most one candidate per question for broader verification. Test each independently before considering a combined trial.

## Stage 5 — Check regressions and decide

- [ ] Check both front paws in `dog pose`, `dog sit`, `dog idle`, `dog walking` and `dog running`. Review ground contact, lifted paws, elbow alignment and sudden changes in heading as the legs straighten. Check an additional dog colour variant and protect humanoid wrists and sleeves.
- [ ] Repeat the [original scan](archive/plan_00017_forearm_rotation_continuity.md#catalogue-scan) on matching assets. Record changes in catalogue size and rig coverage. Report cleared, persistent and newly flagged cases by side, plus exposure to the blend. Inspect the largest visible regressions even if they miss the original threshold.
- [ ] Recheck clips 50, 169, 376 and 398, clip 145's large swing, clip 160's loop reset, the reported case and representative walking, running and salute controls. Include shoulders and hands. Compare both rendering paths at the same timestamps.
- [ ] Verify finite matrices, bind identity, pivot and direction accuracy, bounds, seeking, pause, reversal, loop seams, moving cross-fades and shared timestamps at 30, 60 and 120 Hz. Check guide build cost, memory and warm playback with the [benchmark skill](../skills/benchmark-lab-bench/SKILL.md) if the candidate changes runtime work.
- [ ] Record what improved, what regressed and any unverified conditions. Offer a focused user check with `cargo dev -- --show-rot-cycle`, Space and F6 for the existing methods. Provide a separate comparison build if a prototype needs one.

**Checkpoint C — Decision.** Require a visible improvement on the confirmed case, preserved control poses and repeatable sampling. Review trade-offs before adopting any change. If approved, scope production integration, regression tests and documentation separately.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Diagnosis | | |
| B · Visual comparison | | |
| C · Decision | | |
