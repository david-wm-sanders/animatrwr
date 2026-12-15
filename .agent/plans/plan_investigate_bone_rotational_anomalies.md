# animatrwr — Investigate bone rotational anomalies

**Status** — Proposed · No stages started · Awaiting OGRE source references for Stage 1

The pink cowboy's raised arm appears to twist abruptly while swinging an invisible lasso. Can we explain the motion from the authored joint positions, the way we infer bone rotation, or the way the renderer draws the voxels? Establish what RWR does where the evidence permits and decide together how animatrwr should behave.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | OGRE 1.7.4 and RWR rendering evidence | Pending · Checkpoint A |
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
- The vanilla material and shader indicate point sprites and 17 matrix inputs. The construction of those matrices on the CPU remains an open question.

## Stage 1 — Discover what OGRE and RWR provide

- [ ] Start with the OGRE bone, skeleton and animation files supplied by the user. Record their version and provenance. The local SDK at `C:\Users\david\projects\ogre\OgreSDK_vc10_v1-7-4` also provides headers and documentation. Check the installed game's version independently where possible.
- [ ] Follow OGRE's bind transforms, bone matrix generation, quaternion operations and point rendering. Compare `Vector3::getRotationTo`, `Bone::_getOffsetTransform`, `Skeleton::_getBoneMatrices` and the point sprite path. Look for evidence of which mechanisms RWR actually invokes.
- [ ] Trace the active vanilla material pass in `media/packages/vanilla/materials/soldier_3dpixel.material` through `soldier_skin.program` to `soldier_skin.cg`. Identify who supplies the matrices, how a point selects one and where camera projection happens. Distinguish active passes from commented alternatives.
- [ ] Record each claim with a source location and classify it as confirmed OGRE behaviour, confirmed RWR behaviour, inference or unknown. A generic OGRE helper's availability alone cannot establish the game's roll convention.

**Checkpoint A** — Review the evidence together. Decide how to weigh visible RWR fidelity and smooth motion if the original calculation remains unknown. Refine the investigation before tracing or testing alternatives.

## Stage 2 — Trace animatrwr's transformations

- [ ] Compare commit `00047c4` with its parent. Determine what motivated the move from shortest-arc rotation to reference sticks and which cases the existing tests protect.
- [ ] Trace [model loading](../../crates/bevy_rwr_assets/src/model.rs), [frame construction](../../crates/bevy_rwr_assets/src/skeleton.rs), [playback and blending](../../crates/bevy_voxel_anim/src/animation.rs) and both billboard passes. Account for directed endpoints, pivot choice, inverse bind pose and rigid segment lengths.
- [ ] Explain `rest_frame`, `project_axis`, `bone_rotation`, `rotation_between_frames` and `stable_perpendicular`. Identify exactly when each fallback runs. Check whether the projection magnitude is tested before or after normalisation.
- [ ] Trace one off-axis forearm voxel numerically through the stages below. Verify bind-pose identity and show what changes if only the camera moves.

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
| Shortest arc from bind direction | Simple, deterministic swing | Ambiguous half-turn and no anatomical twist cue |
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
| A · OGRE and RWR discovery | | |
| B · Diagnosis | | |
| C · Experiments | | |
| D · Recommendation | | |
