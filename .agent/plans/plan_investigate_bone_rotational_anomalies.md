# animatrwr — Investigate bone rotational anomalies

**Status** — Checkpoint A direction agreed · Next, review related RWR imports and trace the current transform · Shortest arc is the first alternative to test

The pink cowboy's raised arm appears to twist abruptly while swinging an invisible lasso. Can we explain the motion from the authored joint positions, the way we infer bone rotation, or the way the renderer draws the voxels? Establish what RWR does where the evidence permits and decide together how animatrwr should behave.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | OGRE 1.7.4 and RWR rendering evidence | Source review complete · Checkpoint A direction recorded |
| 2 | Check related imports and trace the transform from stick to voxel | Next |
| 3 | Reproduction and diagnosis | Pending · Checkpoint B |
| 4 | Define and validate the three rotation methods | Proposed · Subject to Checkpoint B |
| 5 | Compare the three methods on identical poses | Proposed · Checkpoint C |
| 6 | Visual, numerical and playback regression checks | Provisional |
| 7 | Decision on production changes | Provisional · Checkpoint D |

At each checkpoint, pause for joint review. Record the findings, open questions and decisions in the review log. Revise the remaining stages before continuing. A finding that the animation or rendering is responsible can redirect the investigation or end it early.

## Why would a camera-facing voxel need bone rotation?

The [billboard shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) transforms a voxel's **centre** with its skin matrix. It then uses the camera's right and up vectors to draw a square around that centre. The square faces the camera regardless of where the arm points.

Imagine a sleeve with one coloured voxel two units off the forearm's axis. Bending the elbow moves that voxel with the forearm. Rolling the forearm by 90° moves the voxel a quarter of the way around the axis, even when the elbow and hand stay still. A voxel exactly on the axis would stay put during the roll. Both squares still face the camera.

| Motion | What determines it? | Effect on the cloud |
| --- | --- | --- |
| Translation | Position of the stick's first endpoint | Moves the pivot and attached points |
| Swing | Change in direction between the two endpoints | Aligns the cloud with the posed limb |
| Twist or roll | A choice of orientation around the stick | Moves off-axis points around the limb |

The XML gives us particle positions. Two endpoints alone leave roll ambiguous. **How should we place off-axis points consistently as the limb moves?** Test how much of the apparent twist comes from our choice of reference, and whether a simpler convention gives a better result.

## Reference case — Pink cowboy

Use the unchanged vanilla `soldier_cowboy_pink` with the hand-authored `invisible_lasso` clip. The earlier yellow cowboy experiment used a modified rig and a visible prop. Exclude it from this comparison.

| Baseline at `337adc4` | Local evidence |
| --- | --- |
| [Animation XML](../../experiments/animation-authoring/pink-cowboy/packages/mime/models/soldier_animations.xml) | 12 keys, 15 positions per key, one-second loop at speed 1 |
| Model | `game/vanilla` · 15 particles · 17 sticks · 1,923 voxels |
| [Reported contact sheet](../../target/animation-authoring/pink-cowboy/side-grid.png) | 12 authored poses in four columns, read left to right · yaw −36°, pitch 30°, FOV 19°, distance 210, target `-1,30,0` |
| [Clean timed preview](../../experiments/animation-authoring/pink-cowboy/invisible-lasso.webp) | 640 × 640 at 40 FPS · yaw 14°, pitch 28°, FOV 19°, distance 210, target `-1.5,31,0` |
| [Overhead inspection](../../target/animation-authoring/pink-cowboy/orbit-grid.png) | Authored poses with sticks and markers · yaw 0°, pitch 85°, FOV 22°, distance 130, target `-2,48,0` |

The contact sheet and timed preview use different cameras and sample times. Compare like with like. The [authoring experiment](plan_experimental_animation_authoring.md) keeps inputs under `experiments/` and rebuildable evidence under `target/`. Both are ignored. Preserve the original XML locally and verify its SHA-256 before reproducing the case. If missing, recover the original before claiming a matched reproduction.

```text
XML     0EEE3D4FD002EBAC50211A49694CD7048FBEBADCE7B612C67769A296D66F8F06
Model   FA18D6F432ACAF5DD2C67B44461D52CB710C64E61C770C047479F69D628BE21D
```

### Preliminary leads to verify

- The right upper arm (stick 12, particles 2 → 4) and forearm (stick 13, particles 4 → 6) appear to use stick 6 (midspine → right shoulder) as their roll reference.
- An initial calculation from the XML suggests that from 0.725 to 0.750 seconds and again from 0.750 to 0.775 seconds, the forearm swings about 8° but rolls roughly 45–47° per frame. These are estimates from projected axes. Confirm them against the actual runtime matrices and visible voxels.
- A nearly parallel reference can leave a small perpendicular component whose **direction** changes rapidly after normalisation. This could happen without entering `stable_perpendicular`. Check reference conditioning and actual fallback use separately.

## Stage 1 — Discover what OGRE and RWR provide

- [x] Identify the supplied source release and check the installed game's version metadata.
- [x] Trace OGRE's standard animation, bind transforms, bone matrices and point rendering. Locate the separate shortest-arc helper.
- [x] Follow the vanilla soldier material through its program declaration to the vertex shader. Separate active definitions from commented examples.
- [x] Record source locations and distinguish confirmed engine behaviour, game asset declarations and open hypotheses.

### Source provenance · 15 December 2026

The user supplied `C:\Users\david\projects\libs\OGRE_SRC\ogre_src_v1-7-4`. Under `OgreMain`, `include/OgrePrerequisites.h:56–60` identifies **OGRE 1.7.4 “Cthugha”**. The separate SDK at `C:\Users\david\projects\ogre\OgreSDK_vc10_v1-7-4` provides matching headers. The installed `OgreMain.dll` reports blank file and product versions. Its exact build and any game-specific changes remain unverified.

### Confirmed in OGRE's standard skeletal animation path

The key distinction is **where the orientation comes from**. OGRE's standard transform tracks already have a quaternion at each key. The cowboy XML supplies particle positions. Interpolating rotations and inferring a rotation from two points are different problems.

| Question | Source under `OgreMain/src/` | Finding |
| --- | --- | --- |
| What starts an update? | `OgreEntity.cpp:1154`, `OgreSkeleton.cpp:207`, `OgreAnimation.cpp:343` | The entity can apply enabled animation states before caching matrices. Each skeletal track targets a bone by handle. |
| What does a track sample? | `OgreKeyFrame.cpp:99`, `OgreAnimationTrack.cpp:378,478`, `OgreQuaternion.cpp:424,593` | A transform key stores translation, rotation and scale. With linear track interpolation, OGRE uses normalised linear interpolation (NLERP) or spherical interpolation (SLERP) for rotation. It then applies the weighted transform to the node. |
| How does a bone inherit rotation? | `OgreSkeletonInstance.cpp:111,142`, `OgreNode.cpp:240` | Skeleton instances clone the bone hierarchy. When orientation inheritance is enabled, a node combines its parent's derived orientation with its local orientation. |
| What reaches the mesh? | `OgreSkeleton.cpp:270,459,641`, `OgreBone.cpp:70,95` | OGRE records the inverse bind components, updates derived transforms and calls `Bone::_getOffsetTransform` per bone. With unit scale, the rotation is the current derived orientation times the inverse bind orientation. Translation accounts for the bind pivot. |

Two other OGRE capabilities are relevant to the comparison.

- **Direction alignment.** `include/OgreVector3.h:649` implements `getRotationTo` using the shortest arc. Near opposite directions it uses a supplied fallback axis or constructs one. The standard track path above interpolates stored rotations. We found no call to this helper in that path.
- **Point rendering.** `include/OgrePass.h:425–430` describes point sprites for point lists. `src/OgreBillboardSet.cpp:680,1474` shows one way OGRE can submit a point list. The material setting alone cannot identify which class submitted RWR's geometry.

### Confirmed in the installed RWR assets

Read these files relative to `RunningWithRifles/media/packages/vanilla/materials/`.

| Source | Evidence |
| --- | --- |
| `soldier_3dpixel.material:125–180` | The `HighDetailHWSkin` technique declares separate outline and basic passes with point sprites enabled. The basic pass references `SoldierSkinVP` and binds `viewProj`. A comment says RWR supplies 17 bone matrix parameters programmatically. |
| `soldier_skin.program:2–17` | Both delegates of `SoldierSkinVP` select `soldier_skin_vp` in `soldier_skin.cg`. |
| `soldier_skin.cg:46–66` | The active vertex function uses `u` from `TEXCOORD0` to select `matrices[u]`. The clip position is `viewProj × matrices[u] × position`. The earlier integrated-outline example is commented out. |

**Unknown** — These assets establish the shader interface. They leave open how RWR converts particle positions to matrices, which coordinate space the input points occupy, and which technique runs for a given game configuration. The shader cannot tell us whether RWR uses OGRE tracks, manual bone control or directly supplied transforms.

### RWR imports reported by the user

The user reports that RWR imports the following OGRE symbols. The source references establish what each can do. The link to the soldier renderer remains unverified.

| Reported import | Meaning for this investigation |
| --- | --- |
| `Vector3::getRotationTo` | Strongest lead for a direct stick rotation. It can align a bind direction with a posed direction using only those two vectors. Other uses include camera and scene-node alignment (`OgreCamera.cpp:207,376`, `OgreSceneNode.cpp:561,582`). |
| `AnimableObject` and `AnimableValue` | Generic interfaces for properties such as vectors, quaternions and colours. Numeric animation tracks can drive them (`OgreAnimable.h:71,237`, `OgreAnimationTrack.cpp:319`). Even a generic `MovableObject` inherits `AnimableObject` (`OgreMovableObject.h:59`). |
| `AnimationState` | Stores playback state including time, weight and enablement (`OgreAnimationState.h:52`). It does not specify how a stick's orientation is calculated. |

**Working hypothesis** — RWR could rotate each stick's voxel cloud directly from its bind direction to its current direction, without consulting a neighbouring stick. If that explains the cowboy's arm, both shortest-arc methods should reduce the same roll spike while preserving the sampled joint motion. A smoother result alone cannot identify the algorithm RWR uses.

**Checkpoint A — Direction agreed.** Check related imports next, then establish the baseline and prioritise the three-way comparison below. Keep visual fidelity to RWR and motion continuity as separate findings. Defer any trade-off between them until there is comparative evidence.

## Stage 2 — Check related imports and trace the transform

### 2a · Narrow down the possible RWR paths

- [ ] Review the available RWR import listing for `Ogre::Matrix4::makeTransform`, `Ogre::Bone`, `Ogre::Skeleton` and `Ogre::SkeletonInstance`. Record the game build, module, exact methods and source of the report. Distinguish present, absent from the listing and unavailable for review.
- [ ] Compare the evidence for direct matrix construction (`OgreMatrix4.cpp:202`), manual bone control (`OgreBone.cpp:85`) and standard skeletal tracks. An import can serve unrelated systems, and inline calls can leave no import. If the listing is incomplete, record the uncertainty and continue with the measurable comparison.

### 2b · Trace animatrwr's transformations

For a rest-space point `p`, let `a₀` be the stick's bind pivot and `a` its posed pivot. The unit-scale mapping to check is **`p′ = a + R × (p − a₀)`**. The equivalent matrix has translation `a − R × a₀`. Keep that pivot calculation constant across the three methods. Only the choice of rotation `R` should vary.

- [ ] Compare commit `00047c4` with its parent. Determine what motivated the move from shortest-arc rotation to reference sticks and which cases the existing tests protect.
- [ ] Trace [model loading](../../crates/bevy_rwr_assets/src/model.rs), [frame construction](../../crates/bevy_rwr_assets/src/skeleton.rs), [playback and blending](../../crates/bevy_voxel_anim/src/animation.rs) and both billboard passes. Account for directed endpoints, pivot choice, inverse bind pose and rigid segment lengths.
- [ ] Explain `rest_frame`, `project_axis`, `bone_rotation`, `rotation_between_frames` and `stable_perpendicular`. Identify exactly when each fallback runs. Check whether the projection magnitude is tested before or after normalisation.
- [ ] Trace one off-axis forearm voxel numerically through the stages below. Verify bind-pose identity and show what changes if only the camera moves.
- [ ] Compare the resulting transform with OGRE's unit-scale offset transform at the same pivot. Identify where animatrwr infers the orientation that OGRE's standard track already carries. Keep differences in coordinate space separate from differences in roll.

```mermaid
flowchart LR
    Model[Model XML] --> Bind[Rest axes and inverse bind pose]
    Clip[Animation XML] --> Pose[Interpolated particles]
    Bind --> Frame[Bone rotation and pivot]
    Pose --> Frame
    Frame --> Skin[Skin matrix]
    Model --> Point[Rest centre and stick index]
    Point --> Centre[Posed voxel centre]
    Skin --> Centre
    Centre --> World[World centre]
    World --> Quad[Main and outline quads]
    Camera[Camera right and up] --> Quad
```

## Stage 3 — Reproduce and isolate the anomaly

- [ ] Follow the [Photographrwr workflow](../skills/photographrwr/SKILL.md). Reproduce the reported camera first, then use the same pose times for clean, `--sticks --joint-markers` and `--sticks-only` captures. Repeat from the front, side and overhead. Keep the model, rig, clip and full geometry fixed.
- [ ] Compare authored keys, 40 FPS playback and dense samples around 0.5 and 0.75 seconds and the loop seam. At 40 FPS, inspect frames `0030`–`0032` around 0.75 seconds. Save commands, revision, settings and measurements under `target/bone-rotation/`.
- [ ] Record stick lengths, reference index, raw and relative perpendicular projection lengths, fallback branch, angular changes and displacement of identified off-axis voxels. Measure signed roll by carrying the preceding transverse axis through the shortest swing and comparing it with the new axis around the new direction. Flag ambiguous reversals separately.
- [ ] Compare particle trajectories, CPU-transformed centres and final silhouettes. Check whether shortened sticks, rigid limb endpoints, occlusion or billboard coverage explain the symptom. A smooth stick overlay alone cannot rule out roll.
- [ ] Look for equivalent events in vanilla `salute`, `running` and `still` and the [hand-authored wave](../skills/hand-author-rwr-animations/references/wave-v02.md). Record unaffected controls as well as failures.

**Checkpoint B** — Review the measured spikes and decide whether to run the three-way comparison. If the anomaly is already explained by the particle trajectories or rendering, redirect the investigation before building alternatives.

## Stage 4 — Define and validate the three rotation methods

| Method | Rotation for the same sampled stick | What it tests |
| --- | --- | --- |
| A · Current animatrwr | Use the existing `bone_rotation` with its projected reference and fallbacks unchanged. | Establish when the neighbouring reference contributes roll. |
| B · Historical animatrwr | Reproduce `Quat::from_rotation_arc(rest, direction)` from `00047c4^` in the same build as A. Record the resolved `glam` version. | Isolate the effect of removing the reference stick while keeping the rest of today's renderer. |
| C · OGRE 1.7.4 | Port `Vector3::getRotationTo` from `OgreMain/include/OgreVector3.h:649` to Rust, using its default zero fallback-axis argument. | Determine whether OGRE's numerical and half-turn conventions produce a meaningful difference from B. |

- [ ] Keep experiment code under `experiments/`. Use the same directed sticks, input validation, particle samples, bind pivots and skin matrix composition for A, B and C. Preserve the current zero-length guard for all three and record when it runs.
- [ ] For C, preserve OGRE's input normalisation, identity case, near-opposite test (`dot < 1e-6 − 1`), fallback axis selection and ordinary cross-product quaternion calculation. Check the optional supplied-axis branch separately. RWR's argument choice is unknown.
- [ ] Verify C against the supplied C++ helper on identical, perpendicular, oblique, exactly opposite and nearly opposite directions on both sides of the threshold. Include a reversal along X to exercise the alternate axis. Compare transformed basis vectors so equivalent quaternions of opposite sign agree.
- [ ] Verify bind identity, pivot placement and direction alignment for each method. Report angular error near a half-turn separately. Distinguish a near-opposite bind and pose direction from a near-parallel roll reference.

## Stage 5 — Compare the three methods on identical poses

- [ ] Run A, B and C through the same isolated Photographrwr setup. First confirm that A reproduces the Stage 3 baseline. Freeze the original XML, voxel bindings, pose times, camera, point size and outline settings.
- [ ] Produce synchronised A/B/C previews and a contact sheet for the reported view. Repeat the 40 FPS measurements for sticks 12 and 13 around 0.5 seconds, frames `0030`–`0032` and the loop seam. Report peak signed roll, swing, off-axis displacement and visible artefacts for each method.
- [ ] Compare A with B to isolate reference-driven roll. Compare B with C to isolate shortest-arc implementation differences. If B and C agree on the cowboy, use the synthetic reversal cases to explain any differences without claiming a visual advantage.
- [ ] Repeat on the unaffected controls. If comparable RWR footage is available, use a shared vanilla clip and track an asymmetric sleeve or hand landmark relative to the elbow and wrist. Record camera and timing uncertainty separately from motion quality.

**Checkpoint C** — Review the three approaches together. Decide whether any improvement survives the controls, whether a simpler method is sufficient and whether further evidence from RWR is needed. Select a candidate for Stage 6 or revisit the alternatives below.

### Reserve options if the comparison leaves the anomaly unexplained

| Candidate | Potential benefit | Main risk or limitation |
| --- | --- | --- |
| Translation only, as a control | Isolates the contribution of all rotation | Clouds retain their bind orientation when limbs swing |
| Interpolate key orientations with NLERP or SLERP | Tests whether intermediate reference alignment causes a spike | Key poses may already contain twist. The interpolated axis may miss the sampled endpoint. Measure that error alongside roll. |
| Better reference selection | Uses a stronger anatomical cue | Switching references can cause sudden jumps |
| Weighted references | Reduces dependence on one stick | Conflicting axes may cancel |
| Anatomical joint planes | Follows the direction of a bend | Straight joints have no reliable bend plane |
| Rotation-minimising transport | Limits incidental twist between samples | History dependence, loop drift and seeking |
| Hybrid approach | Can preserve well-conditioned poses | Blending conventions and thresholds need verification |
| Approach supported by OGRE or RWR evidence | May improve fidelity | Requires evidence of the actual game path |

## Stage 6 — Verify motion and compatibility

- [ ] Repeat the reference cases across additional rigs and mirrored limbs. Include straight, reversed, nearly parallel, zero-length and isolated sticks. Check finite transforms, endpoint alignment, bind identity and off-axis continuity.
- [ ] Compare sequential playback with direct sampling at identical times. Exercise loops, reverse playback, seeking, pausing, cross-fades and different frame rates. Check repeated headless captures for determinism.
- [ ] Review the viewer, Photographrwr, animated bounds and reusable plugin behaviour. Follow the [LAB BENCH workflow](../skills/benchmark-lab-bench/SKILL.md) to measure any added per-character cost before recommending adoption.

## Stage 7 — Decide together

- [ ] Summarise evidence for retaining, simplifying or replacing the current approach. Include remaining uncertainties, regressions, performance costs and any fixture worth preserving.

**Checkpoint D** — Agree on the outcome. If a production change is justified, prepare a separate implementation breakdown with regression tests and acceptance criteria. This investigation authorises no production changes.

## Review log

| Checkpoint | Revision and evidence | Decision and changes to remaining stages |
| --- | --- | --- |
| A · OGRE and RWR discovery | `f4761ea` · OGRE source review, vanilla material chain and subsequent user-reported imports | Check related imports, trace the pivot and prioritise current rotation vs historical shortest arc vs OGRE 1.7.4. RWR's soldier-specific use remains unconfirmed. |
| B · Diagnosis | | |
| C · Experiments | | |
| D · Recommendation | | |
