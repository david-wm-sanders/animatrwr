---
name: hand-author-rwr-animations
description: Hand-write RWR poses and motion in soldier_animations.xml for an unchanged voxel model and skeleton. Test with Photographrwr and export with Convert-Sequence.ps1. For exporting existing clips, use photographrwr.
---

# Hand-author RWR animations

**Author only `soldier_animations.xml`.** Treat the selected model and skeleton as read-only, including any local copies. Never add, remove, move or recolour voxels, change bindings, edit the bind pose, or add or repurpose particles or sticks. Skeleton editing is outside this workflow.

Write the positions of the existing joints yourself. Test the gesture in Photographrwr, revise the animation XML and export the reviewed sequence with `Convert-Sequence.ps1`. Use arithmetic and validators to check your work. Leave pose generators and IK solvers out of this technique.

> **Cowboy lesson — mime the lasso.** An earlier attempt built a voxel rope and changed the cowboy's rig. The request was for the motion of swinging an invisible lasso. When a prop is absent, convey it through movement alone. Plant the cowboy's boots, raise the elbow, circle the hand above the hat and let the shoulders follow. Check the hand's path from above with `--skeleton overlay`, then watch the original cowboy without overlays to see whether the gesture reads.

![Wave v02, a two-second right-handed greeting rendered on transparency](assets/wave-v02.webp)

[Open the single-play WebP](assets/wave-v02.webp) to replay it. The [worked example](references/wave-v02.md) includes all 36 keys, the timing choices and a way to reproduce this result from the skill alone.

## 1. Establish the rig and the gesture

1. Identify the model, its package and the intended action. Decide which side leads, where the weight sits, which contacts stay fixed, and what a viewer should recognise in silhouette. For an image reference, separate visible landmarks from guesses about depth.
2. Read the model's skeleton in file order. Map each particle ID to its **zero-based array index**. Resolve each stick's directed endpoints through that map. Check lengths, shared joints and the neighbouring sticks that control roll. Matching particle counts alone cannot prove two rigs match.
3. For `game/vanilla` → `soldier_agent_female`, use the [15-particle map, 17 sticks and coordinate guide](references/vanilla-humanoid.md). In bind pose +Y is up, +Z is forward and +X is the character's left. A right-handed wave appears on screen left from the front. Verify these conventions on other models.
4. Render a known pose on the chosen model with Photographrwr `--skeleton overlay --joint-markers`. Trace the coloured sticks through the voxels to locate the shoulders, elbows, hands, hips and feet. Use `--skeleton only` to isolate overlapping limbs. If the rig is unfamiliar, reproduce a known key under a fresh clip name first. The vanilla `salute` opening has the arms down, while `still` turns the body and raises both arms.

## 2. Hand-write one decisive pose

Choose a stance and place the hips, spine, shoulders and head. Trace the supporting limbs to the ground. Place the active elbow in depth before choosing the hand position. Keep each shared joint consistent across all the sticks that meet there.

For the greeting, a square elbow put the hand close to the face in profile. We lifted joint 4 and moved joint 6 forwards, leaving the other 13 particles alone. The revised silhouette became the key at 0.6 seconds. See the [coordinate example](references/vanilla-humanoid.md#work-through-one-arm).

Use a fresh local animation library for each attempt. Its `models/` directory should contain only `soldier_animations.xml`. Keep the original `--package` and positional model name and select the scratch library with `--animations-from`. Run the PowerShell examples from the repository root and adapt the names together.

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
- Supply **exactly one `position` per original particle** in model order, including stationary joints. Each `x`, `y` and `z` is a finite, absolute model-space coordinate. If the counts or joint order disagree, correct the animation XML.
- For motion, use increasing key times in clip seconds and set `end` to the intended clip duration. At speed 1 the clip and playback clocks agree. At other positive speeds, multiply playback seconds by `speed` before wrapping or clamping.

## 3. Get fast visual feedback

Follow the [Photographrwr skill](../photographrwr/SKILL.md) for package discovery, camera options, GPU requirements and export troubleshooting. Use its headless renderer to inspect a single changed pose before rendering the whole motion. Build the current release executable once. XML edits only require another render.

```powershell
cargo build --release --locked --bin animatrwr
if ($LASTEXITCODE) { throw 'Build failed' }
$exe = './target/release/animatrwr.exe'
$roots = @('--asset-root', "lab=$root")
$package = 'game/vanilla'
$libraryKey = "lab/$library"
$model = 'soldier_agent_female'
& $exe packages check $package @roots --animations-from $libraryKey
if ($LASTEXITCODE) { throw 'Package check failed' }
$settings = $roots + @('--package', $package, '--animations-from', $libraryKey,
    '--animation', $clip, '--size', '512x512', '--target', '0.5,28.5,0.5',
    '--distance', '100', '--fov', '45')
$t = 0
& $exe render shot $model @settings --time $t --skeleton overlay --joint-markers --output "$out/overlay.png"
& $exe render shot $model @settings --time $t --skeleton only --joint-markers --output "$out/joints.png"
& $exe render shot $model @settings --time $t --camera left --skeleton overlay --joint-markers --output "$out/profile.png"
& $exe render shot $model @settings --time $t --output "$out/character.png"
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
- **Inspect between keys.** Compare the 3D distance between endpoints with the bind length. A stick can collapse between two good poses while the rigid voxel arm keeps its length. Check the [measured examples](references/vanilla-humanoid.md#diagnose-shortening) and add passing keys where needed.

```powershell
& $exe render sequence $model @settings --skeleton overlay --joint-markers --output "$out/keys"
& $exe render sequence $model @settings --fps 30 --skeleton only --joint-markers --output "$out/skeleton"
& $exe render sequence $model @settings --fps 30 --output "$out/front"
```

Use the key export to inspect poses. Use the fixed-rate sequence to judge timing. Open frames before, during and after each reversal. In an ordinary 30 FPS sequence, PNG `0019` samples 0.6 seconds because numbering starts at one. Photographrwr exports the final pose of a one-shot once, so a long final hold may need separate verification with `--time` at and beyond the end.

For a loop, compare position and travel direction across the seam and inspect several cycles. Check foot drift during planted intervals. The worked wave is a one-shot. Repeating a preview alone does not verify looping in the viewer.

## 5. Export the reviewed motion

Run the [FFmpeg PowerShell converter](../../../scripts/Convert-Sequence.ps1) on the clean, fixed-rate character frames. Match `-Fps` to the render rate. Use `-Loop 1` for a one-shot or `-Loop 0` for continuous playback.

```powershell
& .\scripts\Convert-Sequence.ps1 -InputDir "$out/front" -Output "$out/preview.webp" -Fps 30 -Loop 1
```

Verify playback and deliver only the requested formats. Keep the animation XML under `experiments/` and intermediate captures under `target/`. Both directories are ignored.
