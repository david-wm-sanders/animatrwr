# animatrwr — Investigate bone rotational anomalies

**Status** — Stage 2 complete · Stage 3 next · Checkpoint B follows diagnosis

The pink cowboy's raised arm appears to twist abruptly while swinging an invisible lasso. Can we explain the motion from the authored joint positions, the way we infer bone rotation, or the way the renderer draws the voxels? Establish what RWR does where the evidence permits and decide together how animatrwr should behave.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | OGRE 1.7.4 and RWR rendering evidence | Source review complete · Checkpoint A direction recorded |
| 2 | Reproduce the cowboy and run the original shortest-arc A/B comparison | Complete |
| 3 | Measure and explain the differences | Next · Checkpoint B |
| 4 | Check reversal behaviour and transform invariants | Proposed · Subject to Checkpoint B |
| 5 | Compare motion on control clips | Proposed · Checkpoint C |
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

### RWR class hierarchy reported by the user

The following runtime type information (RTTI) shows which classes share a base. The user found no separate `SkeletonAnimation` or relevant stick or particle classes in the listing. The particle results concerned emitters.

```text
class Skeleton
class Skeleton::Element
class SkeletonEntityMatrixHandler : class Skeleton::Element
class SkeletonMeshGroup
class SkeletonMeshGroup::BoneManualObjectVoxelMesh : class ManualObjectVoxelMesh, class Skeleton::Element
class SkeletonMeshGroup::CombinedBoneManualObjectVoxelMesh : class ManualObjectVoxelMesh
class SkeletonMeshGroup::CombinedBoneManualObjectVoxelMesh::Bone : class Skeleton::Element
class ManualObjectVoxelMesh
```

The matrix handler, the individual bone mesh and the combined mesh's nested bone all inherit `Skeleton::Element`. This is consistent with a game-specific skeleton feeding several consumers. The combined mesh could use the 17 matrices seen in the shader. The listing establishes neither the data passed to each element nor the rotation rule. It also shows no base for `ManualObjectVoxelMesh`, so the proposed inheritance from `Ogre::ManualObject` remains unsupported. Types missing from RTTI can still exist in the game.

**Working hypothesis** — The projected reference may amplify a small change in stick direction into a large roll. If so, restoring the original shortest arc should reduce the abrupt sleeve twist on the cowboy while leaving the sampled joints unchanged. The visual experiment can answer this question independently of how RWR computes its matrices.

**Checkpoint A — Revised direction.** Run the two-way comparison first. Defer further import research and the OGRE port. Judge visible motion and fidelity to RWR separately.

## Stage 2 — Try the original shortest arc

| Variant | Rotation applied to each sampled stick |
| --- | --- |
| A · Current baseline | Keep `bevy_rwr_assets::bone_rotation` with the projected reference and existing fallbacks. |
| B · Original shortest arc | Restore `Quat::from_rotation_arc(rest, direction)` from `0bdc751`, the parent of `00047c4`. Compute it directly from the bind and posed directions at each sample. |

- [x] Verify the reference hashes and follow the [Photographrwr workflow](../skills/photographrwr/SKILL.md). Render A first. Match the 12-pose contact sheet and the 40 FPS preview using their respective camera settings above. Record the revision, resolved `glam` version, commands and output paths under `target/bone-rotation/`.
- [x] In an isolated copy under `experiments/`, change only the rotation choice in [playback and blending](../../crates/bevy_voxel_anim/src/animation.rs) for B. Keep today's renderer, dependencies, particle interpolation, zero-length guard, bind pivots, inverse bind poses and skin matrix composition. Leave the production checkout and public API unchanged.
- [x] Render B with the same model, XML, full geometry, sample times, framing, point size and outlines. Make synchronised A/B loops and paired contact sheets. Compare the raised sleeve, elbow, hand and hat clearance at normal speed and frame by frame.
- [x] Check that the sampled particle arrays match across A and B. Use `--sticks --joint-markers` and `--sticks-only` at matched times to distinguish joint motion from the rotation of the attached voxels. Flag any mismatched inputs before interpreting the comparison.

**First deliverable** — Two labelled cowboy previews and a short account of where the original rotation improves, worsens or leaves the motion unchanged.

### Stage 2 evidence · `d42fed2`

The release build used `glam 0.33.12` and an NVIDIA GeForce RTX 5070 Ti with Vulkan. The XML and model hashes matched the reference case. All 12 authored PNGs, all 40 timed PNGs, the rebuilt contact sheet and the transparent WebP matched the original files byte for byte. Local commands and captures are under [target/bone-rotation/d42fed2/](../../target/bone-rotation/d42fed2/).

One [isolated build](../../experiments/bone-rotation/d42fed2/source/) ran both variants. `COWBOY_SHORTEST_ARC=0` selected A and `=1` selected B for all 17 sticks. A reproduced the production build’s 12 keys and 40 preview frames byte for byte. The [comparison log](../../target/bone-rotation/d42fed2/comparison.log) records identical sampled particle arrays across all five paired passes. All 40 skeleton-only frames matched exactly. Every frame showing voxels differed.

| Local comparison · A on the left, B on the right | What to inspect |
| --- | --- |
| [Reported camera at 40 FPS](../../target/bone-rotation/d42fed2/reported.webp) · [Original preview camera at 40 FPS](../../target/bone-rotation/d42fed2/preview.webp) | Whole-body motion from both angles |
| [Arm at quarter speed](../../target/bone-rotation/d42fed2/arm-slow.webp) · [Frames 0029–0033](../../target/bone-rotation/d42fed2/frames-29-33.png) | Elbow silhouette as the forearm rises |
| [Joint overlay](../../target/bone-rotation/d42fed2/overlay-pair.webp) · [12 paired poses](../../target/bone-rotation/d42fed2/poses.png) | Hand clearance and changes away from the raised arm |

**Visual findings** — In A the raised sleeve forms a sharp kink around the elbow during frames 0029–0032, clearest at 0031 (0.750 s). B keeps a smoother contour through that interval. The extended arm looks similar across the loop seam. The hand still overlaps the hat brim in both variants from the reported angle.

B also changes the shape of the raised hand, brings the free hand visually closer to the belt and changes which parts of the shirt, buckle and boots are visible. The comparison isolates a visible effect of the rotation choice. Stage 3 will measure which sticks and axes account for it. The original game's roll convention remains unknown.

## Stage 3 — Measure and explain the differences

For a rest-space point `p`, let `a₀` be the stick's bind pivot and `a` its posed pivot. The unit-scale mapping to check is **`p′ = a + R × (p − a₀)`**. The equivalent matrix has translation `a − R × a₀`. Only the rotation `R` should vary between A and B.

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

### Measure the raised arm

- [ ] Compare A and B on sticks 12 and 13 at authored keys, during 40 FPS playback and with dense samples around 0.5 and 0.75 seconds and the loop seam. At 40 FPS, inspect frames `0030`–`0032` around 0.75 seconds. Repeat suspect intervals from the front, side and overhead.
- [ ] Record stick lengths, reference index, raw and relative perpendicular projection lengths, fallback branch, angular changes and displacement of identified off-axis voxels. Measure signed roll by carrying the preceding transverse axis through the shortest swing and comparing it with the new axis around the new direction. Flag ambiguous reversals separately.
- [ ] Compare particle trajectories, CPU-transformed centres and final silhouettes. Check whether shortened sticks, rigid limb endpoints, occlusion or billboard coverage explain the symptom. A smooth stick overlay alone cannot rule out roll.
- [ ] Report peak absolute roll and its signed value, timing, swing and off-axis displacement in both variants. Check the whole loop for a new spike elsewhere. Shortest arc aligns each pose to bind independently, so it can still produce roll between successive poses.

**Checkpoint B** — Review the paired previews and measurements together. Advance B if the visible hitch improves with identical particle motion and the measurements explain why. If both variants show the hitch, investigate the authored motion, interpolation or rendering before adding another rotation method.

## Stage 4 — Check reversal behaviour and transform invariants

- [ ] Compare A and B on identical, perpendicular, oblique, exactly opposite and nearly opposite directions. Sweep through reversal from both sides. Include zero-length and isolated sticks. Compare transformed basis vectors so equivalent quaternions of opposite sign agree.
- [ ] Verify bind identity, pivot placement and direction alignment for each method. Report angular error near a half-turn separately. Distinguish a near-opposite bind and pose direction from a near-parallel roll reference.

## Stage 5 — Compare motion on control clips

- [ ] Repeat the matched A/B comparison on vanilla `salute`, `running` and `still` and the [hand-authored wave](../skills/hand-author-rwr-animations/references/wave-v02.md). Inspect both arms and any loss of useful torso, hand or foot rotation. Record unchanged clips as well as regressions.
- [ ] If comparable RWR footage is available, use a shared vanilla clip and track an asymmetric sleeve or hand landmark relative to the elbow and wrist. Record camera and timing uncertainty separately from motion quality.

**Checkpoint C** — Decide together whether the original shortest arc holds up beyond the cowboy. Select a candidate for Stage 6, retain the baseline or revisit a specific unresolved case.

### Deferred investigations

- **OGRE comparison** — Revisit `Vector3::getRotationTo` if B exposes a reversal or precision issue, or evidence links the helper to the soldier path. Compare its normalisation, near-opposite threshold and fallback axis with `glam` on the failing directions. Only port the helper if the difference warrants a rendered comparison.
- **RWR evidence** — If the matrix producer becomes important to a decision, revisit `Matrix4::makeTransform`, `Bone`, `Skeleton` and `SkeletonInstance` in any available import report or game documentation. Keep evidence about matrix construction separate from evidence about the rotation rule.

### Other options if the comparison leaves the anomaly unexplained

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
| A · OGRE and RWR discovery | `2039bf6` · OGRE source and vanilla material review, reported imports and subsequent RWR class hierarchy | Revised priority · Compare the current renderer with the original `0bdc751` shortest-arc calculation first. Defer additional import checks and the OGRE port. |
| Stage 2 · Visual review | `d42fed2` · Pink cowboy lasso A/B comparison | The user preferred the original shortest arc (variant B) for this clip. Carry that preference into Stage 3 and check other motions before deciding on a production change. |
| B · Diagnosis | | |
| C · Experiments | | |
| D · Recommendation | | |
