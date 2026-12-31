---
name: photographrwr
description: Render transparent voxel character PNGs and animation sequences with Photographrwr, then convert and verify animated WebP, GIF or H.264 MP4 exports.
---

# Photographrwr

Run from the repository root. Headless rendering needs a graphics adapter, Rust for the Cargo commands and a compatible RWR package. For existing numbered PNGs, skip directly to conversion.

```mermaid
flowchart TD
    A[Choose model, clip and camera] --> B{Output}
    B -->|Pose| C[Transparent PNG]
    B -->|Motion| D[Numbered PNGs]
    D --> E{Delivery format}
    E --> F[WebP with optional background]
    E --> G[GIF with solid background]
    E --> H[MP4 with solid background]
    C --> I[Verify output]
    D -->|Frames only| I
    F --> I
    G --> I
    H --> I
```

## Select a package and library

Default to `game/vanilla` with its own clips. For other content, copy a qualified key from inventory and check the exact pairing. Repeat the same [root flags](../../../README.md#packages-and-workshop) for every command. An explicit library overrides local animations. Packages without a local library require an explicit choice.

```powershell
cargo run --release -- packages list
cargo run --release -- packages check game/vanilla.winter --animations-from game/vanilla
cargo run --release -- render catalogue -p game/vanilla.winter --animations-from game/vanilla -o ./renders/winter
```

Record both keys and the reported origin. Each export uses only the selected package's models. Choose separate directories for different pairings, since filenames can repeat. For F12 comparisons, non-vanilla package filenames include a sanitised package prefix. Embedded and vanilla shots keep the original naming.

## Render the requested pose or sequence

Omitted graphics flags and `--graphics auto` prefer High with Standard outlines. Check stderr for Classic fallback on unsupported devices, image sizes or models. A sequence keeps one renderer. A catalogue can change renderer between subjects. Pin an explicit profile for hash comparisons.

Use `--glow` only when the user wants a steady cyan selection halo. Shots, sequences and catalogues require High or Ultra for this effect. Auto requires High when the flag is present. Skeleton overlay is compatible. Check the transparent margins at the requested size because the 12 px radius and blur do not change camera fitting. For a matched F12 check, the live actor must have the same glow at keypress.

For Classic outlines use `--graphics low` for vertex/direct. Use `--graphics medium` for compute/direct and add `--submission indirect` for CPU-built multi-draw. These three paths also work in `outline_references`. Skeleton-only shots have no voxel submission.

For Standard outlines choose `--graphics high` for hardware coverage or `--graphics ultra` for compute rasterisation. Leave submission on auto. Both require 4× MSAA and linear RGBA16F. Ultra also needs subgroups and 64-bit shader atomics. Require the selected route on every voxel frame. Check the saved image against F12 with default appearance, a paused pose and matching camera. F12 freezes custom ink and excludes F7 previews and proximity. High photographs draw every point directly. Use the [live visibility checks](../../../tools/voxel-visibility/README.md#try-high-in-the-viewer) to test compaction. GPU-built indirect remains exclusive to the viewer and LAB BENCH.

Use a unique model file stem without its extension. Matching ignores ASCII case. Resolve collisions with an exact XML path relative to `models/`, e.g. `render shot "winter/agent.xml" -o ./renders/agent.png`. An exact animation name or numeric alias wins, followed by an unambiguous case-insensitive match. Quote names containing spaces. Defaults are `still` at zero seconds. If the library lacks `still`, select an available clip explicitly.

```powershell
# Front view at 0.35 seconds of playback
cargo run --release -- render shot soldier_agent_female -a running -t 0.35 -o ./renders/agent.png

# Authored poses
cargo run --release -- render sequence costume_panda -a running -o ./renders/keyframes

# Elevated, isometric-style perspective for smooth playback
cargo run --release -- render sequence costume_panda -a running --fps 30 --yaw 45 --pitch 30 --fov 15 -o ./renders/panda

# One independently framed still per compatible model
cargo run --release -- render catalogue -o ./renders/catalogue
```

- Pass `-o/--output` a PNG path for a pose or a fresh directory for a sequence or catalogue. Use `--overwrite` only for intended replacements. It does not remove stale frames from longer sequences.
- Use `-t/--time` for a shot or a shared catalogue pose. Playback time accounts for clip speed, wraps looping clips and holds a finished one-shot at its endpoint.
- Use `render sequence <MODEL>` without `--fps` for authored keyframes. A duplicate closing pose is omitted for loops. Add `--fps 30` for evenly sampled playback including the speed multiplier. Check the loop seam or final one-shot pose. Static clips can produce just one image.

## Photograph a skeleton

Choose `--skeleton overlay` for a bone-coloured overlay that stays visible through the model or `--skeleton only` for a transparent skeleton layer. Add `--joint-markers` to either for a small shaded sphere per particle. These switches work with single shots, sequences and catalogue exports.

```powershell
cargo run --release -- render sequence costume_panda -a running --fps 30 --skeleton overlay --joint-markers -o ./renders/overlay
cargo run --release -- render sequence costume_panda -a running --fps 30 --skeleton only --joint-markers -o ./renders/skeleton
```

Keep the package, model, animation, sampling, camera and marker settings identical for aligned layers. Both skeleton modes fit the combined geometry. Compare opaque skeleton pixels against the corresponding overlay frame and check the silhouette for trails. F12 omits skeletons, even with the viewer's green lines visible.

## Frame the character

The default perspective camera looks from +Z with +Y up. Automatic framing fits the whole pose or all sequence samples with one fixed camera.

| Arguments | Defaults and interaction |
| --- | --- |
| `-s/--size WIDTHxHEIGHT` | 1024 × 1024 pixels. Both dimensions must be positive. |
| `--camera` | `front` (+Z), `back` (−Z), `left` (+X), `right` (−X), `top` (+Y) or `oblique` (45° yaw, 35.264° pitch). Left and right use the vanilla character's bind pose. |
| `--yaw`, `--pitch`, `--roll` | Explicit angles override the corresponding preset axes in either argument order. For example, `--camera oblique --pitch 0` retains only the 45° yaw. Roll defaults to zero. Positive yaw moves towards +X, pitch raises the camera and roll turns it clockwise. |
| `--fov`, `--padding` | 45° vertical field of view and 5% margin per side before zoom. Use 0 < FOV < 180 and 0 ≤ padding < 50. |
| `--target "0,28,0"` | Example world-space orbit centre. Defaults to the fitted centre. |
| `--distance` | Positive camera distance in world units replaces automatic fitting and ignores padding. |
| `--zoom` | Positive optical magnification at fixed distance. Default 1. Values above 1 can crop even an automatically fitted pose. |

If limbs clip, remove the distance and target overrides, restore zoom to 1 and inspect the widest pose before changing padding.

## Convert the PNGs

Use Windows PowerShell 5.1 or PowerShell 7 with `ffmpeg` and `ffprobe` on PATH. Check available encoders with `ffmpeg -hide_banner -encoders`. Select the requested format by filename.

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

- **Timing** — Match `-Fps` (default 30) to the render rate. Frames must start at `0001.png` with no gaps and have identical dimensions. Exporting without `--fps` gives authored keyframes, which the converter plays at equal intervals. GIF rounds delays to hundredths of a second, so 25 FPS is exact and 30 FPS is approximate.
- **Background** — Add `-Background white` or `-Background '#263238'` to composite any format over a solid colour. Quote hexadecimal colours in PowerShell. MP4 pads odd widths or heights by one pixel on the right or bottom.
- **Playback** — For WebP and GIF, `-Loop 3` plays three times, `-Loop 1` plays once and `-Loop 0` repeats forever.
- **Existing files** — Add `-Overwrite` to replace an existing animation after successful encoding. The converter leaves the PNGs untouched.

## Verify and report

For a catalogue export, compare output stems with the selected roster and reconcile skips and failures with the check report and final summary. A failed batch can leave valid PNGs alongside per-file errors. Report partial output and the exit code. For renderer changes, run `cargo test -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1` for headless GPU checks and `cargo test -p animatrwr --lib f12_preserves_pose -- --ignored` for embedded viewer capture. With vanilla installed, also run `cargo test -p animatrwr --lib f12_preserves_frozen_ranges -- --ignored` to check switching models during a capture.

1. Confirm the render exited successfully. Check contiguous, equal-sized frames from `0001.png` and compare the first, widest and final poses for stable framing.
2. Inspect transparent PNGs and WebP over black, white, a saturated colour and a checkerboard. Check partially covered edges, opaque outlines and moving silhouettes for trails.
3. For GIF or MP4, inspect stream metadata and play the file through the end. Replace the filename below as needed.

```powershell
ffprobe -v error -show_entries stream=codec_name,width,height,pix_fmt,nb_frames,duration -of default=noprint_wrappers=1 ./renders/panda.mp4
```

4. Compare duration with frame count divided by the conversion rate, allowing for format rounding. For animated WebP, use a browser if FFprobe reports zero dimensions. Inspect the WebP ANIM loop count and ANMF delays in milliseconds when timing matters. Identical frames may merge while preserving duration.
5. Report source model, clip, camera options, rate, frame count, file paths, sizes and verification limits. Keep the PNGs available for re-encoding.

## Viewer regression checks

Use the [outline example](../../../examples/outline_references.rs) for the viewer's dark background and depth ordering. Keep `render shot` and F12 for transparent RGBA. Keep [timed benchmarks](../benchmark-lab-bench/SKILL.md) separate.

1. Look for an approved [capture manifest](../smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) in the experiment plan. If one exists, start with the candidate. Otherwise capture the control before changing the renderer, review all eight scenes and record their hashes and settings.
2. For each build you need, run `cargo build --release --locked --example outline_references`. Capture the candidate with `./target/release/examples/outline_references.exe --output target/references/after`. Use `before` for a new control. Choose fresh directories. Capture needs a GPU and vanilla catalogue. Supply the installation directory as an optional positional argument. The default is headless. Use `--windowed` for a separate [presentation check](../../../README.md#rendering-checklist).
3. Compare the candidate directory with the approved manifest using matching relative paths. An exact match skips historical rendering and extraction. For mismatches, check inputs, adapter, MSAA, scale and camera. Locate retained originals, [restore a verified archive](../smart-cargo-target-dir-cleaning-strategy/references/captures.md#archive-and-restore-captures) or replay unresolved controls. Verify recovered bytes against the baseline before using them.
4. PNG encoders can produce different bytes for identical pixels. For a changed scene, pass its two RGB8 filenames to `--compare`. For the complete set, run `./target/release/examples/outline_references.exe --compare target/references/before target/references/after --output target/references/diff` using the actual control directory. This checks the grid, two depth swaps and five single-character views without launching Bevy. Investigate nonzero exits and inspect `control.png`, `candidate.png` and `difference.png` for each pixel mismatch.

For the HUD, these opt-in GPU tests use the embedded character at a fixed pose, 60 FPS and Quick progress 20/30. Neither Steam nor an RWR installation is required. Omit the environment variable to check stability without saving files.

```powershell
$env:ANIMATRWR_HUD_OUTPUT = 'target/references/hud'
cargo test --locked -p animatrwr --lib hud_reference -- --ignored --test-threads=1
Remove-Item Env:ANIMATRWR_HUD_OUTPUT
```

Inspect `hud-en-GB.png` and `hud-en-XA.png` at 800 × 600. Use `--compare` with two individual filenames to compare the same locale across builds. The directory mode expects all eight outline scenes. The comparator accepts RGB8 only, so use the transparent export and F12 tests above to check alpha.

## Resolve failures

- **Discovery or clip selection** — Append `--rwr-dir "C:/path/to/Running With Rifles"` for a manual installation. Check compatibility and exact spelling in the viewer. The headless renderer cannot substitute the embedded demo.
- **Output conflicts or gaps** — Choose a new directory and render the complete sequence. A converter overwrite cannot repair missing frames or discard stale ones.
- **Encoder unavailable** — Use an [FFmpeg build](https://ffmpeg.org/download.html) containing the required encoder. Check which executable resolves first with `Get-Command ffmpeg`. Preserve the requested format and alpha requirements.
- **Destination locked** — Close any player holding the output or choose a different destination. Preserve the last good export.

See [catalogue loading](../../../crates/rwr_catalog/src/integration.rs), [pose evaluation](../../../crates/bevy_voxel_anim/src/animation.rs), the [renderer](../../../src/plugins/photographrwr/) and the [conversion script](../../../scripts/Convert-Sequence.ps1) for implementation details.
