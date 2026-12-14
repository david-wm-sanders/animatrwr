# Photographrwr — Headless PNG rendering and viewer capture

**Status** — Phase 1 complete · Phase 2 pending · Bevy 0.20.1

Export a posed voxel character as a transparent PNG from the command line or the single-character viewer. Use the existing voxel renderer for both paths so photographs retain the character’s colours, silhouette and black outlines. Keep the dark background in the live viewer and LAB BENCH.

## Progress

Tick each task as it is verified. At each lettered checkpoint, record the revision, command or viewer settings, output location and review findings before continuing.

| Phase | Deliverable | Review |
| --- | --- | --- |
| 1 | [Command-line interface](#phase-1--command-line-interface) | A |
| 2 | [Headless runtime and discovery](#phase-2--headless-runtime-and-discovery) | A |
| 3 | [Transparent PNG capture](#phase-3--transparent-png-capture) | A |
| 4 | [Camera and framing](#phase-4--camera-and-framing) | B |
| 5 | [Animation sampling and sequences](#phase-5--animation-sampling-and-sequences) | C |
| 6 | [Catalogue export](#phase-6--catalogue-export) | D |
| 7 | [F12 viewer capture](#phase-7--f12-viewer-capture) | E |
| 8 | [Verification and documentation](#phase-8--verification-and-documentation) | F |

### Review checkpoints

- [ ] **A · First photograph** — Inspect the same PNG over white, black, a saturated colour and a checkerboard. Resolve any outline or alpha defects before adding camera controls.
- [ ] **B · Framing** — Compare front, oblique and side views in square, portrait and landscape images.
- [ ] **C · Motion** — Review numbered frames from a looping clip and a one-shot. Check timing, endpoints and camera stability.
- [ ] **D · Catalogue** — Reconcile the output files with discovery results and inspect representative models.
- [ ] **E · Interactive capture** — Run `cargo dev` and compare F12 photographs with the live single-character view.
- [ ] **F · Final review** — Record automated checks, rendering evidence, documentation and any limitations.

## Proposed usage

The following PowerShell examples describe the intended interface. CLI exports require an explicit output path. Headless rendering still requires a graphics adapter.

### One photograph

Capture the agent 0.35 seconds into playback.

```powershell
cargo run --release -- --render --model soldier_agent_female --animation running --time 0.35 --output agent.png
```

### Animation sequence

The first command exports each authored keyframe. The second samples playback at 30 frames per second.

```powershell
cargo run --release -- --render --model costume_panda --animation running --sequence --output ./keyframes
cargo run --release -- --render --model costume_panda --animation running --sequence --fps 30 --output ./frames
```

Each directory contains `0001.png`, `0002.png`, `0003.png` and so on. The camera stays fixed across the sequence.

### Entire catalogue

Capture one photograph per compatible model. The default pose is `still` at zero seconds. Supply `--animation` and `--time` to use another shared pose.

```powershell
cargo run --release -- --render --all-models --output ./catalogue
```

Example outputs include `catalogue/costume_panda.png` and `catalogue/soldier_agent_female.png`.

### Custom camera

```powershell
cargo run --release -- --render `
    --model soldier_agent_female --animation running --time 0.35 `
    --width 2048 --height 2048 --yaw 45 --pitch 15 --zoom 1.2 `
    --output portrait.png
```

### Current viewer pose

Press **F12** in single view to save a transparent PNG under `screenshots/`. Press **Space** first to hold a pose for comparison. The photograph uses the current camera and physical viewport dimensions. UI and skeleton lines are excluded.

## Phase 1 — Command-line interface

**Evidence** — The development build, `cargo check --all-targets` and formatting checks for the edited Rust files passed. The executable printed help with examples (exit 0). Eight valid Photographrwr requests reached the temporary validation endpoint (exit 1 pending the Phase 2 runtime). All 41 invalid invocations returned CLI errors (exit 2). The output checks confirmed that existing files were preserved and no images were created.

The [CLI parser](../../src/cli.rs) also passed 18 viewer and benchmark argument combinations covering default startup, both presets, partial grid and sticks, each with and without an explicit installation path. These checks exercised argument parsing without opening a viewer or timing a benchmark.

- [x] Introduce structured parsing with `clap` derive in the [application entry point](../../src/main.rs). Preserve existing viewer, discovery and benchmark invocations.
- [x] Validate mode combinations, dimensions, numeric ranges and output destinations before rendering. Reject non-finite inputs.
- [x] Include examples in `--help` and return actionable errors with a non-zero exit status.

| Argument | Default | Behaviour |
| --- | --- | --- |
| `--render` | Off | Start Photographrwr without a window |
| `--model <name>` | Required for individual exports | Select a discovered model by file stem |
| `--all-models` | Off | Photograph every compatible catalogue model once |
| `--animation <name>` | `still` | Select a clip by name or numeric alias |
| `--time <seconds>` | `0` | Playback time for a single photograph or catalogue pose |
| `--sequence` | Off | Export a complete animation for one model |
| `--fps <rate>` | Authored keyframes | Sample a sequence at a positive frame rate |
| `--output <path>` | Required | PNG filename for one shot, directory for a sequence or catalogue |
| `--overwrite` | Off | Allow replacement of existing output files |
| `--rwr-dir <path>` | Existing discovery | Override the RWR installation directory |
| `--width`, `--height` | `1024` each | Output dimensions in pixels |
| `--yaw`, `--pitch`, `--roll` | `0` each | Horizontal orbit, vertical orbit and camera roll in degrees |
| `--zoom <factor>` | `1.0` | Magnification relative to fitted framing |
| `--fov <degrees>` | `45` | Vertical perspective field of view |
| `--distance <units>` | Automatic | Override fitted camera distance |
| `--target <x,y,z>` | Automatic | Override the orbit centre in world space |
| `--padding <percent>` | `10` | Margin on each side when fitting automatically |

**Acceptance** — Require exactly one of `--model` and `--all-models` for rendering. Reject benchmark/render combinations, catalogue sequences, `--fps` without `--sequence` and explicit `--time` with `--sequence`. Existing viewer and benchmark commands still work.

Suggested commit — `Add Photographrwr command-line options and validation`

## Phase 2 — Headless runtime and discovery

- [ ] Add a Photographrwr plugin using Bevy’s schedule runner with no primary window or Winit event loop. Retain GPU rendering, the asset server and [VoxelAnimPlugin](../../src/plugins/voxel_anim/mod.rs).
- [ ] Share [installation discovery](../../src/discovery.rs), asset loading and [catalogue compatibility checks](../../src/plugins/viewer/catalog.rs) with the viewer. Keep interactive controls, UI and demo spawning out of the headless runtime.
- [ ] Match model stems case-insensitively. Resolve exact clip names and numeric aliases first, then allow unambiguous case-insensitive names.
- [ ] Load only the requested model and shared animation asset for individual exports. Use full-detail geometry for CLI photographs.
- [ ] Report missing installations, missing or ambiguous names, incompatible assets and unavailable GPU resources. Exit cleanly on failure without substituting the embedded demo.

**Acceptance** — A valid CLI request resolves the intended model and clip without opening a window. Failed requests identify the cause and return a non-zero exit status.

Suggested commit — `Introduce headless Photographrwr runtime and shared catalogue loading`

## Phase 3 — Transparent PNG capture

### Transparency options

| Approach | Benefit | Cost or risk |
| --- | --- | --- |
| Transparent RGBA target with 4× MSAA | Reuses the renderer and gives smooth coverage around opaque outlines | Verify alpha through resolve, colour processing and readback |
| 2× supersampling on each axis | Direct control over coverage while downsampling | Four times as many rendered pixels |
| Separate silhouette mask | Explicit control over alpha | Extra rendering and compositing pass |
| Background colour removal | Simple post-processing | Can erase model colours and leave fringes |

Start with **native RGBA capture and 4× MSAA**. Use the first review to decide whether supersampling is needed.

- [ ] Render a known pose with a temporary front-facing camera to an RGBA8 sRGB image cleared to transparent black. Keep the [main and outline passes](../../src/plugins/voxel_anim/skinned_billboard.wesl) together.
- [ ] Isolate the capture camera and character with render layers. Explicitly direct UI to the live camera and exclude diagnostic gizmos.
- [ ] Wait for asset readiness, pose evaluation and GPU preparation. Request one asynchronous image readback at a time and associate it with the intended shot. Handle failure and timeout without saving a blank or stale image.
- [ ] Adapt the [capture example](../../examples/outline_references.rs) to preserve RGBA throughout. Promote `png` to a runtime dependency in [Cargo.toml](../../Cargo.toml).
- [ ] Verify whether readback colours are premultiplied. Where needed, convert to straight alpha in linear colour space before encoding sRGB. Handle zero alpha safely.
- [ ] Encode 8-bit RGBA PNGs. Write temporary files and publish completed images respecting the overwrite policy. Clean up after errors.

```mermaid
flowchart LR
    A[Load assets] --> B[Evaluate pose]
    B --> C[Set camera]
    C --> D[Render RGBA]
    D --> E[Read back image]
    E --> F[Save PNG]
    F --> G{More photographs?}
    G -->|Yes| B
    G -->|No| H[Finish]
```

**Acceptance · Checkpoint A** — The background is fully transparent, interiors and black outlines are opaque, and partially covered edge pixels composite cleanly. If necessary, evaluate 2× supersampling with linear premultiplied downsampling before proceeding.

Suggested commit — `Render voxel characters to transparent offscreen PNG images`

## Phase 4 — Camera and framing

- [ ] Reuse [posed bone bounds](../../src/plugins/voxel_anim/bounds.rs) and include the billboard and outline extent.
- [ ] Start on positive Z looking towards the posed centre, matching the orientation of the [single viewer](../../src/plugins/viewer/camera.rs). Use Y as world up.
- [ ] Fit horizontal and vertical extents using aspect ratio, vertical field of view and padding. Set near and far clipping planes to enclose the character.
- [ ] Support target, orbit angles, roll, distance and zoom overrides. Document their units and interactions in CLI help.
- [ ] For sequences, evaluate bounds across all requested samples before capture. Use one fixed camera for the entire sequence. Fit catalogue photographs independently per model.

**Acceptance · Checkpoint B** — Automatic framing includes the complete outlined character at each aspect ratio. Camera overrides give predictable results. Verify the sequence fit with moving poses at checkpoint C.

Suggested commit — `Add automatic character framing and configurable Photographrwr cameras`

## Phase 5 — Animation sampling and sequences

- [ ] Reuse [clip sampling and skinning](../../src/plugins/voxel_anim/animation.rs). Evaluate explicitly requested poses independently of render-loop speed.
- [ ] For a single photograph, convert playback seconds using the authored clip speed. Apply normal looping or one-shot endpoint behaviour and hold the pose until capture completes.
- [ ] For `--sequence` alone, export each authored keyframe in chronological order.
- [ ] For `--sequence --fps`, calculate each timestamp from its frame index and rate. Match viewer interpolation and the clip speed multiplier.
- [ ] Export one complete loop without a duplicate seam. Include a non-looping clip’s final pose exactly once. Export a single image for a single-frame or zero-duration clip. Report unsupported speeds clearly.
- [ ] Number files from one with at least four digits. Advance after a successful save and report progress and the final frame count.

**Acceptance · Checkpoint C** — Repeat runs give matching poses, dimensions, filenames and counts. Verify a large movement stays in frame without camera drift, recentering or zoom changes.

Suggested commit — `Export deterministic animation keyframes and fixed-rate PNG sequences`

## Phase 6 — Catalogue export

- [ ] Walk the discovered catalogue in stable order. Apply one shared animation, playback time, camera configuration and output resolution.
- [ ] Use each model’s file stem as its PNG name. Detect destination collisions before rendering and honour `--overwrite`.
- [ ] Process one model at a time. Reuse the camera, target and shared animation asset. Release each completed model’s handles and derived geometry when no longer needed.
- [ ] Report progress by model. Continue after individual failures where possible, list skipped or failed entries and summarise successful outputs. Return a non-zero exit status if requested photographs failed.

**Acceptance · Checkpoint D** — Each compatible discovered model has one valid PNG. Reconcile counts against the current installation and verify that completed models do not accumulate in the geometry cache.

Suggested commit — `Export transparent photographs of the complete model catalogue`

## Phase 7 — F12 viewer capture

- [ ] Add `F12: Save photograph` under `SPECIAL:` in the [viewer HUD](../../src/plugins/viewer/ui/hud.rs). Support discovered characters and the embedded fallback. Suppress capture during search, LAB BENCH and automated runs.
- [ ] Snapshot the selected character’s evaluated pose, including cross-fades, current mesh and point buffer, hollowing mode, skinning bypass, colour settings and both material passes.
- [ ] Copy the current camera transform, projection and physical viewport dimensions. Use the shared offscreen pipeline so the live background, UI and skeleton lines stay out of the PNG.
- [ ] Allow playback to continue during readback. Hold snapshot resources until completion, prevent overlapping requests and release temporary entities and assets on success or failure.
- [ ] Save under `screenshots/` with unique filesystem-safe names such as `soldier_agent_female_running_0001.png`. Give brief feedback with the saved path or error.

**Acceptance · Checkpoint E** — Use `cargo dev` to compare the live view and exported images while playing, paused, blending clips and displaying the bind pose. Check camera alignment, colour modes and hollowing. Confirm the viewer stays visible without UI flicker.

Suggested commit — `Capture transparent single-view photographs with F12`

## Phase 8 — Verification and documentation

- [ ] Test CLI defaults, argument conflicts, invalid values, name resolution and output collisions.
- [ ] Test timing, interpolation, speed, loop seams, one-shot endpoints and numbering.
- [ ] Test framing at multiple aspect ratios and check PNG dimensions, colour channels, alpha, failure handling and resource cleanup.
- [ ] Compare equivalent viewer and headless captures at 512, 1024 and 2048 pixels. Inspect representative models and verify the full installed catalogue for missing, empty or duplicate output.
- [ ] Confirm the normal viewer and LAB BENCH retain their dark backgrounds and controls.
- [ ] Document the CLI, camera conventions, transparency, frame timing, output naming and F12 in the [README](../../README.md).
- [ ] Run the project checks and record outcomes.

```powershell
cargo fmt --check
cargo check
cargo test
```

**Acceptance · Checkpoint F** — Record the checks and reviewed outputs below, including any limitations and follow-up decisions.

Suggested commit — `Verify Photographrwr exports and document headless rendering`

## Review log

| Checkpoint | Revision | Command or settings | Evidence and decision |
| --- | --- | --- | --- |
| A · Transparency | | | |
| B · Camera | | | |
| C · Sequences | | | |
| D · Catalogue | | | |
| E · F12 | | | |
| F · Verification | | | |

## Future possibilities

Consider orthographic sprite rendering, turntables, sprite sheets, custom backgrounds, batch configuration, animation ranges and catalogue-wide sequences separately. Numbered PNGs can be assembled into GIFs with external tools.
