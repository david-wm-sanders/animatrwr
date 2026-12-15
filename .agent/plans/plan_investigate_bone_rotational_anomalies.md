# animatrwr — Investigate bone rotational anomalies

**Status** — Stage 1 source review recorded · Checkpoint A open · RWR's roll calculation remains unknown

The pink cowboy's raised arm appears to twist abruptly while swinging an invisible lasso. Can we explain the motion from the authored joint positions, the way we infer bone rotation, or the way the renderer draws the voxels? Establish what RWR does where the evidence permits and decide together how animatrwr should behave.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | OGRE 1.7.4 and RWR rendering evidence | Source review complete · Awaiting joint review |
| 2 | Explanation of animatrwr's transformations | Pending |
| 3 | Reproduction and diagnosis | Pending · Checkpoint B |
| 4 | Comparison of rotation strategies | Provisional |
| 5 | Isolated A/B experiments | Provisional · Checkpoint C |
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

### Avenues for joint review

| Avenue | What would distinguish it? |
| --- | --- |
| Trace the matrix producer | If game-side source or documentation becomes available, follow the 17 parameters back to their producer. Look for authored or derived quaternions, manual bone updates or direct matrix construction. OGRE permits manual control (`OgreBone.cpp:85`) and custom track sampling (`OgreAnimationTrack.cpp:382`). Their use by RWR is unconfirmed. |
| Compare visible motion in RWR | Choose a shared vanilla clip with an asymmetric sleeve or hand. Match pose, camera and model as closely as possible. Track an off-axis colour landmark relative to the elbow and wrist. Record timing or perspective uncertainty. The custom lasso is a local diagnostic case. |
| Isolate direction from roll | Compare the current projected reference with shortest-arc swing on identical sampled particles. Include the pre-`00047c4` approach and check the reversal convention against OGRE's helper. A similar picture supports a candidate without proving its provenance. |
| Isolate interpolation order | Compare deriving orientation after particle interpolation with interpolating orientations derived at the keys. Check exact keys separately from intermediate samples. A twist already present at a key needs a different explanation from one introduced between keys. |

**Checkpoint A — Awaiting joint review.** Decide whether to seek more RWR evidence first or proceed with animatrwr's measurable behaviour. If the original roll convention remains unknown, agree how to weigh visible game fidelity against smooth motion. Select the comparisons to carry forward before starting Stage 2.

## Stage 2 — Trace animatrwr's transformations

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

**Checkpoint B** — Agree which observations the proposed cause explains. Decide whether to pursue rotation experiments, investigate another part of the pipeline or stop.

## Stage 4 — Compare candidate strategies

- [ ] Revise this shortlist using the diagnosis. For each retained candidate, state what should improve, what could regress and how to distinguish the two.

| Candidate | Potential benefit | Main risk or limitation |
| --- | --- | --- |
| Current projected reference | Preserves roll informed by nearby anatomy | Poor conditioning near parallel alignment |
| Translation only, as a control | Isolates the contribution of all rotation | Clouds retain their bind orientation when limbs swing |
| Shortest arc from bind direction | Tests swing alone against the historical implementation and OGRE's `getRotationTo` | Ambiguous half-turn and no anatomical twist cue |
| Interpolate key orientations with NLERP or SLERP | Tests whether intermediate reference alignment causes a spike | Key poses may already contain twist. The interpolated axis may miss the sampled endpoint. Measure that error alongside roll. |
| Better reference selection | Uses a stronger anatomical cue | Switching references can cause sudden jumps |
| Weighted references | Reduces dependence on one stick | Conflicting axes may cancel |
| Anatomical joint planes | Follows the direction of a bend | Straight joints have no reliable bend plane |
| Rotation-minimising transport | Limits incidental twist between samples | History dependence, loop drift and seeking |
| Hybrid approach | Can preserve well-conditioned poses | Blending conventions and thresholds need verification |
| Approach supported by OGRE or RWR evidence | May improve fidelity | Requires evidence of the actual game path |

## Stage 5 — Run isolated A/B experiments

- [ ] Prototype only the agreed candidates under `experiments/`. Retain the unchanged production implementation as the baseline. Vary one rotation decision at a time.
- [ ] Use matched Photographrwr captures, synchronised previews and motion traces. Compare the problematic intervals and unaffected controls against the Checkpoint A priorities. Keep the authored animation and model unchanged.

**Checkpoint C** — Review comparisons together. Select a candidate for wider verification only if the evidence supports it.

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
| A · OGRE and RWR discovery | `4cec5f2` · OGRE 1.7.4 source and installed vanilla material chain reviewed | Open · Choose the next evidence source and comparison priorities together |
| B · Diagnosis | | |
| C · Experiments | | |
| D · Recommendation | | |
