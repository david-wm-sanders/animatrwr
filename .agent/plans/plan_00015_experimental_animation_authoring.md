# animatrwr — Experimental animation authoring

**Status** — Stage 4 complete · Stage 5 next · Checkpoint B follows the looping experiment

Can an agent take a description such as “do the running man for two seconds” or a set of pose references, author an original RWR animation, inspect its own work with Photographrwr and improve it? Start with one pose and build towards a recognisable dance. Keep the first attempts so we can see what the feedback actually changed.

## Research questions

1. How much can an agent achieve by writing particle positions directly after studying a few existing clips?
2. Which defects become visible in a skeleton, which need a voxel model and which are easier to measure numerically?
3. Which combination of procedural posing, existing motion, inverse kinematics and image references gives the best control for the least authoring effort?

**First deliverable** — A standalone, reloadable `soldier_animations.xml` with one original pose, its authoring notes and a matched set of before and after renders. The longer-term deliverable is a repeatable way to create, revise and review original clips. Loading a clip in animatrwr establishes compatibility with this viewer. Testing it inside RWR is a separate investigation.

## Author, inspect and revise

```mermaid
flowchart TD
    Prompt[Prompt or pose references] --> Intent[Describe beats, contacts and key poses]
    Library[Model skeleton and reference clips] --> Map[Map particles and measure motion]
    Map --> Draft[Author candidate poses]
    Intent --> Draft
    Draft --> XML[Write an isolated animation library]
    XML --> Check{Valid for this model?}
    Check -->|No| Draft
    Check -->|Yes| Inspect[Measure motion and render sticks with joint markers]
    Inspect --> Compare[Compare poses, timing and silhouettes]
    Compare -->|Pose or timing defect| Revise[Record a diagnosis and change one thing]
    Revise --> Draft
    Compare -->|Looks plausible| Skin[Review overlay and full voxel playback]
    Skin -->|Twist, clipping or poor readability| Revise
    Skin -->|Ready| Review[Human review of the original brief and result]
```

For each attempt, record the intended change, the affected particles and times, and what would count as an improvement. Render just the affected poses first. Recheck the complete motion and loop seam before accepting a revision. If two successive edits fail to address the same defect, keep the best version and revisit the pose mapping, camera or authoring method.

## What the repository already provides

| Existing capability | Implication for the experiment |
| --- | --- |
| [Source XML types](../../crates/rwr_data/src/xml.rs) and [animation validation](../../crates/rwr_data/src/animation.rs) | Each animation has a comment, loop flag, end time, speed and timed frames. Each frame holds ordered XYZ positions. Read back every generated file and compare it with the intended data. |
| [Playback and skinning](../../crates/bevy_voxel_anim/src/animation.rs) | Playback interpolates particle positions, then derives rigid bone transforms. Reference sticks can affect rotation. Inspect intermediate poses and twist even when both key poses look correct. |
| [Skeleton geometry](../../src/plugins/skeleton.rs) and [Photographrwr sticks](../../src/plugins/photographrwr/sticks.rs) | Inspect the evaluated particle positions with coloured sticks and shaded joint markers. Use the same camera for skeleton, overlay and final model. |
| [Custom package roots and animation pairing](../../README.md#packages-and-workshop) | Try a generated animation-only package paired with an installed model first. No changes to the game, Workshop, bundled fixtures or normal viewer defaults. |
| [Sequence conversion](../../scripts/Convert-Sequence.ps1) | Turn fixed-rate PNGs into an animated WebP or MP4 for human review. Keep the individual PNGs for frame-level comparisons. |

## Proposed local workspace under `experiments/`

At the start of Stage 1, add `/experiments/` to the root [`.gitignore`](../../.gitignore) and create `experiments/animation-authoring/` locally. The root directory can host other experiments later. Check that Git ignores a sample input with `git check-ignore -v experiments/animation-authoring/wave/v01/notes.md`. Keep early scripts, reference material, rig maps and generated libraries here so ordinary Cargo cleanup leaves the work intact.

```text
experiments/animation-authoring/
  tools/                           # Prototype generators, solvers and inspectors
  rigs/                            # Particle maps and coordinate conventions
  references/                      # Local pose references and annotations
  wave/v01/
    notes.md                       # Brief, method, settings and observations
    choreography.toml             # Optional once the format experiment begins
    packages/wave/models/soldier_animations.xml
  wave/v02/                        # Next revision, preserving the first attempt

target/animation-authoring/wave/v01/
  measurements/  keyframes/
  front/  side/  oblique/  overlay/  character/
  sheets/  previews/
```

Keep reproducible reports and renders under `target/` using the same experiment and attempt names. Save the inputs, tool version and exact render settings needed to rebuild them in each attempt's notes. Ignored files are local to one checkout. Back up valuable originals separately before discarding a checkout or cleaning ignored files.

For the layout above, supply `--asset-root "lab=experiments/animation-authoring/wave/v01/packages"`, `--package game/vanilla` and `--animations-from lab/wave`. Select the generated clip by a unique non-numeric name such as `lab_wave`. Confirm the resolved package, library and clip before judging a render. A model and an animation can have matching particle counts but different joint meanings.

If discovery cannot use a library-only package, investigate the failure and try a self-contained scratch package with a compatible local model. Consider a direct XML path option only if the existing workflow proves inadequate. Preserve ordinary CLI and package selection semantics.

## Five authoring approaches

Explore each method independently on a small task, then combine the useful parts. Keep a common output format and evaluation process so a change of method can be compared with a previous attempt.

### A · Write XML directly

Study a known pose, record the meaning of every particle and write a minimal clip with explicit coordinates. Start by moving one hand while keeping the shoulder and torso stable. Preserve shared joints, auxiliary particles and source order.

- **Pros** — Minimal setup. Every number can be compared directly with a known frame. A single deliberately moved particle can confirm the index map and axis directions.
- **Cons** — A small change in intent can require editing several particles across many frames. Index mistakes, limb stretching and inconsistent left/right edits become harder to spot as the clip grows.
- **Trial** — Reproduce a reference pose, then author an original asymmetric pose and the first wave by hand. Count corrections and record what was hard to express.

### B · Generate poses procedurally

Define a model-specific map from named body regions to particle indices and connected sticks. Derive local axes and rest lengths from the model. Apply rotations around shared joints, propagating changes to the intended chain. Convert the result back into the complete ordered position array.

An example of the Rust authoring API we could try in `experiments/` follows. These calls are pseudocode. Angles are in degrees and sides refer to the character's own left and right.

```rust
pose.rotate_torso(15.0);
pose.raise_arm(Left, 65.0);
pose.bend_elbow(Left, 90.0);
pose.bend_knee(Right, 35.0);
pose.plant_foot(Left);
```

Start from a measured standing pose. Rotate the torso with its attached shoulders, then pose the upper arm and forearm in their local frames. Record the left foot's starting position as a contact target. Initially measure any drift from that point. Approach D can later solve for the contact when the pelvis moves.

- **Pros** — A named gesture can be mirrored, adjusted and replayed deterministically. Rotating connected segments about the correct pivots preserves their lengths at authored keys. The same operations can serve several clips.
- **Cons** — Each rig needs verified pivots, local axes and bend planes. Shared particles and reference directions complicate the hierarchy. Operation order can change the result, and rotating joints alone cannot guarantee planted contacts between keys.
- **Trial** — Recreate the wave from A using named operations. Change its amplitude and mirror it. Check that the free arm, head and feet remain stable.

### C · Remix existing motion

Extract poses or short motion fragments from compatible reference clips. Explore mirroring, retiming, body-region masks, blending, exaggeration, phase offsets and additive motion. Align local axes, root position and foot contacts before combining fragments. Record the source clip and time range for each contribution.

- **Pros** — A proven weight shift or arm swing supplies timing and secondary movement that can be difficult to invent from static poses. Reusing the same fragment makes it easy to compare gestures over a common rhythm.
- **Cons** — Combining clips can inherit root drift or bring the feet down on different beats. A shoulder or pelvis may belong to both regions. Assign shared particles once, reconcile adjacent chains and check for sudden twists. Reproducing a derived study also requires access to its source clips.
- **Trial** — Combine an original upper-body gesture with a reference lower-body rhythm. Compare it with a manually authored version at the same tempo. Keep derived studies separate from wholly original outputs.

### D · Solve contact and reach with inverse kinematics

Express a pose through targets such as a planted foot, a raised knee or a hand above the head. Start with an analytical two-segment solve for an arm or leg and a bend direction. Compare with FABRIK for longer chains or multiple connected adjustments. Preserve the prior bend direction near full extension and report unreachable targets.

- **Pros** — A hand or foot target stays meaningful while the torso moves. Contact drift and reach error are directly measurable. A two-segment solve gives a small, testable starting point.
- **Cons** — Several poses can reach the same target. Without a stable bend direction, elbows or knees can flip. Conflicting contacts may require a pelvis adjustment that disturbs the opposite leg. A solver can satisfy the target and still produce an awkward silhouette.
- **Trial** — Move the pelvis through a weight shift while keeping one foot planted. Compare contact drift, reach error and visual quality with B. Repeat with a deliberately unreachable target.

### E · Reconstruct poses from visual references

Start with a supplied image or an original sketch. Mark visible joints, identify the body's left and right, estimate camera direction and annotate occluded landmarks. Map the landmarks onto the measured RWR proportions. Try plausible depth alternatives and reproject each result into the reference view.

- **Pros** — A reference can communicate weight, asymmetry and silhouette precisely when a prompt is ambiguous. Projected landmarks provide a repeatable way to compare revisions. Multiple angles help constrain depth.
- **Cons** — A single view can hide a backwards elbow or collapsed stance. Camera perspective, foreshortening and differences in body proportions can all look like pose errors. Record inferred landmarks and inspect another view. A still image leaves timing and transitions to the author.
- **Trial** — Start with a rendered reference whose underlying pose can be withheld until evaluation. Then try a user-supplied reference, followed by multiple views or consecutive poses. Compare manual landmarks with automated estimation later if repeated annotation becomes expensive.

## Choreography as an intermediate description

Explore a small editable `choreography.toml` once the first hand-authored clips reveal which operations recur. Keep it alongside the generated XML so a revision can change the movement and regenerate all affected frames. Compare two ways to describe the same dance before deciding whether a parser is worthwhile.

### Option 1 · Describe the gesture on each beat

This sketch describes a four-beat loop at 120 BPM. It leaves the amplitude of each gesture to the pose generator.

```toml
[animation]
name = "lab_running_man"
bpm = 120
beats = 4
loop = true

[[pose]]
beat = 0
support = "left"
lift = "right_knee"
arm_forward = "left"

[[pose]]
beat = 1
land = "right"
slide_back = "left"

[[pose]]
beat = 2
mirror_of_beat = 0

[[pose]]
beat = 3
mirror_of_beat = 1
```

At speed 1, place these poses at 0, 0.5, 1 and 1.5 seconds with a two-second loop. Allow extra preparation, passing and recovery poses between beats. Keep intentional slides distinct from planted contacts. Test whether a request such as “make the knees higher and the arms looser” can be applied without rewriting unaffected motion.

### Option 2 · Specify angles, contacts and offsets

This alternative puts the movement amounts in the file. It uses a faster half-beat pattern, repeated twice over the same two seconds. The examples are independent candidate formats.

```toml
[animation]
name = "dance_running_man"
duration = 2.0
looping = true
bpm = 120
repeat_every_beats = 2

[[pose]]
beat = 0.0
base = "standing"
left_foot = "planted"
right_knee = 60
torso_pitch = 10
left_arm_forward = 35

[[pose]]
beat = 0.5
right_foot = "planted"
left_foot_slide = -0.25
torso_pitch = 5

[[pose]]
beat = 1.0
mirror_of = 0.0

[[pose]]
beat = 1.5
mirror_of = 0.5
```

For this trial, measure angles in degrees and forward displacement in fractions of the rig's rest leg length. A slide of `-0.25` moves the foot backwards by a quarter of that length. Mirror across the character's centre plane, swapping left and right contacts as well as positions. Resolve each pose from the standing base unless it mirrors an earlier pose.

1. Convert beats to seconds with `beat × 60 / bpm` at clip speed 1. Expand the two-beat pattern to eight keys at 0.25-second intervals, ending at 1.75 seconds. Leave the closing interval for interpolation back to the first pose.
2. Expand mirrored poses into named operations from B. Apply contact constraints from D where available. Bake any extra intermediate poses needed to keep feet planted during playback.
3. Write ordered particle positions to `soldier_animations.xml`, reload and inspect the result. Photographrwr continues to consume ordinary RWR animation data.
4. Compare the two descriptions at a matched cadence by moving Option 2's keys to beats 0, 1, 2 and 3, updating mirror references and repeating every four beats. Change the knee bend from 60° to 75° and check how readily each description expresses the revision on both sides.

Gesture names keep the brief readable but rely on defaults for movement size. Explicit values make small corrections repeatable but require agreed units, axes and pose inheritance. Keep the smallest useful combination after trying both.

## Inspection and measurement

### Visual review

| Evidence | Question |
| --- | --- |
| Front and side `--skeleton only --joint-markers` | Are left and right correct? Do limbs bend in the intended plane? |
| Three-quarter and overhead views | Do depth, foot placement, balance and torso rotation make sense? |
| `--skeleton overlay --joint-markers` over the model | Do the joints align with the voxels? Do reference directions cause unexpected twisting? |
| Full character without overlays | Is the action readable at normal size and speed? Does the silhouette survive a change of model? |
| Matched contact sheets | Which pose first diverges from the intended movement? Did the revision fix it without disturbing the neighbours? |
| Fixed-rate preview over several cycles | Are the beat, weight transfer, holds and loop boundary convincing? |

Use `render sequence <MODEL>` to inspect authored keys. Add `--fps 30` to inspect playback including clip speed. Match the converter's frame rate. Playing unevenly spaced authored keys at equal intervals distorts the rhythm. For comparisons, lock resolution, target, distance, field of view and camera angles after fitting both candidates. Avoid per-pose recentering that hides root motion.

Make contact sheets with times across columns and views or revisions down rows. Label frame number, playback time and beat. Include the last few samples beside the first few for loops. Inspect intermediate frames around any suspect contact. If needed, explore onion skins, particle trails, a ground grid, foot contact indicators, joint labels, side-by-side references and stretch highlighting. Prefer composing diagnostics from existing exports before adding renderer features.

### Numerical review

Separate invalid output from motion that warrants a closer look. Measure both authored poses and interpolated samples. Establish typical ranges from compatible clips in the same movement family before proposing thresholds.

| Check | Evidence and response |
| --- | --- |
| File and rig integrity | Reject empty clips, invalid timing, non-finite coordinates, wrong particle counts, incorrect ordering against the recorded map and unusable stick endpoints. Check raw timestamps before the parser sorts them. |
| Stick length and joint angle | Report deviation from rest and reference ranges per stick. Inspect between keys where straight-line interpolation can shorten a rotating limb. |
| Speed and acceleration | Use elapsed playback time. Identify spikes by particle, frame and time. Distinguish intentional accents from unexplained jumps. |
| Contacts and ground | Measure foot height, penetration and horizontal drift during declared plants. Compare against a consistent ground estimate and exempt deliberate slides. |
| Seam and endpoints | Compare position and velocity across the wrap with neighbouring samples. Check one-shot final holds separately. Avoid a duplicated closing frame in the playback export. |
| Plausibility | Check left/right swaps, bend reversals, likely self-intersections and a rough balance estimate over the support area. Treat inferred mass and contact geometry as advisory. |

Seed a wrong particle count, a swapped joint pair, an interpolation collapse, a sliding foot and a broken seam. Record which defects the parser, diagnostics and visual review each catch. Never silently correct a creative choice just to improve a score.

## Delivery stages

### Stage 1 — Map the skeleton and timing

- [x] **1. Prepare the [local workspace](#proposed-local-workspace-under-experiments)** — Verify the root ignore rule, isolate experimental inputs and keep regenerable evidence under `target/`.
- [x] **2. Build the inspector** — Use a standalone Rust tool with the existing data, Bevy asset and animation libraries. Recover original particle names and emit JSON and Markdown.
- [x] **3. Map the skeleton** — Label the 15 particles and 17 directed sticks of vanilla `soldier_agent_female`. Record IDs, animation indices, mirror pairs, connectivity, lengths, rotation axes and reference sticks. Draw a numbered diagram.
- [x] **4. Establish coordinates** — Check axes, ground, proportions, hip midpoint, bind pose versus `still` and the effect of reference sticks on roll.
- [x] **5. Measure timing** — Compare authored and interpolated samples at 30 FPS for `still`, `running` and `salute`. Record motion, stick-length changes, the loop seam and the one-shot hold.
- [x] **6. Review captures** — Compare 512 × 512 front, side, oblique and overhead Photographrwr skeletons, overlays and full characters against the measured poses.
- [x] **7. Consolidate and verify** — Regenerate the reports, record evidence and findings here and check that the application and Cargo workspace are unchanged. Stop for review before Stage 2.

#### Stage 1 results · based on `34dfc6c`

**Complete** — The local inspector reads the installed `game/vanilla` model and animation library through the existing Rust crates. All 556 clips match the reference model's frame size. The agent has 15 named particles, 17 directed sticks and three closed triangles around the hips, shoulders and neck. Use the particle order for animation positions. XML IDs resolve the stick endpoints.

The character faces +Z in bind pose, +Y points up and +X is the character's left. Use the hip midpoint (0.5, 28.5, 0.5) as a virtual pivot. The head-to-foot joint height is 55 grid units. The bind feet are at Y = 0.5 and the lowest voxel centres at Y = 0. The `still` clip is already turned with both arms raised. The first `salute` key gives a useful arms-down reference.

| Clip | Authored keys → PNGs | Duration at authored speed | 30 Hz samples → PNGs | Largest absolute stick-length change from rest, keys → 30 Hz |
| --- | ---: | ---: | ---: | ---: |
| `still` | 1 → 1 | Static | 1 → 1 | 0.44% → 0.44% |
| `running` | 7 → 6 | 0.5625 s at 1.6× | 17 → 17 | 9.06% → 26.94% |
| `salute` | 6 → 6 | 4.5 s at 1× | 136 → 121 | 3.75% → 84.46% |

Photographrwr omits the repeated running endpoint and exports the final half-second salute hold as one pose. At 3.5 s the salute's right forearm (stick 13) measures **1.10 units** between two keys measuring **7.07** each. The hand marker approaches the elbow while the rigid voxel arm keeps its length. For the wave, check the swing between keys and try an intermediate pose along the intended arc if the segment collapses.

**Verification** — 39 headless runs at 512 × 512 produced 295 PNGs. All 2,865 calculated joint centres landed on opaque skeleton pixels. Across 52 matched skeleton, overlay and character sets, opaque skeleton pixels matched the overlay and pixels outside skeleton coverage matched the character. Inspected representative front, side, oblique and overhead views plus six additional PNGs at the two largest sampled contractions. The standalone 3.5 s salute skeleton matched frame 0106 byte-for-byte. The 17 generated rig and measurement files regenerated identically. Strict Clippy passed for the isolated inspector.

**Local evidence** — See `experiments/animation-authoring/baseline/v01/notes.md` for reproduction, `rigs/vanilla_humanoid.{json,md}` for the map and diagram and `references/` for coordinate and timing notes under the same experiment root. Renders and measurements are under `target/animation-authoring/baseline/v01/`. These directories are ignored and local to this checkout.

### Stage 2 — Reproduce a known pose with direct XML

- [x] **1. Write the pose** — Use the first vanilla `salute` key as an arms-down reference. Write its 15 ordered positions into a standalone one-frame clip named `lab_neutral`.
- [x] **2. Verify the library** — Pair `game/vanilla` with the local `lab/neutral` package. Reload the XML, compare all coordinates and evaluate the skin transforms.
- [x] **3. Compare the renders** — Match the Stage 1 cameras for the skeleton, overlay and full character. Compare decoded RGBA pixels with the original frame and inspect the results.
- [x] **4. Record the evidence** — Document the reproduction steps and any corrections. Keep the generated library and renders local.

#### Stage 2 results · based on `87f797e`

**An animation-only package works.** With `--asset-root "lab=experiments/animation-authoring/neutral/v01/packages" --package game/vanilla --animations-from lab/neutral`, the existing CLI accepted 267 of 267 vanilla model candidates structurally. All 12 captures used the explicit `lab/neutral` library and `lab_neutral` clip. This path requires no model copies or changes to discovery.

The first attempt reproduced the arms-down pose with zero coordinate corrections. All 45 position components matched the original key bit-for-bit after parsing. The evaluated 15 joints, 17 bone transforms and 17 skin matrices matched exactly. For `soldier_agent_female`, all 12 comparisons against Stage 1 frame `0001.png` had **zero changed RGBA pixels** across 3,145,728 pixels. These covered the four fixed cameras at 512 × 512 for skeletons with markers, overlays with markers and full characters.

**Local evidence** — The one-frame XML and reproduction notes are under `experiments/animation-authoring/neutral/v01/`. See `target/animation-authoring/neutral/v01/` for logs, renders and `comparison.txt`. The inspector's `verify_neutral` example compares the installed and scratch libraries directly. The isolated tools passed strict Clippy.

### Stage 3 — Create an original static pose

- [x] **1. Imagine the greeting** — Hand-write one frame for `lab_greeting`. Lift the character’s right hand beside the face, tilt the head slightly towards it and stagger the feet. Use the measured rig proportions without a generator or solver.
- [x] **2. Inspect the first attempt** — Render the skeleton, overlay and character from the four reference cameras. Look for a readable gesture, a clear face and a balanced stance.
- [x] **3. Revise by hand** — Preserve the original. Record the diagnosis, change the affected coordinates and compare the two versions with matching cameras.
- [x] **4. Checkpoint A** — Review the greeting and select the pose to carry forward.

#### Stage 3 results · based on `8e8892b`

**Brief** — A casual hello. The agent steps slightly forward with her right foot, tips her head towards her raised right hand and leaves her other arm loose. Both attempts contain a single hand-written frame at zero seconds. No pose generator or solver was used.

| Attempt | Right elbow (4) | Right hand (6) | Visual review |
| --- | --- | --- | --- |
| v01 | (−13.5, 44.35, 4.242) | (−14.5, 51.35, 4.242) | The face is clear from the front. The square elbow looks stiff and the hand nearly touches the face in profile. |
| v02 | (−12.5, 48.35, 4.859) | (−14, 54.792, 7.359) | Lifting the elbow and reaching forwards opens up the bend. The hand clears the face in profile and reaches roughly head height. Use this pose as the starting point for the wave. |

Only two of 15 positions changed in the revision. The right upper arm and forearm retain their bind lengths to within 0.001 model units in both poses. The rig ends at a single hand particle, so the silhouette and arm angle carry the greeting.

**Local evidence** — Both versions rendered successfully with the Stage 2 camera settings. All 24 logs confirmed `game/vanilla`, `lab/greeting` and `lab_greeting`. Compare `character/front.png`, `character/oblique.png` and `overlay/side.png` under `target/animation-authoring/greeting/{v01,v02}/`. The XML and notes are under `experiments/animation-authoring/greeting/{v01,v02}/`.

### Stage 4 — Animate a wave

- [x] **1. Author the one-shot** — Hand-write a two-second `lab_wave` clip with anticipation, a lift into the approved v02 greeting, two waves and a return to rest. Keep the staggered feet planted.
- [x] **2. Inspect motion** — Compare key poses and 30 FPS samples in Photographrwr. Check the arc, elbow and hand spacing, head movement, profile and both direction changes. Inspect the skeleton and full character together.
- [x] **3. Refine and verify** — Keep the first attempt. Address visible defects by hand and confirm the ending holds after two seconds. Record the results and make a timed preview.

#### Stage 4 results · based on `3c03845`

**Two-second wave** — Wrote `lab_wave` directly in XML with speed 1 and looping disabled. A small nod and backswing lead into a forward lift. At 0.6 s the agent reaches the approved greeting. She waves twice, with a smaller second sweep, then lowers her elbow and settles back into the starting stance. Both feet keep their original coordinates throughout.

| Attempt | Keys | Largest sampled shortening at 30 Hz | Observation |
| --- | ---: | ---: | --- |
| v01 | 29 | 3.65% at 0.767 s | The right forearm shortened most as the hand changed direction after the first outward sweep. |
| v02 | 36 | 2.69% at 1.167 s | Seven extra hand-written poses round out the lift and first sweep. The largest remaining change is on the second sweep. |

These measurements use linear interpolation of the XML positions against the measured bind lengths. At the revised authored keys the largest absolute length deviation was 0.23% (rounded up). The front and angled renders show the hand clearing the face. The side overlay shows why the arm looks shorter from the front when it points towards the camera.

**Verification** — Both attempts rendered with the explicit `lab/wave` library on `game/vanilla` / `soldier_agent_female`. Reviewed authored overlays and 30 FPS front, skeleton, profile and oblique samples. Front frame 0019 matched the approved static pose PNG byte-for-byte. Frame 0060 and stills at 2.0 and 2.6 s were identical. MP4 and GIF each contain 60 frames over 2.000 s. The GIF repeats for review. The three single-play WebPs each total 1,999 ms with millisecond rounding.

**Local evidence** — Both XML versions and notes live under `experiments/animation-authoring/wave/`. Review `target/animation-authoring/wave/v02/wave.mp4`, `wave.gif`, `front.webp`, `oblique.webp` or `skeleton.webp`. The first two use the dark viewer background. WebPs retain transparency.

**User review** — The user found the movement in v02 convincing. Keep this wave as the hand-authored reference for Stage 6.

### Stages 5–9

- [ ] **Stage 5 — Create a simple loop** — A repeating weight shift survives several cycles without a visible hitch or unintentional foot drift. Save contact sheets and a timed preview. **Checkpoint B**
- [ ] **Stage 6 — Compare procedural poses, remixing and IK** — Repeat the wave and weight shift with procedural operations, motion reuse and contact solving. Record where each helped, failed or added unnecessary complexity.
- [ ] **Stage 7 — Reconstruct a reference pose** — Compare projected landmarks and silhouette against the reference. Inspect depth in another view and document uncertainty. **Checkpoint C**
- [ ] **Stage 8 — Author a dance from a prompt** — Attempt the two-second running man loop. Compare both choreography sketches at the same cadence and apply one specific creative revision. Review a second compatible model, normal-speed playback and the seam. **Checkpoint D**
- [ ] **Stage 9 — Decide what to keep** — Compare effort, repeatability, correction count, motion defects and human preference. Record which techniques to combine and which to revisit. **Checkpoint E**

At each checkpoint, present the brief, original attempt, strongest revision, unresolved issues and paths to the evidence. Ask for a judgement on readability and style before treating the result as accepted. A valid file and smooth numbers alone cannot establish that the movement looks like the requested dance.

## What might become permanent

Start with isolated scripts and small fixtures. Keep generation independent of Bevy wherever practical. Reuse `rwr_data` for parsing and validation and the existing playback implementation as the reference for sampling. Keep Photographrwr responsible for rendering.

At Checkpoint E, choose individual tools or fixtures that have proved useful across attempts. Move approved work into tracked locations such as `scripts/` or a dedicated crate, add tests using original fixtures and document how to reproduce the result from a clean checkout. Verify that normal builds and tests work with `experiments/` absent. Leave discarded prototypes, local reference material and generated previews ignored.

If several experiments reuse the same operations, evaluate a separate `rwr_anim_authoring` crate for pose maps, constraints, choreography and XML writing. Consider a dedicated authoring skill once the steps are repeatable. Document the model-specific assumptions, successful prompts, camera settings, common defects and examples of effective corrections. Defer new workspace members, CLI options and a permanent choreography format until the experiments justify them.

## Review log

| Checkpoint | Revision and evidence | Findings and decision |
| --- | --- | --- |
| A · Original pose | `8e8892b` + two local greeting poses, 24 PNGs | The user liked v02 as a first attempt. Carry it forward as the raised-hand pose for Stage 4. |
| B · Motion and looping | | |
| C · Reference reconstruction | | |
| D · Prompt-driven dance | | |
| E · Reusable tools | | |
