# animatrwr

Explore Running With Rifles (RWR) voxel characters and animations in Bevy. Inspect a single pose, stress-test the catalogue in LAB BENCH or render transparent PNGs with Photographrwr. Use [`VoxelAnimPlugin`](#plugin-setup) to animate characters in your own Bevy app.

## Getting started

Install [Rust](https://rustup.rs/) and run from the repository root.

```sh
cargo run
```

The old flag-based CLI is deprecated. Its mode switches have been removed. Run `cargo run -- --help` to list commands or `cargo run -- render shot --help` for a specific task.

The viewer defaults to borderless fullscreen. Press **F11** to switch to a resizable window and back. To force a window size for one session, specify it in physical pixels.

```sh
cargo run -- --window-size 1280x720
cargo run -- --language en-GB
```

Use the **globe** to choose a language or follow the system. British English is the fallback and currently the only release language. Development builds also offer the expanded `en-XA` layout test. `--language` overrides the startup language for one run. Terminal output stays in English.

The viewer starts with `game/vanilla` and its own animations, preferring `soldier_agent_female` and `still`. If ordinary startup cannot load vanilla, you can still explore the bundled soldier and animation. Windows detects Steam libraries automatically. To specify an installation on any platform, run

```sh
cargo run -- --rwr-dir "C:/path/to/Running With Rifles"
```

To start on a specific pose, pass the model after `view`. For example, pause the panda 0.35 seconds into its run and press **Space** to resume.

```sh
cargo run -- view costume_panda -a running --paused -t 0.35
```

The model, `-a/--animation`, `-t/--time` and `--paused` are all optional. Select models by file stem or exact XML path relative to `models/`, and clips by name or numeric alias. Only the positional model requires the explicit `view` command.

## Viewer settings

Press **F10** or choose the gear beside the globe. Use Tab and Shift+Tab to move between controls and Enter or Space to select. **Apply** saves all tab edits together. **Cancel**, **Esc** and **F10** discard the draft and restore previews. Closing the app also discards unconfirmed edits.

| Tab | Live preview | On Apply or restart |
| --- | --- | --- |
| Display | VSync, fullscreen and window size. Turn fullscreen off to preview a preset or custom TOML size. | Apply keeps the preview. Graphics changes on restart. The panel shows requested, active and saved profiles separately. |
| Camera | Near-camera fade and its distance range | Apply changes orbit, zoom, wheel, drag and LAB BENCH walking rates (10–300%), vertical inversion and the Shift multiplier (1–8×). |
| Interface | Panel opacity (40–100%), help and notification duration (1–10 s), frame and voxel statistics | Apply keeps the preview. **H** still hides the whole HUD. |
| Playback | Changes wait for Apply. | Speed (10–300%) changes immediately on Apply. The next clip change uses the new cross-fade (0–2 s, zero cuts instantly). Start paused and looping one-shots take effect next launch. |
| Appearance | Background, outline colour, visibility and thickness (25–200%). High and Ultra also offer Standard exterior limits (1–2 px minimum, 2–4 px maximum). | Apply keeps the preview. Standard interior lines stay black. |

The **globe**, **C** (bone colours) and **G** (skeleton) save separately after one second without another change, on Apply or on normal exit. They survive Cancel and **Reset tabs**. Single view and interactive LAB BENCH share these choices. Other shortcuts, including **L** and **F11**, last one session.

### Edit or reset settings.toml

The viewer starts with [embedded defaults](assets/settings.default.toml), overlays saved settings, then applies explicit command-line choices for this session. The first saved change creates `settings.toml` in `%LOCALAPPDATA%\animatrwr` on Windows, `$XDG_CONFIG_HOME/animatrwr` (normally `~/.config/animatrwr`) on Linux or `~/Library/Preferences/animatrwr` on macOS.

Edit the file with the viewer closed. Commented examples follow the current defaults until uncommented. An explicit value stays pinned across upgrades. For example, this profile uses High, slows playback and sets a 1.25 px floor for Standard outlines.

```toml
schema_version = 1

[display]
vsync = false
fullscreen = false
window_size = [1280, 720]
graphics = "high"

[camera]
wheel_percent = 75
walk_percent = 125
shift_multiplier = 2.5
near_camera_fade = true
fade_range = [12.0, 28.0]

[playback]
speed_percent = 75

[outlines.standard]
minimum_width = 1.25
```

Choose `auto`, `low`, `medium`, `high` or `ultra`. All builds now honour a saved `ultra` choice. If your previous build ran High instead, select `high` to keep that behaviour. Near-camera fading defaults to on. An existing `near_camera_fade = false` keeps it off until you change or reset it under **F10 → Camera**. Manually configured fade distances must satisfy `0 ≤ hidden < opaque ≤ 32.5` world units.

Explicit `--graphics` and `--window-size` override saved choices for one launch. A forced window size keeps the preview windowed. Use `--vsync` or `--near-camera-fade` to force either on, and `--vsync=false` or `--near-camera-fade=false` to force it off, including during previews. `--paused` always holds the starting pose and playback speed leaves `--time` unchanged.

In Appearance, **Selection glow** cycles between Off (default), Cyan and Dark contrast. On High and Ultra a steady halo follows the selected model into interactive LAB BENCH. Try Dark contrast against pale backgrounds. Other profiles remember the choice without drawing the halo.

The glow grows from 4 px at range to 16 px up close. It eases between these radii as one world unit grows from 1 to 6 physical pixels on screen. Adjust both radii in half-pixel steps or set them equal for a fixed radius. **Reset glow radii** restores both defaults. In `[outlines]`, set `selection_glow` to `"off"`, `"cyan"` or `"dark"`. The default `glow_range = [4.0, 16.0]` lists the distant radius first. Both values must be between 1 and 16 px, with the distant radius no larger than the close one.

Timed benchmarks and CLI exports ignore viewer settings. F12 freezes the viewer’s active selection glow, outline colour, visibility, thickness and Standard pixel limits on a transparent background.

**Reset and recovery.** Reset a field, a tab or all tabs and choose Apply to inherit defaults again. To reset everything, close the app and rename the file as a backup. If the file is invalid or newer than supported, the viewer reports the problem, uses embedded defaults and blocks writes. Repair the file and restart. If another editor changed it during a session, restart to load those edits. Use `--no-settings` to skip the file and disable Apply and autosave for one run.

## Packages and Workshop

Press **F** and choose **Packages** to switch characters by package. Each package shows only its own models. If it lacks animations, choose a library and confirm it. The viewer remembers suggestions for this session only.

Use these commands to inspect installed content without opening a window or using a GPU.

```powershell
cargo run -- packages list
cargo run -- packages check-all
cargo run -- packages check game/vanilla.winter --animations-from game/vanilla
```

Listing shows folders and library availability without reading model XML. Checks parse candidates and report rejected files on stderr. A failed or partially compatible pairing returns a nonzero exit code. The batch checks local pairings only and lists packages needing a library or lacking characters separately. A successful structural check still warrants a visual check of joint alignment.

| Source | Example package key | Directory to supply |
| --- | --- | --- |
| Game | `game/vanilla.winter` | `--rwr-dir "D:/Games/RunningWithRifles"` containing `media/packages/` |
| Workshop | `workshop/2263465540/running_from_exterminatus` | `--workshop-dir "D:/Steam/steamapps/workshop/content/270150"` containing `<item ID>/media/packages/` |
| Custom | `scratch/my_mod` | `--asset-root "scratch=D:/RWR mods/media/packages"` containing package folders directly |

An explicit installation limits automatic Workshop lookup to its containing Steam library, if identifiable. Repeat `--workshop-dir` to replace automatic Workshop lookup with your own directories. Repeat `--asset-root` to add distinct roots with unique aliases. The names `game` and `workshop` are reserved. Only local files are scanned. Downloads, merged rosters and inherited libraries are unsupported.

Copy a key from the list or use a unique folder name. Exact qualified keys win before case-insensitive matching. For ambiguous Workshop keys, narrow the Workshop roots or name the item's `media/packages` directory with `--asset-root`.

Discovery skips the invisible placeholder at `game/vanilla/models/soldier_invisible.xml` and reports it on stderr. The viewer, LAB BENCH and Photographrwr share this catalogue. Other packages can use the same filename.

```powershell
cargo run -- view -p game/ww2_base
cargo run -- view -p game/vanilla.winter --animations-from game/vanilla
```

Use `-p/--package` with `view`, `benchmark` and each `render` task. Pass the package key directly after `packages check`. A package uses its own `models/soldier_animations.xml` first, then a unique copy elsewhere in that package. Use `--animations-from` with an explicit package to override local lookup. Explicit selections, timed runs and headless exports fail if the pairing is unusable. They never substitute the bundled demo.

## Viewer controls

The top-left panel shows package, animation library, model and clip. Open **F** to read a shortened key in full. Playback sits at the bottom centre, with frame and voxel statistics at the bottom left. Camera and display tools are on the right.

Hover over an icon or use **Tab** and **Shift+Tab** for three seconds of help. Activate a focused button with **Enter** or **Space**. The badge shows the keyboard shortcut. Tap a camera button to nudge or hold it to keep moving.

| HUD group | Key or gesture | Single viewer | LAB BENCH |
| --- | --- | --- | --- |
| **Top right** | `F` | Find model, clip, package or library | Find a clip for the grid |
| | `F1` | Shortcut help | Shortcut help |
| | Globe | Choose language | Choose language |
| | Gear / `F10` | Open or cancel viewer settings | Same |
| **Camera** | Right mouse drag | Orbit | Look around |
| | `A` / `D` | Orbit left / right | Strafe left / right |
| | `W` / `S` | Zoom in / out | Move forward / back |
| | `Q` / `E` | Orbit up / down | Move down / up |
| | Left Shift | Boost key and button orbit and zoom (default 3×) | Boost movement speed (default 3×) |
| | Scroll wheel | Zoom around the model centre | Change movement speed, also available with the − / + buttons |
| | Numpad `1` / `3` / `7` | — | Front / right / top. Hold left Ctrl for the opposite view |
| **Playback** / **Camera** | `M` | Next model | Toggle pointer capture |
| **Playback** | `K` | Previous model | — |
| | `P` / `N` or `←` / `→` | Previous / next clip | Previous / next clip |
| | `Space` | Pause, resume or replay | Pause, resume or replay |
| | `,` / `.` | Step back / forward | Step back / forward |
| | `L` | Toggle loop mode | Toggle loop mode |
| **Display** | `G` | Toggle skeleton | Toggle skeletons |
| | `B` | Toggle bind pose | Toggle bind pose |
| | `C` | Model / bone colours | Model / bone colours |
| | `V` | Toggle VSync | Toggle VSync |
| **Special** | `F6` | Cycle bone rotation with `--show-rot-cycle` | Same |
| | `F7` | High only · Counts → retained point colours → depth → off | Same |
| | `F8` | Medium with direct draws · Surface opacity preview | — |
| | `F12` | Save a transparent PNG | — |
| **Bottom right** | `X` | Enter LAB BENCH | Return to selected model |
| | `F11` | Toggle fullscreen | Toggle fullscreen |
| | `H` | Hide or restore HUD | Hide or restore HUD |
| **Global** | `Esc` | Confirm quit | Confirm quit |

Press **Esc** to close an open dialog or bring up **Confirm quit?** in either view. Press **Y** or click **[Y]es** to quit. **No** is selected by default. Click it or press any other key, including Enter or Esc, to return to the viewer.

Clip changes cross-fade over 0.2 seconds. Stepping pauses playback and moves by 1/30 second. Loop mode starts off. Enabling it restarts finished one-shots and keeps them looping. VSync starts on and carries between interactive views.

### Search controls

In single view, click a tab or use Tab / Shift+Tab to cycle through **Models & Clips**, **Packages** and **Libraries**. The Packages and Libraries tabs show each name and catalogue key, its origin and the animation library status. Open Libraries directly to change animations for the current roster. Matching models and clips alternate, starting with a model. Each group is alphabetical. Type to highlight the first match or use `↑` / `↓` to browse. Press Enter or click to select, or Esc to cancel. Drag the scrollbar, click its track, or scroll with the wheel or Page Up/Down. Home and End jump to the top and bottom.

While a replacement loads, the current scene stays visible. The viewer reports rejections and switches to the compatible models. If none work, it keeps the previous scene. Return to single view to change packages or libraries.

### Surface opacity

Start single view with `--graphics medium` and the default direct submission. Press **F8** or choose **Surface opacity** under Special. **Uniform** fades the whole character evenly. **Boots to hat** moves a soft band up the character. Drag **Reveal** to hold a position, or press **Fade in** or **Fade out** to start or reverse the transition. The fade clock runs even when the pose is paused.

Use Tab to move between controls and the arrow keys to adjust a slider. **F8** or **Esc** closes the panel and keeps the preview. Choose **Off / reset** to restore normal drawing and the five-second default. Changing models or entering LAB BENCH also resets the preview. If the renderer cannot prepare the effect, the character stays opaque. F12 and headless exports exclude this preview.

### Bone rotation

The viewer, LAB BENCH and Photographrwr default to **local transport at 150°–175°**. Use `--rotation shortest-arc` or `--rotation corrected-slerp` to start with an alternative.

Launch the interactive viewer with `--show-rot-cycle` to enable `F6`, the **Cycle bone rotation** button under Special and its help entry. Pause with Space to compare the same pose. A notification names the new method. The choice carries between single view and LAB BENCH. F12 captures the current result.

| `--rotation` | How it orients each limb |
| --- | --- |
| `shortest-arc` | Rotates directly from the bind direction. A near half-turn can flip the forearm, as in vanilla clip 50. |
| `local-transport` (default) | Follows the limb across keyframes near a reversal. It smooths clip 50 but can introduce flips in clips 169 and 376. |
| `corrected-slerp` | Interpolates the key rotations and realigns the limb to its sampled endpoints. Large swings can still cause rapid roll, as in clip 145. |

Set the initial method and local transport range at startup. The range is measured in degrees from the bind direction. The default `150,175` uses shortest arc through 150°, blends smoothly, then uses full transport from 175°. Supply finite angles with `0 ≤ low < high ≤ 180`. F6 keeps that range through each cycle. Timed benchmarks lock the startup method.

```powershell
cargo dev -- --show-rot-cycle
cargo run --release -- --transport-range "145,170"
cargo run --release -- benchmark --preset standard --rotation corrected-slerp
cargo run --release -- render shot soldier_agent_female -a 50 -t 0.3 --rotation local-transport -o pose.png
```

Omit `--rotation` and `--transport-range` to restore the defaults.

## Choose a renderer

Auto selects Low in `view` and `benchmark`. [Photographrwr](#headless-png-export) prefers High for Standard outlines. All three commands also support these explicit billboard paths.

| Options | Skinning | Submission |
| --- | --- | --- |
| `--graphics low` | Vertex | Direct |
| `--graphics medium` | Compute | Direct |
| `--graphics medium --submission indirect` | Compute | CPU-built multi-draw indirect |

In **F10 → Display**, **Requested** shows the launch choice from `--graphics` or, when omitted, the saved preference. **Active** shows the renderer used for the last frame. If Ultra falls back, the viewer explains why and **Saved** stays unchanged. Submission defaults to `auto` and stays a command-line option. F12 follows the live skinning method. Timed benchmarks and CLI exports ignore saved settings and honour explicit profiles.

**Camera colour.** Medium, High and Ultra use linear RGBA16F with 4× MSAA in the viewer and LAB BENCH to preserve colour at translucent edges. This adds about 50 MiB of GPU allocations at 1080p. Low and Auto retain 8-bit sRGB. If the adapter lacks the required blending or resolve support, the viewer warns and keeps sRGB. Timed Medium, High and Ultra runs stop. An SDR display is sufficient. F12 and Photographrwr still save 8-bit RGBA PNGs.

**Experimental GPU submission.** For `view` and `benchmark` only, try `--graphics medium --submission gpu-indirect`. The GPU skips characters outside all active cameras and builds the visible draws and their counts separately for each view. This requires native indirect count support. On DX12, use `--submission indirect` instead because GPU-counted draws can lose visible characters. F12 uses direct draws on its capture camera.

**Near-camera fading.** In single view and interactive LAB BENCH, characters and outlines fade together. Most characters disappear within 15 world units of their vertical body axis and return to full visibility at 30. Models that extend far forward in their rest pose fade over a wider range, up to 20–40 units for the vanilla snowman. This automatic adjustment applies at unit scale. When two visible characters fade at once, High and Ultra temporarily use ordinary rendering for that view.

Setting [`camera.fade_range`](#getting-started) fixes the distances for all models, even if you set `[15, 30]`. Reset the range in **F10 → Camera** or remove the key to restore automatic adjustment. Use `--near-camera-fade=false` to disable fading for one session. Auto (currently Low), Low and experimental GPU-built indirect use a fine, fixed screen pattern. Medium direct and CPU-built indirect, High and Ultra blend smoothly. F12, CLI exports and timed benchmarks ignore the proximity setting.

**High** adds [per-voxel visibility](tools/voxel-visibility/README.md#try-high-in-the-viewer) to Medium indirect in `view` and `benchmark`. Try `cargo dev -- view --graphics high` or `animatrwr benchmark --headless --graphics high`. High selects indirect submission automatically. Compaction requires Vulkan or DX12 with 4× MSAA. High draws one layer of squares and uses Standard screen-space outlines. A temporary compaction bypass can still draw Standard from all main points. If Standard is unavailable the viewer reports a fallback to Classic. Timed High runs require both Standard and compaction.

**Ultra** uses compute to select the front surface with the same Standard outlines. Try `cargo dev -- view soldier_cowboy_pink -a running --graphics ultra`. It requires subgroup operations and 64-bit shader atomics. Leave submission on auto. Ultra supports F12, headless rendering and interactive LAB BENCH. Run `animatrwr benchmark --headless --graphics ultra` for opaque timings. Each measured frame and grid transition must finish the entire compute composite. A fallback or missing report aborts the run.

**Overlapping fades.** High and Ultra order fading characters by depth in the viewer and interactive LAB BENCH. You can see the character behind through a fading character in front. If the GPU cannot fit all fading surfaces, the viewer uses ordinary rendering for that frame and retries. To compare the previous fallback for one session, run `animatrwr view --graphics high --no-oit-fades` or use `--graphics ultra`. Single-character fading still works.

Ultra allocates GPU buffers on demand within a shared 3 GiB allowance. That covers a 4K viewer and a simultaneous 4K F12 capture on supported hardware. With nine or more storage buffers per shader stage, Ultra adapts tile list capacity to the scene. With eight it uses fixed capacity. Individual device limits still apply.

On Windows, Vulkan is preferred when both backends rank equally. To try DX12 in PowerShell, set `$env:WGPU_BACKEND = 'dx12'` before launching. Run `Remove-Item Env:WGPU_BACKEND` to restore automatic selection.

High can help with distant crowds. At close range, it keeps points whose surface or outline exceeds 16 px in either dimension and lets hardware draw them normally. The retained count can reach the full model size. Compare with `--graphics medium --submission indirect` on your hardware.

Press **F7** for live diagnostics. The first press keeps normal colours and shows the points retained for drawing out of those submitted after character culling. The original voxel count still covers the whole scene. Press again for point colours, again for depth (nearer is brighter), then once more to turn diagnostics off. F12 excludes both previews.

High draws fading characters separately. They keep their normal colours and are excluded from the F7 counts. If every visible character is fading, a notice replaces the counts until an opaque character comes into view.

**Plugin migration to 0.5.0.** Remove `experimental-compute-skinning` and `experimental-multi-draw` from dependency features and Cargo commands. All four paths ship together. To opt into compute or indirect draws, [set `VoxelRenderPreferences`](crates/bevy_voxel_anim/docs/render-architecture.md#where-skinning-runs) before adding `VoxelAnimPlugin`. The default remains vertex/direct.

## LAB BENCH

Press `X` to animate all compatible models together in a grid. Playback controls affect every character using its own animation asset. Press Space to hold a pose.

The count beside FPS and frame time includes all bound voxels of every spawned character, even off screen or hidden behind another voxel. Two characters using the same model count twice and share one point allocation.

## Benchmark LAB BENCH

Timed runs require a GPU, a compatible installed roster and an authored looping `running` clip. The default window shows progress. Keep it visible and avoid input until the CSV summary prints and the app exits. A new key press in the window aborts the measurement. Add `--headless` to run the same workload on an image without opening a window.

| Preset | Release command | Warmup frames | Samples per state | Grid cycles |
| --- | --- | ---: | ---: | ---: |
| Quick | `cargo run --release -- benchmark` | 30 | 250 | 3 |
| Standard | `cargo run --release -- benchmark --preset standard` | 120 | 500 | 10 |

`bench` and `lab` are aliases for `benchmark`. Both presets use 800 × 600 and 4× MSAA. The window requests VSync off. Append `--grid partial` for a closer culling test, `--skeleton overlay` for skeletons or both. The same `--rwr-dir` override works here.

For a quick offscreen run, use `cargo run --release --locked -- benchmark --headless`. Check the reported target, adapter, package, library and model count. Compare full-grid playing and paused medians within the same mode. Confirm partial grids, P95 and transitions in a window. Offscreen timings exclude presentation.

[Compare-LabBench.ps1](scripts/Compare-LabBench.ps1) defaults to headless and writes logs, paired timings and a summary to a fresh directory. Pass one prebuilt release executable to measure noise. Add `-Candidate` and `-Difference` to compare builds. See the [benchmark skill](.agent/skills/benchmark-lab-bench/SKILL.md) for worked comparisons.

Check the `geometry_cache` lines before comparing runs. `scene_points` counts every spawned character and `cached_points` counts each cached model once, including inactive models. The legacy `buffers_built` counter counts model allocations, including ranges that share a GPU page. `payload_bytes` adds eight bytes per cached point to the shared index buffer capacity. It excludes spare page capacity, CPU recovery data and any evicted ranges still in use.

`voxel_bindings mode=custom material_assets=0` identifies the renderer. This replaces the old `material_writes` diagnostic. The timing CSV is unchanged. Inspect `VoxelBindGroups` in the render world for group counts. GPU uploads require separate measurement.

LAB BENCH [renders full detail](docs/architecture.md#why-hollowing-stays-offline). For the same 266 vanilla models, older `hollowing=Faces` runs drew 522,837 points and full detail draws 562,442. Treat these as separate workloads.

Lower timings are faster. Playback rows measure individual updates. Entry and exit rows total five frames each.

## Export an animation with Photographrwr

In single view, press `F12` to save the current pose to `screenshots/`. The PNG matches the camera, viewport resolution and colours, with a transparent background and no UI or skeleton lines. Playback continues. Press Space first to hold a pose. Each shot gets a new number, including captures of the embedded character. A notification shows the path for 1.5 seconds by default. Capture errors stay visible for at least five seconds before fading.

F12 saves files such as `screenshots/costume_panda_running_0001.png`. Packages other than vanilla add a filename-safe package prefix, e.g. `game_vanilla_winter_soldier_a1_still_0001.png`. Embedded captures keep their original naming. F12 is disabled during search, package changes, LAB BENCH and automated runs. Wait for the save notification before taking another shot.

### Headless PNG export

**Standard outlines are the default.** Omitting `--graphics` or selecting `--graphics auto` prefers High. When the device, output size or character exceeds High's limits (including 65,536 points per model), Photographrwr reports the reason and uses Low with Classic outlines. A sequence keeps one renderer throughout. Catalogues check each model independently.

For repeatable output, choose `--graphics high` for hardware Standard, `--graphics ultra` for compute Standard or `--graphics low` for the original Classic output. Leave submission on auto. Explicit profiles fail if unavailable. Like F12, High photographs draw every point directly.

Add `--glow` to a shot, sequence or catalogue for a steady cyan halo (12 px radius, 75% strength). It requires High or Ultra. Auto tries High and reports an error if the glow is unavailable. You can combine it with `--skeleton overlay`. Framing stays the same, so increase `--padding` or zoom out if the halo touches the image edge. F12 freezes an active selection glow at keypress. Without a glow, photographs retain their usual outlines.

Headless capture needs a compatible package and a graphics adapter. Select a model by unique file stem or exact XML path relative to its `models/` folder, and an animation by name or numeric alias. Use separate output directories for different packages to avoid filename collisions. CLI exports use full-detail geometry. Both capture paths write straight-alpha RGBA PNGs with transparent backgrounds, black outlines and partially transparent edges.

```powershell
cargo run --release -- render shot soldier_agent_female -a running -t 0.35 -s 1024x1024 -o ./renders/agent.png
cargo run --release -- render shot soldier_cowboy_pink -a running -t 0.2 --graphics ultra -o ./renders/cowboy.png
cargo run --release -- render shot soldier_cowboy_pink -a running -t 0.2 --glow -o ./renders/cowboy-glow.png
cargo run --release -- render sequence costume_panda -a running --fps 30 --yaw 45 --pitch 30 --fov 15 -o ./renders/panda
cargo run --release -- render catalogue -o ./renders/catalogue
cargo run --release -- render shot soldier_a1 -p game/vanilla.winter --animations-from game/vanilla -o ./renders/winter.png
```

| Output | Selection and timing |
| --- | --- |
| Single PNG | `render shot <MODEL>` defaults to the `still` clip at zero seconds. `--time` uses playback seconds, wrapping loops and holding the final pose of a one-shot. |
| Numbered directory | Use `render sequence <MODEL>` for authored keyframes. Add `--fps 30` to sample playback at 30 FPS including the clip speed multiplier. Loops omit a duplicate closing pose and one-shots include the endpoint once. Files start at `0001.png`. |
| Catalogue directory | Use `render catalogue` for one independently framed PNG per compatible XML file stem. All models share the same `--animation` and `--time`. |

Supply `-o/--output` for every export. Existing destination files block export unless you pass `--overwrite`. Use a fresh directory for sequences because replacing frames leaves any extra files from a longer sequence in place.

### Skeleton exports

Use `--skeleton overlay` to draw the full skeleton over the character or `--skeleton only` to export it alone on transparency. Each stick uses the viewer's bone colour palette. Add `--joint-markers` to either mode for a small shaded sphere at each particle.

```powershell
cargo run --release -- render shot costume_panda -a running --skeleton overlay --joint-markers -o ./renders/overlay.png
cargo run --release -- render shot costume_panda -a running --skeleton only --joint-markers -o ./renders/skeleton.png
```

Both modes work with individual poses, sequences and catalogue exports. They share the same framing for matching camera, pose and marker settings. Automatic framing includes the model and skeleton even when only the skeleton is visible. The viewer's `G` overlay and `benchmark --skeleton overlay` keep their green lines. F12 continues to exclude skeletons.

### Camera and framing

The default perspective camera looks from +Z with +Y up. It fits the entire pose or holds one framing across all sequence samples. Try the panda example above for an elevated view.

| Options | Defaults and effects |
| --- | --- |
| `-s/--size WIDTHxHEIGHT` | 1024 × 1024 pixels, independent of the viewer window |
| `--camera` | `front` (default), `back`, `left`, `right`, `top` or `oblique`. Left and right refer to the character in bind pose. |
| `--yaw`, `--pitch`, `--roll` | Explicit yaw and pitch override the corresponding preset angles. Roll defaults to 0°. Positive angles orbit towards +X, raise the camera and roll clockwise respectively. |
| `--fov`, `--padding` | 45° vertical field of view and 5% margin per side before zoom |
| `--target "0,28,0"`, `--distance` | Override the automatic orbit centre and distance in world units. An explicit distance disables padding. |
| `--zoom` | Optical magnification at fixed distance. Values above the default of 1 can crop the character. |

### Convert a sequence

To convert frames, use Windows PowerShell 5.1 or PowerShell 7 with [FFmpeg](https://ffmpeg.org/download.html) and FFprobe on PATH. The [converter](scripts/Convert-Sequence.ps1) reads equal-sized PNGs from `0001.png` without gaps. Match `-Fps` to the render rate. Without `--fps`, the renderer exports authored keyframes and the converter plays them at equal intervals.

```powershell
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.webp -Fps 30
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.gif -Fps 30
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.mp4 -Fps 30
```

| Format | Encoder | Defaults |
| --- | --- | --- |
| Animated WebP | `libwebp_anim` | Lossless, transparent edges, infinite playback |
| GIF | `gif` | Solid `#1a1a1e`, shared palette, infinite playback |
| MP4 | `libx264` | Solid `#1a1a1e`, H.264, one pass, no audio |

Add `-Background white` or `-Background '#263238'` for a solid colour. For WebP and GIF, `-Loop 3` plays three times and `-Loop 0` repeats forever. GIF timing rounds to hundredths of a second. MP4 pads odd dimensions to even sizes.

Use `--overwrite` for existing PNGs or `-Overwrite` for a converted file. Conversion preserves the PNGs. See the [Photographrwr skill](.agent/skills/photographrwr/SKILL.md) for framing, timing and verification.

## Optimise a model with hollowrwr

[hollowrwr](tools/hollowrwr/README.md) is a standalone Rust tool for model authors. Compare both filters with `--analyse`, then write a new XML file with `--output`. Keep the original for editing.

```powershell
cargo run --locked -p hollowrwr -- costume_panda.xml --analyse
cargo run --locked -p hollowrwr -- costume_panda.xml --output panda_optimised.xml
```

The default `neighbours` filter requires all 26 adjacent cells on the same stick. The optional `--method faces` filter can remove more voxels and expose gaps. Inspect the copy at several angles before distributing it.

## Portable Windows build

The standard Windows x64 MSVC release embeds the DX12 shader compiler (DXC). Vulkan remains preferred. The executable includes shaders, the fallback model, animation and translations, and discovers installed RWR content at launch.

Users need the [Microsoft Visual C++ v14 x64 runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist#latest-supported-redistributable-version). No separate DXC DLLs, Windows SDK or `assets/` directory are required.

For the release build, use Visual Studio 2022 Build Tools 17.11 or later with **C++ ATL for v143 (x86 & x64)**. The compiler dependency uses `curl.exe` and `tar.exe` to fetch and unpack its pinned archive on the first build. Run from the workspace root in PowerShell.

```powershell
cargo build --release --locked --bin animatrwr --features static-dxc
if ($LASTEXITCODE) { throw 'Windows release build failed' }
$out = 'target/portable-windows-x64'
New-Item -ItemType Directory -Path $out -Force -ErrorAction Stop | Out-Null
Copy-Item -LiteralPath 'target/release/animatrwr.exe', 'docs/notices/static-dxc.txt' -Destination $out -ErrorAction Stop
```

Distribute `animatrwr.exe` together with [static-dxc.txt](docs/notices/static-dxc.txt) from that directory. Refresh the notices when updating the compiler. Rebuild after editing embedded shaders or translations.

`cargo dev` and plain `cargo build --release` leave static DXC disabled. For troubleshooting the portable build on DX12, set `WGPU_DX12_COMPILER=fxc` for that process.

## Plugin setup

Use [`bevy_voxel_anim`](crates/bevy_voxel_anim/) for asset loading, spawning, playback and rendering. Add `ViewerPlugin` for the demo, cameras, controls, picker, HUD and LAB BENCH. See the [workspace migration guide](docs/workspace-migration.md) for dependencies, renamed imports and loading options.

```rust
use animatrwr::ViewerPlugin;
use bevy::prelude::*;
use bevy_voxel_anim::VoxelAnimPlugin;
use rwr_catalog::integration::PackageRequest;

fn main() {
    let mut app = App::new();
    if let Err(error) = PackageRequest::default().configure(&mut app) {
        eprintln!("{error}. Using the embedded character.");
    }
    app.add_plugins((DefaultPlugins, VoxelAnimPlugin, ViewerPlugin)).run();
}
```

Enable the `bevy` feature of `rwr_catalog` and configure the roots before `DefaultPlugins` for package switching. Omit discovery for the embedded character only. Use `VoxelRenderSettings` for bind-pose and bone-colour overrides. The viewer manages search internally.

### Animation without the viewer

Choose one animation plugin per app. Both use `spawn_voxel_character`. Read the root's `SkeletonData` and any `AnimationFinished` messages after `VoxelAnimSet::Animate`.

| Host | Bevy setup | Animation plugin |
| --- | --- | --- |
| Simulation or animation tool | `MinimalPlugins` and `AssetPlugin` | `VoxelPlaybackPlugin` evaluates poses without a camera, render child or GPU. |
| Viewer or offscreen capture | `DefaultPlugins` with rendering enabled and a camera | `VoxelAnimPlugin` includes playback and prepares the billboard draws. |

Run `cargo run --locked -p bevy_voxel_anim --example playback` to print one loop of the [bundled arm](crates/bevy_voxel_anim/examples/playback.rs). Choosing playback alone skips renderer setup at runtime. The crate still compiles Bevy's rendering dependencies.

Both setups read the shared `RotationSettings` resource each update. For custom settings use `RotationMethod` and `TransportRange::new(low, high)`. Reuse `PoseSampler::new(settings)` for matching offline samples. The free `sample_paused_pose` function uses local transport at 150°–175°.

`VoxelAnimPlugin` embeds its shader. One default-layer `Camera3d` renders voxels and outlines with a shared depth buffer. Supply your own model and animation assets and call `spawn_voxel_character` from a system with `Commands`.

The plugin uses one shared index buffer per render device for every character, camera and outline. Each character plays independently and has its own row in the shared pose buffer. The plugin reserves the single render child's `MeshTag` for that row. Billboards write main-pass depth and skip Bevy's prepass and shadow maps. See the [renderer migration guide](docs/workspace-migration.md#shared-index-buffer) if you access render children or buffers directly.

```rust
use bevy::prelude::*;
use bevy_voxel_anim::prelude::{VoxelAnimPlugin, VoxelAnimationAsset, VoxelModelAsset, spawn_voxel_character};

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, VoxelAnimPlugin))
        .add_systems(Startup, spawn_character)
        .run();
}

fn spawn_character(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0., 28., 100.).looking_at(Vec3::Y * 28., Vec3::Y),
    ));
    let model: Handle<VoxelModelAsset> = asset_server.load("models/agent.model");
    let animations: Handle<VoxelAnimationAsset> = asset_server.load("animations/agent.animations");

    spawn_voxel_character(
        &mut commands,
        model,
        animations,
        "walking",
        Transform::IDENTITY,
    );
}
```

Each call returns an entity immediately. The plugin builds its skeleton and render child when both assets load. Characters can use different models, clips and transforms.

Failed loads, invalid models, missing clips and allocation failures stop polling and attach a [typed spawn error](docs/workspace-migration.md#typed-animation-plugin-errors) to the entity. Use `Query<(Entity, &VoxelSpawnFailed), Added<VoxelSpawnFailed>>` to handle failures once and despawn unwanted entities.

`AnimationPlayer::play_clip` switches clips at runtime and accepts a blend duration in seconds. The plugin writes an `AnimationFinished` message when playback stops at a one-shot boundary.

Use `spawn_voxel_character_with_playback` to set the initial player and transform. Schedule per-character setup in `VoxelSpawnSet::Configure` so geometry and pose preparation can finish in the same update.

<details>
<summary>Rendering internals and migration notes</summary>

When adding `ViewerPlugin`, remove separate registration of `setup_scene` and the orbit and free camera plugins. The standalone animation plugin uses full geometry.

When migrating from the two-camera setup, remove the outline camera, restore normal colour clearing and drop any layer 1 routing used for outlines. The character spawning API is unchanged.

Edit `SkinnedUniforms` on the character's render child to customise both layers. One indexed draw renders the coloured voxels as instance 0 and the depth-biased outline as instance 1. Apply `BoneColorOverride(true)` or `BoneColorOverride(false)` to override the global bone colour setting on a child. Remove the component to follow the global setting again.

The renderer packs `outline_color` to linear RGBA8 just like voxel colours. Custom channels are clamped to 0 through 1 and rounded to the nearest byte. Each [64-byte character record](docs/workspace-migration.md#character-storage-table) stores both billboard widths and the depth bias in half precision. Default sizes stay exact.

In `SkinnedUniforms`, `outline_offset` expands each side of the billboard by 0.2 world units. The separate `outline_depth_offset` moves only the outline depth 2.5 world units away from the camera. This keeps the silhouette width fixed while allowing deeper overlaps to show internal contours. Update old struct literals by replacing `_pad: 0` with `outline_depth_offset: 2.5`.

The renderer caches a rest-pose bounding box for each occupied bone. Each frame it transforms those boxes with the evaluated skin matrices and combines them once per character. The shared bounds include room for the larger of the two camera-facing billboards in world units. Characters with singular or sheared transforms stay visible without frustum culling.

Models share GPU storage pages. Both instances read the same range of eight-byte points. Characters sharing a model reuse its allocation. All draws using the same point page and pose buffer share one GPU bind group. Playback, transforms and appearance remain independent. Each `BillboardDraw` uses six indices per bound voxel from the start of the shared index buffer. The buffer uses 16-bit indices for up to 16,384 quads and grows to 32-bit indices when a larger draw needs them. After a model change or removal event, the next spawn rebuilds the affected geometry. Existing characters and captures keep their original point ranges.

</details>

## Development

See the [workspace architecture](docs/architecture.md) for crate responsibilities, the [render architecture](crates/bevy_voxel_anim/docs/render-architecture.md) for voxel drawing and the [viewer guide](docs/viewer-development.md) for controls, UI and localisation.

Agent workflows cover [benchmark comparisons](.agent/skills/benchmark-lab-bench/SKILL.md) and [rendering and export checks](.agent/skills/photographrwr/SKILL.md).

For asset loading alone, add `RwrAssetPlugin` after Bevy's asset support. Both animation setups install it automatically if absent. See [character scheduling](docs/workspace-migration.md#schedule-character-systems) for the update order and extension points.

The application enables Bevy’s `multi_threaded` feature by default. Interactive viewing uses Bevy’s pipelined renderer. Timed benchmarks and Photographrwr keep each update paired with its render frame. Pose evaluation stays serial. Use `cargo dev --no-default-features -- view` to compare with the previous build without Bevy workers. Building `bevy_voxel_anim` on its own still leaves threading to the host.

From the repository root, `cargo dev` runs the viewer with dynamic linking and `cargo rel` runs the release build. Pass application arguments after `--`. Run `cargo doc --workspace --no-deps --open` to browse the crate documentation and `cargo test --workspace` for tests and Rustdoc examples across all packages.

Try the bundled examples without an RWR installation or graphics adapter.

```sh
cargo run -p rwr_data --example inspect -- src/assets/soldier_agent_female_xmas.model src/assets/soldier.animations
cargo run -p bevy_voxel_anim --example playback
```

### Verification matrix

Work from the workspace root. For Rust changes start with `cargo check --locked -p <package>` and a focused test such as `cargo test --locked -p <package> --lib <filter>`. Check that the intended tests actually ran. Use `--test <target>` for integration tests. Rebuild after changing embedded assets, shaders or translations.

Test independent rules as pure functions where practical. Keep queries, change detection, state updates and dispatch in systems. Use a Bevy app to test ordering, focus or message delivery across updates.

| Changed area | First check | When to go further |
| --- | --- | --- |
| Documentation | Check links, heading anchors and examples against source. Check incoming links after moves. | For Rustdoc run `cargo doc --locked -p <package> --no-deps` and `cargo test --locked -p <package> --doc`. Prose alone needs no benchmark. |
| XML and validation | `cargo test --locked -p rwr_data --test validation` covers malformed input, metadata and ordering. | Run the full package suite and affected loaders or tools when mappings change. |
| Package discovery | Run `cargo test --locked -p rwr_catalog --no-default-features` and separately `cargo test --locked -p rwr_catalog --features bevy`. | For real paths or animation pairing use the [installed catalogue checks](#rendering-checklist). |
| Viewer UI and Fluent | `cargo test --locked -p animatrwr --lib -- i18n ui::tools ui::search` | Ask the user to [check focus, language switching and expanded text](docs/viewer-development.md#verify-changes) in a visible window. |
| Preferences | `cargo test --locked -p animatrwr --lib settings::` | Follow the [preference checks](docs/viewer-development.md#add-a-preference-safely) for temporary settings files, malformed input, launch overrides, rollback and restart. |
| Animation and skinning | For [fade maths](crates/bevy_voxel_anim/src/proximity.rs) use `cargo test --locked -p bevy_voxel_anim --lib proximity::tests`. For scheduling use `cargo test --locked -p bevy_voxel_anim --test playback`. | For point layout use the [packing test](crates/bevy_voxel_anim/AGENTS.md#first-checks-from-the-workspace-root). Check affected hosts and [compare poses](.agent/skills/photographrwr/SKILL.md#photograph-a-skeleton) when motion changes. |
| Rendering and exports | Check [matched captures](.agent/skills/photographrwr/SKILL.md#viewer-regression-checks) on a GPU. The HUD fixture uses embedded assets. Outline scenes need vanilla content. | Check transparent PNGs separately. [Sequence conversion](.agent/skills/photographrwr/SKILL.md#convert-the-pngs) also needs PowerShell, FFmpeg and ffprobe. Use a visible window for presentation checks. |
| Performance | [Supervised LAB BENCH](.agent/skills/benchmark-lab-bench/SKILL.md#run-matched-comparisons) needs release builds, installed content, PowerShell, Python 3.11+ and NVIDIA telemetry. Measure same-build variation first. | Hold hardware, backend, workload and pacing fixed. Report median and p95 in ms. [Headless calibration](.agent/skills/benchmark-lab-bench/SKILL.md#choose-the-measurement) covers full-grid playing and paused medians. Confirm marginal results and transitions windowed. |

**GPU evidence.** Compare deterministic outputs with the [approved hashes and matching inputs](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) outside timed runs. Recover only unresolved references. Use the [GPU supervisor](.agent/skills/benchmark-lab-bench/SKILL.md#run-a-single-benchmark) for instrumented workloads. Record adapter, backend, memory recovery and any stop reason. [Investigate a stopped run](.agent/skills/benchmark-lab-bench/SKILL.md#stop-and-resume) before continuing.

**Before handover.** For public APIs, shared dependencies, schedule contracts or GPU layouts, include affected consumers, examples and feature combinations. Run `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` and [both Clippy checks](#rust-and-clippy-checks). List passes, ignored tests, skipped checks and failures separately. For a known failure, preserve the assertion and link the matching evidence and revision. Flag any new difference.

### Rust and Clippy checks

All packages inherit the [workspace lint policy](Cargo.toml). Add `[lints]` with `workspace = true` to each new package. The policy forbids unsafe Rust, enables Clippy’s pedantic group with selected exceptions and denies `unwrap()`, `expect()` and `panic!` in production. The [Clippy configuration](clippy.toml) permits these in tests. Examples follow production rules.

For invalid input or unavailable assets, prefer [typed errors with `thiserror`](docs/architecture.md#error-handling) so callers can inspect the cause and recover.

For an intentional lint exception, put `#[expect(clippy::lint_name, reason = "...")]` on the smallest applicable scope and explain the invariant or required behaviour. This also applies to integration-test helpers outside recognised test functions. Keep intentional stdout local to reports and examples.

Run both checks before submitting changes. The second checks catalogue discovery without Bevy.

```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
```

### Rendering checklist

With RWR installed, run `cargo test --locked -p animatrwr --lib installed_catalog_and_grid -- --ignored --nocapture` to test the installed catalogue without opening a window. Use the filter `installed_package_viewer_and_grid` for explicit animation pairing and optional Workshop content. Report absent packages as skipped. Set `RWR_DIR` to the installation directory if Steam detection is unavailable.

For repeatable outline checks, use the installed vanilla catalogue and a GPU. The example captures eight paused scenes headlessly by default. Choose fresh directories for each run. If no approved manifest exists, capture and review the baseline before changing builds. Otherwise start with the candidate and [compare hashes](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures).

```powershell
cargo build --locked --release --example outline_references
$refs = './target/release/examples/outline_references.exe'
& $refs --output target/references/candidate
# Only for a mismatch, with the verified control available
& $refs --compare target/references/control target/references/candidate --output target/references/diff
```

The GPU-free comparison accepts two capture directories or two 800 × 600 RGB8 PNGs. A pixel mismatch returns a nonzero exit code and saves both images and their difference. Use `--windowed` for a separate presentation check. See the [visual checks](.agent/skills/photographrwr/SKILL.md#viewer-regression-checks) for fixed HUD captures and transparent export tests.

For interactive checks, the user runs `cargo dev` unless they delegate the review. Choose the checks affected by the change.

- Check `soldier_agent_female`, `costume_bat` and `costume_panda` for complete limbs, correct colors and outlines, and no stray point at the origin.
- Check orbit, zoom, clip transitions, pause, frame stepping, and the G/B/C overlays. Confirm model changes retain the selected clip.
- Press F and click both the text and the empty area of a result. Check that the HUD stays behind the picker.
- Toggle X repeatedly. Check the grid, free camera, FPS, playback continuity and return to the selected character.
- Launch with `cargo run -- --rwr-dir missing-directory` to check the embedded Xmas model and flossing clip.
