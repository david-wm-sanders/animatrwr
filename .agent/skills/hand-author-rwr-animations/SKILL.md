---
name: hand-author-rwr-animations
description: Hand-write original RWR poses and animation XML from a brief or pose references, check the target skeleton, and refine motion with Photographrwr renders. Use for creating or revising particle keyframes in soldier_animations.xml. For exporting existing clips, use photographrwr.
---

# Hand-author RWR animations

Write the joint positions yourself. Use the target model for proportions, imagine the gesture in three dimensions, then let the renders guide the next edit. Arithmetic, validators and capture tools can check your work. Leave pose generation and IK solvers out of this technique.

![Wave v02, a two-second right-handed greeting rendered on transparency](assets/wave-v02.webp)

[Open the single-play WebP](assets/wave-v02.webp) to replay it. The [worked example](references/wave-v02.md) includes all 36 keys, the timing choices and a way to reproduce this result from the skill alone.

## 1. Establish the rig and the gesture

1. Identify the model, its package and the intended action. Decide which side leads, where the weight sits, which contacts stay fixed, and what a viewer should recognise in silhouette. For an image reference, separate visible landmarks from guesses about depth.
2. Read the model's skeleton in file order. Map each particle ID to its **zero-based array index**. Resolve each stick's directed endpoints through that map. Check lengths, shared joints and the neighbouring sticks that control roll. Matching particle counts alone cannot prove two rigs match.
3. For `game/vanilla` → `soldier_agent_female`, use the [15-particle map, 17 sticks and coordinate guide](references/vanilla-humanoid.md). In bind pose +Y is up, +Z is forward and +X is the character's left. A right-handed wave appears on screen left from the front. Verify these conventions on other models.
4. If the pipeline or rig is unfamiliar, reproduce a known key under a fresh clip name first. We checked the arms-down opening of `salute` against the original in four views. The vanilla `still` action already turns the body and raises both arms.

## 2. Hand-write one decisive pose

Choose a stance and place the hips, spine, shoulders and head. Trace the supporting limbs to the ground. Place the active elbow in depth before choosing the hand position. Keep each shared joint consistent across all the sticks that meet there.

For the greeting, a square elbow put the hand close to the face in profile. We lifted joint 4 and moved joint 6 forwards, leaving the other 13 particles alone. The revised silhouette became the key at 0.6 seconds. See the [coordinate example](references/vanilla-humanoid.md#work-through-one-arm).

Use a fresh, local package for each attempt. Run the PowerShell examples from the repository root. Change the example names together when authoring a different clip. Keep installed assets untouched.

```powershell
$attempt = 'greeting/v01'
$library = 'greeting'
$clip = 'lab_greeting'
$root = "experiments/animation-authoring/$attempt/packages"
$file = "$root/$library/models/soldier_animations.xml"
$out = "target/animation-authoring/$attempt"
if (Test-Path -LiteralPath $file) { throw "Choose a fresh attempt before authoring $file" }
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $file) | Out-Null
```

Write UTF-8 XML at `$file`. Use the [complete example](references/wave-v02.md#complete-xml) for syntax.

- Put an `animation` inside `animations`. Set `comment` to the unique, non-numeric clip name. Start a static pose with `loop="0" end="0" speed="1"` and one `frame time="0"`.
- Every frame supplies **all** the `position` elements in model particle order, including stationary joints. Each `x`, `y` and `z` is a finite, absolute model-space coordinate. Preserve the stance when editing isolated joints.
- For motion, use increasing key times in clip seconds and set `end` to the intended clip duration. At speed 1 the clip and playback clocks agree. At other positive speeds, multiply playback seconds by `speed` before wrapping or clamping.

## 3. Get fast visual feedback

Follow the [Photographrwr skill](../photographrwr/SKILL.md) for package discovery, camera options, GPU requirements and export troubleshooting. Use its headless renderer to inspect a single changed pose before rendering the whole motion. Build the current release executable once. XML edits only require another render.

```powershell
cargo build --release --locked --bin animatrwr
if ($LASTEXITCODE) { throw 'Build failed' }
$exe = './target/release/animatrwr.exe'
$pair = @('--asset-root',"lab=$root",'--package','game/vanilla','--animations-from',"lab/$library")
& $exe --check-package @pair
$shot = $pair + @('--render','--model','soldier_agent_female','--animation',$clip,
    '--width','512','--height','512','--target','0.5,28.5,0.5','--distance','100','--fov','45')
$t = 0
& $exe @shot --time $t --sticks-only --joint-markers --output "$out/joints.png"
& $exe @shot --time $t --yaw 90 --sticks --joint-markers --output "$out/profile.png"
& $exe @shot --time $t --output "$out/character.png"
```

Check exit codes and the reported package, explicit library, clip and model. The package check covers the whole roster. Inspect any rejections and confirm the chosen model works. Use fresh output paths so a failed run cannot leave you assessing an old image.

**Open the PNGs.** A successful export says nothing about the readability of a gesture. Use the same camera for a direct skeleton, overlay and character comparison. Change one variable at a time.

| View | Yaw / pitch | Look for |
| --- | --- | --- |
| Front | 0° / 0° | Leading side, elbow clearance and silhouette |
| Side | 90° / 0° | Hand depth, knee bend and apparent limb shortening from perspective |
| Oblique | 45° / 30° | Torso twist, occlusion and readability on the voxel model |
| Near overhead | 0° / 85° | Foot placement, reach and depth across the shoulders |

These camera settings suit the example rig. If a new motion clips, omit the target and distance overrides to fit the sequence, then choose fixed framing that covers both revisions. Record the frame, visual defect, affected joints and intended correction. Save the revision separately and inspect the same views again.

## 4. Turn the pose into movement

- **Block the beats.** For the wave, a nod and backswing anticipate the lift. The forearm swings forwards, rises to the chosen pose, sweeps twice and settles. The second sweep is smaller. During recovery the elbow drops first and the hand follows.
- **Shape the arc.** Playback interpolates positions along straight segments. If a hand travels around an elbow, place passing keys along the arc. Reduce travel per second near reversals to ease into them. Keep intentional support contacts fixed. Use a small head or free-arm response where it helps the action.
- **Inspect between keys.** Compare the 3D distance between endpoints with the bind length. A stick can collapse between two good poses while the rigid voxel arm keeps its length. Check the [measured examples](references/vanilla-humanoid.md#diagnose-shortening) before diagnosing a camera effect or changing the renderer.

```powershell
& $exe @shot --sequence --sticks --joint-markers --output "$out/keys"
& $exe @shot --sequence --fps 30 --sticks-only --joint-markers --output "$out/skeleton"
& $exe @shot --sequence --fps 30 --output "$out/front"
& .\scripts\Convert-Sequence.ps1 -InputDir "$out/front" -Output "$out/preview.webp" -Fps 30 -Loop 1
```

Use the key export to inspect poses. Use the fixed-rate sequence to judge timing. Open frames before, during and after each reversal. In an ordinary 30 FPS sequence, PNG `0019` samples 0.6 seconds because numbering starts at one. Photographrwr exports the final pose of a one-shot once, so a long final hold may need separate verification with `--time` at and beyond the end.

For a loop, compare position and travel direction across the seam and inspect several cycles. Check foot drift during planted intervals. The worked wave is a one-shot. Repeating a preview alone does not verify looping in the viewer.

Deliver the XML, a timed preview and a short account of what changed, what you checked and any remaining concerns. Keep source attempts under `experiments/` and rebuildable captures under `target/` during development. Both directories are ignored. Include any requested durable deliverables explicitly when sharing the work.
