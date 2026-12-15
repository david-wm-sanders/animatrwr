# animatrwr — Experimental animation authoring

**Status** — Proposed · Stage 1 next · All five approaches open for investigation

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

### Isolated experiment layout

Use a fresh directory per attempt. Keep regenerable images and reports under `target/animation-authoring/<experiment>/<attempt>/`. Save accepted original XML, instructions and generator inputs outside disposable build output before cleanup. Keep installed source assets local.

```text
wave/v01/
  notes.md
  packages/wave/models/soldier_animations.xml
  measurements/
  keyframes/
  front/    side/    oblique/
  overlay/  character/
  sheets/   previews/
```

For the layout above, supply `--asset-root "lab=target/animation-authoring/wave/v01/packages"`, `--package game/vanilla` and `--animations-from lab/wave`. Select the generated clip by a unique non-numeric name such as `lab_wave`. Confirm the resolved package, library and clip before judging a render. A model and an animation can have matching particle counts but different joint meanings.

If discovery cannot use a library-only package, investigate the failure and try a self-contained scratch package with a compatible local model. Consider a direct XML path option only if the existing workflow proves inadequate. Preserve ordinary CLI and package selection semantics.

## Five authoring approaches

Explore each method independently on a small task, then combine the useful parts. Keep a common output format and evaluation process so a change of method can be compared with a previous attempt.

### A · Write XML directly

Study a known pose, record the meaning of every particle and write a minimal clip with explicit coordinates. Start by moving one hand while keeping the shoulder and torso stable. Preserve shared joints, auxiliary particles and source order.

- **Why try it** — Fastest way to test understanding of the file format and the skeleton. Gives a baseline for the cost of making a small edit.
- **Watch for** — Index mistakes, inconsistent limb lengths and large coordinate edits for a modest change in intent.
- **Trial** — Reproduce a reference pose, then author an original asymmetric pose and the first wave by hand. Count corrections and record what was hard to express.

### B · Generate poses procedurally

Define a model-specific map from named body regions to particle indices and connected sticks. Derive local axes and rest lengths from the model. Apply rotations around shared joints, propagating changes to the intended chain. Convert the result back into the complete ordered position array.

- **Why try it** — Makes requests such as “raise the elbow a little” reproducible while preserving proportions. A promising basis for reusable authoring tools.
- **Watch for** — The stick graph may include shared constraints and reference directions. Verify each assumed parent, pivot and bend plane before treating it as a conventional joint hierarchy.
- **Trial** — Recreate the wave from A using named operations. Change its amplitude and mirror it. Check that the free arm, head and feet remain stable.

### C · Remix existing motion

Extract poses or short motion fragments from compatible reference clips. Explore mirroring, retiming, body-region masks, blending, exaggeration, phase offsets and additive motion. Align local axes, root position and foot contacts before combining fragments. Record the source clip and time range for each contribution.

- **Why try it** — Existing clips demonstrate how the RWR skeleton behaves and can supply useful weight shifts or secondary movement.
- **Watch for** — A shoulder or pelvis can belong to both regions. Assign shared particles once and reconcile adjacent chains. Check for mismatched timing, sudden twists and inherited root drift.
- **Trial** — Combine an original upper-body gesture with a reference lower-body rhythm. Compare it with a manually authored version at the same tempo. Keep derived studies separate from wholly original outputs.

### D · Solve contact and reach with inverse kinematics

Express a pose through targets such as a planted foot, a raised knee or a hand above the head. Start with an analytical two-segment solve for an arm or leg and a bend direction. Compare with FABRIK for longer chains or multiple connected adjustments. Preserve the prior bend direction near full extension and report unreachable targets.

- **Why try it** — Direct control over contacts, reach and foot sliding. Especially useful when the torso moves independently of the feet.
- **Watch for** — Elbow or knee flips, competing constraints, accidental stretching and changes to the opposite leg when adjusting the pelvis.
- **Trial** — Move the pelvis through a weight shift while keeping one foot planted. Compare contact drift, reach error and visual quality with B. Repeat with a deliberately unreachable target.

### E · Reconstruct poses from visual references

Start with a supplied image or an original sketch. Mark visible joints, identify the body's left and right, estimate camera direction and annotate occluded landmarks. Map the landmarks onto the measured RWR proportions. Try plausible depth alternatives and reproject each result into the reference view.

- **Why try it** — Allows a gesture or silhouette to guide the result even when a written prompt is ambiguous.
- **Watch for** — A single view cannot determine depth uniquely. A convincing frontal match can hide a backwards elbow or collapsed stance. Record inferred positions and inspect a second view.
- **Trial** — Start with a rendered reference whose underlying pose can be withheld until evaluation. Then try a user-supplied reference, followed by multiple views or consecutive poses. Compare manual landmarks with automated estimation later if repeated annotation becomes expensive.

## Choreography as an intermediate description

Explore a small editable description once the first hand-authored clips reveal which operations recur. Keep the creative intent alongside the generated positions. This illustrative sketch describes a four-beat loop at 120 BPM. It is an experiment in expressing movement, with no parser or public format committed yet.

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

## Inspection and measurement

### Visual review

| Evidence | Question |
| --- | --- |
| Front and side `--sticks-only --joint-markers` | Are left and right correct? Do limbs bend in the intended plane? |
| Three-quarter and overhead views | Do depth, foot placement, balance and torso rotation make sense? |
| `--sticks --joint-markers` over the model | Do the joints align with the voxels? Do reference directions cause unexpected twisting? |
| Full character without overlays | Is the action readable at normal size and speed? Does the silhouette survive a change of model? |
| Matched contact sheets | Which pose first diverges from the intended movement? Did the revision fix it without disturbing the neighbours? |
| Fixed-rate preview over several cycles | Are the beat, weight transfer, holds and loop boundary convincing? |

Use `--sequence` to inspect authored keys and `--sequence --fps 30` to inspect playback including clip speed. Match the converter's frame rate. Playing unevenly spaced authored keys at equal intervals distorts the rhythm. For comparisons, lock resolution, target, distance, field of view and camera angles after fitting both candidates. Avoid per-pose recentering that hides root motion.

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

- [ ] **Stage 1 — Map the skeleton and timing** — Annotated particle and stick map for one vanilla model, axes, units, reference directions, loop rules and measurements from `still`, a moving loop and a one-shot.
- [ ] **Stage 2 — Reproduce a known pose with direct XML** — Reloaded coordinates agree with the source pose. Matching cameras show the same skeleton and skin. Scratch package selection is confirmed.
- [ ] **Stage 3 — Create an original static pose** — A clear one-handed greeting from text, with a recorded visual diagnosis and revision. **Checkpoint A**
- [ ] **Stage 4 — Animate a wave** — Anticipation, lift, wave and recovery read clearly. The non-looping clip holds its final pose. Review keys and intermediate samples.
- [ ] **Stage 5 — Create a simple loop** — A repeating weight shift survives several cycles without a visible hitch or unintentional foot drift. Save contact sheets and a timed preview. **Checkpoint B**
- [ ] **Stage 6 — Compare procedural poses, remixing and IK** — Repeat the wave and weight shift with procedural operations, motion reuse and contact solving. Record where each helped, failed or added unnecessary complexity.
- [ ] **Stage 7 — Reconstruct a reference pose** — Compare projected landmarks and silhouette against the reference. Inspect depth in another view and document uncertainty. **Checkpoint C**
- [ ] **Stage 8 — Author a dance from a prompt** — Attempt the two-second running man loop, then request one specific creative revision. Review a second compatible model, normal-speed playback and the seam. **Checkpoint D**
- [ ] **Stage 9 — Decide what to keep** — Compare effort, repeatability, correction count, motion defects and human preference. Record which techniques to combine and which to revisit. **Checkpoint E**

At each checkpoint, present the brief, original attempt, strongest revision, unresolved issues and paths to the evidence. Ask for a judgement on readability and style before treating the result as accepted. A valid file and smooth numbers alone cannot establish that the movement looks like the requested dance.

## What might become permanent

Start with isolated scripts and small fixtures. Keep generation independent of Bevy wherever practical. Reuse `rwr_data` for parsing and validation and the existing playback implementation as the reference for sampling. Keep Photographrwr responsible for rendering.

If several experiments reuse the same operations, evaluate a separate `rwr_anim_authoring` crate for pose maps, constraints, choreography and XML writing. Consider a dedicated authoring skill once the steps are repeatable. Document the model-specific assumptions, successful prompts, camera settings, common defects and examples of effective corrections. Defer new workspace members, CLI options and a permanent choreography format until the experiments justify them.

## Review log

| Checkpoint | Revision and evidence | Findings and decision |
| --- | --- | --- |
| A · Original pose | | |
| B · Motion and looping | | |
| C · Reference reconstruction | | |
| D · Prompt-driven dance | | |
| E · Reusable tools | | |
