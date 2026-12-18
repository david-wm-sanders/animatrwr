# Wave v02 · hand-authored one-shot

[Watch the transparent WebP](../assets/wave-v02.webp) · [Rig map](vanilla-humanoid.md) · [Authoring workflow](../SKILL.md)

**Brief** — Give a casual right-handed hello. Start with the arms down and the right foot slightly forward. Tilt the head towards the raised hand, wave twice, then relax. Keep the feet planted. The rig ends at the hands, so the elbow angle and the motion of the whole forearm have to carry the gesture.

## How the pose became a wave

We first reproduced an existing arms-down pose to check the particle order and camera. For the new greeting we kept the face clear by raising the elbow and bringing the hand forwards. We then wrote the motion around that pose, including every XYZ position in each frame.

| Playback time | What to watch |
| --- | --- |
| 0–0.2 s | A slight nod and a short backswing prepare the lift. The free arm responds a little. |
| 0.2–0.6 s | The forearm travels towards the camera before it points up. At 0.6 s the front render matches the approved greeting exactly. |
| 0.6–1.0 s | The right hand moves out to X = −17.7, swings in to −10.05, then returns towards centre. The elbow follows a smaller arc. |
| 1.0–1.4 s | A slightly smaller sweep avoids a mechanical repeat. Compare the outer positions at 0.73 and 1.13 s. |
| 1.4–2.0 s | The elbow lowers first. The hand follows through, settles at 1.966666 s and stays there to the end. |

The first attempt had 29 keys. Its largest sampled shortening was 3.65% on the right forearm during the first return swing. Seven hand-written passing poses at 0.3, 0.366667, 0.433333, 0.633333, 0.766667, 0.833333 and 0.966667 seconds brought the largest sampled shortening down to 2.69% at 30 Hz. The remaining peak occurs during the second return.

The user found the revised movement convincing. When adapting it, look at the difference between the two sweeps, the quiet feet, the anticipation and the delayed recovery of the hand. The measurements help locate possible defects. The visual review decides whether the action reads well.

## Reproduce the reference

Run from the repository root in Windows PowerShell with an installed vanilla package and a graphics adapter. Use a fresh attempt name for each run. The first block copies the complete example below into an isolated, animation-only package. It needs no earlier experiment files.

```powershell
$attempt = 'wave-reference/v01'
$root = "experiments/animation-authoring/$attempt/packages"
$file = "$root/wave/models/soldier_animations.xml"
$out = "target/animation-authoring/$attempt"
if ((Test-Path -LiteralPath $file) -or (Test-Path -LiteralPath $out)) { throw 'Choose a fresh attempt' }
$doc = Get-Content -Raw -Encoding UTF8 .agent/skills/hand-author-rwr-animations/references/wave-v02.md
$block = [regex]::Match($doc, '(?ms)^```xml\r?\n(.*?)^```\r?$')
if (!$block.Success) { throw 'Missing XML example' }
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $file) | Out-Null
[IO.File]::WriteAllText((Join-Path (Get-Location).Path $file), $block.Groups[1].Value, [Text.UTF8Encoding]::new($false))
```

Build the current release executable and check that the CLI selects the scratch library. This example uses `game/vanilla` for the model and `lab/wave` for the animation.

```powershell
cargo build --release --locked --bin animatrwr
if ($LASTEXITCODE) { throw 'Build failed' }
$exe = './target/release/animatrwr.exe'
$roots = @('--asset-root', "lab=$root")
$package = 'game/vanilla'
$libraryKey = 'lab/wave'
$model = 'soldier_agent_female'
& $exe packages check $package @roots --animations-from $libraryKey
if ($LASTEXITCODE) { throw 'Package check failed' }
$settings = $roots + @('--package', $package, '--animations-from', $libraryKey,
    '--animation', 'lab_wave', '--size', '512x512', '--target', '0.5,28.5,0.5',
    '--distance', '100', '--fov', '45')
& $exe render shot $model @settings --time 0.6 --skeleton only --joint-markers --output "$out/joints.png"
& $exe render shot $model @settings --time 0.6 --camera left --skeleton overlay --joint-markers --output "$out/profile.png"
& $exe render shot $model @settings --time 0.6 --output "$out/greeting.png"
```

Inspect the three PNGs. The hand should clear the face and sit roughly at head height. Check the log for `animations=lab/wave origin=Explicit clip=lab_wave`. For the transparent preview, use the [Photographrwr workflow](../../photographrwr/SKILL.md) with FFmpeg and FFprobe on PATH.

```powershell
& $exe render sequence $model @settings --skeleton overlay --joint-markers --output "$out/keys"
& $exe render sequence $model @settings --fps 30 --skeleton only --joint-markers --output "$out/skeleton"
& $exe render sequence $model @settings --fps 30 --output "$out/front"
& $exe render shot $model @settings --time 2.6 --output "$out/held.png"
& .\scripts\Convert-Sequence.ps1 -InputDir "$out/front" -Output "$out/wave-v02.webp" -Fps 30 -Loop 1
```

Expect 36 authored overlays and 60 frames in each timed directory. Compare `front/0019.png` with `greeting.png` and `front/0060.png` with `held.png`. The clip lasts two seconds at speed 1. The bundled 512 × 512 WebP plays once and totals 1,999 ms after frame-delay rounding.

## Complete XML

```xml
<animations>
  <animation comment="lab_wave" loop="0" end="2" speed="1">
    <!-- Rest. Head/neck, shoulders, elbows, hands, spine/hips, knees, feet. -->
    <frame time="0">
      <position x="0.5" y="55.35" z="0.5"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-7.5" y="37.476" z="-0.5"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-7.75" y="30.676" z="1.423"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <!-- Small nod and backswing. -->
    <frame time="0.1">
      <position x="0.4" y="55.246" z="1.7"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-7.25" y="37.54" z="-1.05"/><position x="8.5" y="37.443" z="-0.2"/>
      <position x="-7.85" y="30.59" z="0.11"/><position x="7.75" y="30.693" z="1.769"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.2">
      <position x="0.2" y="55.202" z="1.9"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-8.35" y="37.573" z="0.8"/><position x="8.5" y="37.443" z="-0.2"/>
      <position x="-9.1" y="31.649" z="4.585"/><position x="7.75" y="30.693" z="1.769"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.266667">
      <position x="0" y="55.242" z="1.62"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-10" y="38.42" z="2.425"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-11.25" y="34.67" z="8.288"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.3">
      <position x="-0.1" y="55.257" z="1.46"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-10.85" y="39.2" z="3.194"/><position x="8.5" y="37.493" z="-0.625"/>
      <position x="-12.51" y="37.04" z="9.719"/><position x="7.75" y="30.743" z="1.344"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <!-- Forearm swings towards the camera before pointing up. -->
    <frame time="0.333333">
      <position x="-0.2" y="55.27" z="1.3"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-11.6" y="40.15" z="3.805"/><position x="8.5" y="37.512" z="-0.75"/>
      <position x="-13.6" y="39.65" z="10.569"/><position x="7.75" y="30.762" z="1.219"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.366667">
      <position x="-0.28" y="55.273" z="1.18"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.15" y="41.3" z="4.459"/><position x="8.5" y="37.533" z="-0.875"/>
      <position x="-14.42" y="42.54" z="11.04"/><position x="7.75" y="30.783" z="1.094"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.4">
      <position x="-0.35" y="55.272" z="1.1"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.5" y="42.6" z="5.02"/><position x="8.5" y="37.554" z="-1"/>
      <position x="-14.95" y="45.5" z="10.986"/><position x="7.75" y="30.804" z="0.969"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.433333">
      <position x="-0.4" y="55.266" z="1.1"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.79" y="44.1" z="5.283"/><position x="8.5" y="37.542" z="-0.935"/>
      <position x="-15.19" y="48.4" z="10.358"/><position x="7.75" y="30.792" z="1.034"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.466667">
      <position x="-0.45" y="55.254" z="1.15"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.9" y="45.5" z="5.298"/><position x="8.5" y="37.531" z="-0.87"/>
      <position x="-15.1" y="50.95" z="9.23"/><position x="7.75" y="30.781" z="1.099"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.533333">
      <position x="-0.5" y="55.23" z="1.32"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.7" y="47.55" z="5.052"/><position x="8.5" y="37.5" z="-0.67"/>
      <position x="-14.35" y="53.9" z="7.69"/><position x="7.75" y="30.75" z="1.299"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <!-- Approved greeting v02. -->
    <frame time="0.6">
      <position x="-0.5" y="55.206" z="1.5"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.5" y="48.35" z="4.859"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-14" y="54.792" z="7.359"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <!-- First sweep. Let the elbow follow the hand a little. -->
    <frame time="0.633333">
      <position x="-0.53" y="55.199" z="1.52"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.67" y="48.25" z="4.72"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-15.52" y="54.22" z="7.22"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.68">
      <position x="-0.56" y="55.19" z="1.55"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.85" y="48.15" z="4.478"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-17.4" y="52.97" z="6.94"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.73">
      <position x="-0.6" y="55.18" z="1.57"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.9" y="48.05" z="4.469"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-17.7" y="52.61" z="6.96"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.766667">
      <position x="-0.59" y="55.181" z="1.57"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.75" y="48.19" z="4.608"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-16.21" y="53.827" z="7.108"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.8">
      <position x="-0.58" y="55.185" z="1.56"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.5" y="48.35" z="4.859"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-14" y="54.792" z="7.359"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.833333">
      <position x="-0.53" y="55.2" z="1.51"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.335" y="48.45" z="5.016"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-12.385" y="55.064" z="7.516"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.875">
      <position x="-0.46" y="55.22" z="1.43"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.15" y="48.55" z="5.173"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-10.3" y="54.9" z="7.674"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.93">
      <position x="-0.4" y="55.24" z="1.35"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.1" y="48.55" z="5.233"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-10.05" y="54.83" z="7.755"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="0.966667">
      <position x="-0.42" y="55.235" z="1.365"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.28" y="48.48" z="5.066"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-11.78" y="55.075" z="7.566"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1">
      <position x="-0.45" y="55.23" z="1.38"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.5" y="48.35" z="4.859"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-14" y="54.792" z="7.359"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <!-- Second sweep. -->
    <frame time="1.075">
      <position x="-0.56" y="55.19" z="1.55"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.75" y="48.15" z="4.635"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-16.65" y="53.49" z="7.135"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.13">
      <position x="-0.62" y="55.17" z="1.61"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.8" y="48.1" z="4.592"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-17.05" y="53.17" z="7.092"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.2">
      <position x="-0.6" y="55.18" z="1.57"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.5" y="48.35" z="4.859"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-13.8" y="54.836" z="7.359"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.275">
      <position x="-0.5" y="55.206" z="1.5"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.25" y="48.45" z="5.117"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-10.75" y="54.892" z="7.617"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.33">
      <position x="-0.4" y="55.218" z="1.51"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.28" y="48.35" z="5.146"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-10.6" y="54.75" z="7.64"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <!-- Let the elbow descend first, then follow with the hand. -->
    <frame time="1.4">
      <position x="-0.3" y="55.211" z="1.63"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.65" y="47.4" z="5.187"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-13.15" y="53.8" z="8.152"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.466667">
      <position x="-0.12" y="55.21" z="1.75"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.75" y="45.05" z="5.485"/><position x="8.5" y="37.5" z="-0.67"/>
      <position x="-14.55" y="50.3" z="9.867"/><position x="7.75" y="30.75" z="1.299"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.533333">
      <position x="0.1" y="55.217" z="1.8"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-12.35" y="42.5" z="5.143"/><position x="8.5" y="37.512" z="-0.75"/>
      <position x="-14.65" y="45.5" z="11.119"/><position x="7.75" y="30.762" z="1.219"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.6">
      <position x="0.3" y="55.26" z="1.6"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-11.3" y="40.45" z="4.617"/><position x="8.5" y="37.5" z="-0.67"/>
      <position x="-13.6" y="40.65" z="11.301"/><position x="7.75" y="30.75" z="1.299"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.666667">
      <position x="0.45" y="55.304" z="1.3"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-9.8" y="38.65" z="3.367"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-11.6" y="35.8" z="9.583"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.733333">
      <position x="0.55" y="55.338" z="0.9"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-8.45" y="37.7" z="1.797"/><position x="8.5" y="37.451" z="-0.28"/>
      <position x="-9.7" y="32.35" z="6.248"/><position x="7.75" y="30.701" z="1.689"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.8">
      <position x="0.56" y="55.349" z="0.6"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-7.7" y="37.443" z="0.3"/><position x="8.5" y="37.45" z="-0.27"/>
      <position x="-8.3" y="30.993" z="3.136"/><position x="7.75" y="30.7" z="1.699"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.866667">
      <position x="0.51" y="55.35" z="0.47"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-7.4" y="37.49" z="-0.687"/><position x="8.5" y="37.463" z="-0.39"/>
      <position x="-7.65" y="30.58" z="0.793"/><position x="7.75" y="30.713" z="1.579"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
    <frame time="1.966666">
      <position x="0.5" y="55.35" z="0.5"/><position x="0.5" y="48.35" z="0.5"/>
      <position x="-6.5" y="45.35" z="0.5"/><position x="7.5" y="45.35" z="0.5"/>
      <position x="-7.5" y="37.476" z="-0.5"/><position x="8.5" y="37.476" z="-0.5"/>
      <position x="-7.75" y="30.676" z="1.423"/><position x="7.75" y="30.726" z="1.469"/>
      <position x="0.5" y="35.35" z="0.5"/><position x="-4.5" y="28.35" z="0.5"/><position x="5.5" y="28.35" z="0.5"/>
      <position x="-4.5" y="13.484" z="2.5"/><position x="5.5" y="13.355" z="0.9"/>
      <position x="-4.5" y="0.5" z="3.1"/><position x="5.5" y="0.5" z="-1"/>
    </frame>
  </animation>
</animations>
```
