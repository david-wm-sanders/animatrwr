# Photographrwr — Headless PNG rendering and viewer capture

**Status** — Complete · All six checkpoints complete · Bevy 0.20.1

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

- [x] **A · First photograph** — Inspect the same PNG over white, black, a saturated colour and a checkerboard. Resolve any outline or alpha defects before adding camera controls.
- [x] **B · Framing** — Compare front, oblique and side views in square, portrait and landscape images.
- [x] **C · Motion** — Review numbered frames from a looping clip and a one-shot. Check timing, endpoints and camera stability.
- [x] **D · Catalogue** — Reconcile the output files with discovery results and inspect representative models.
- [x] **E · Interactive capture** — Run `cargo dev` and compare F12 photographs with the live single-character view.
- [x] **F · Final review** — Record automated checks, rendering evidence, documentation and any limitations.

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

The [CLI parser](../../../src/cli.rs) also passed 18 viewer and benchmark argument combinations covering default startup, both presets, partial grid and sticks, each with and without an explicit installation path. These checks exercised argument parsing without opening a viewer or timing a benchmark.

- [x] Introduce structured parsing with `clap` derive in the [application entry point](../../../src/main.rs). Preserve existing viewer, discovery and benchmark invocations.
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
| `--padding <percent>` | `5` | Margin on each side when fitting automatically |

**Acceptance** — Require exactly one of `--model` and `--all-models` for rendering. Reject benchmark/render combinations, catalogue sequences, `--fps` without `--sequence` and explicit `--time` with `--sequence`. Existing viewer and benchmark commands still work.

Suggested commit — `Add Photographrwr command-line options and validation`

## Phase 2 — Headless runtime and discovery

Prepare one full-detail character for offscreen rendering without opening a window. Discovery still scans the catalogue. An individual request loads only the selected model and the shared animation asset.

### Stage 1 — Extract shared catalogue infrastructure

- [x] Move `DiscoveredRwrFiles` and RWR asset source configuration into [the shared catalogue](../../../src/catalog.rs). Re-export the existing viewer API so current callers continue to work.
- [x] Add a fallible entry point for [installation discovery](../../../src/discovery.rs). Preserve the cause of missing installations, invalid overrides and failed directory scans.
- [x] Share XML asset requests, conversion to typed assets, animation particle validation and model compatibility checks. Preserve discovery order and the viewer’s compatibility rules.
- [x] Keep embedded fallback, interactive selection, grid transitions and viewer loading state in the [viewer catalogue](../../../src/plugins/viewer/catalog.rs).

**Evidence** — `cargo check --all-targets` and formatting checks for the edited Rust files passed. All four catalogue tests passed with `cargo test --features bevy/dynamic_linking --lib catalog::`, covering invalid overrides, scan failures, discovery order, default selection and fallback for incompatible animations. The user confirmed the viewer passed manual review with `cargo dev`.

**Acceptance** — Both modes use the shared infrastructure. The viewer can still fall back to the embedded character.

Suggested commit — `Extract shared RWR catalogue discovery and asset validation`

### Stage 2 — Resolve model and animation selections

- [x] Match complete model file stems case-insensitively before requesting model assets. Reject partial names. List matching paths when multiple candidates share a stem.
- [x] Look up exact clip names and existing numeric aliases first. For case-insensitive matches, require one distinct clip index and retain a valid lookup key for playback.
- [x] For individual shots and sequences, request only the resolved model XML and shared animation XML. Reject incompatible skeletons, empty voxel clouds and invalid animation data.
- [x] For `--all-models`, retain ordered candidate paths and resolve the shared animation. Report the candidate count and clip. Phase 6 will process the models sequentially.

**Evidence** — Five [selection tests](../../../src/plugins/photographrwr/tests.rs) and four catalogue tests passed, along with `cargo check --all-targets` and formatting checks on the edited files. An in-memory RWR source verified one model request for an individual selection and zero for a catalogue selection. Stage 3 will connect the CLI to the runtime. Installed-game acceptance checks remain scheduled for Stage 6.

**Acceptance** — A request such as `--model SOLDIER_AGENT_FEMALE --animation running` resolves the intended assets without loading the whole catalogue.

Suggested commit — `Resolve Photographrwr model and animation selections from discovered assets`

### Stage 3 — Start the windowless Bevy runtime

- [x] Route `--render` to a separate setup path in the [entry point](../../../src/main.rs) before constructing the interactive viewer. Pass validated CLI settings to `PhotographrwrPlugin` through a dedicated request type.
- [x] Add the plugin under `src/plugins/photographrwr/`. Follow Bevy 0.20.1’s `examples/app/headless_renderer.rs` for windowless startup.
- [x] Set `WindowPlugin.primary_window` to `None`, use `ExitCondition::DontExit`, disable `WinitPlugin` and drive the app with `ScheduleRunnerPlugin`.
- [x] Retain the asset server, rendering sub-app, GPU device, material and shader infrastructure and [VoxelAnimPlugin](../../../src/plugins/voxel_anim/mod.rs).
- [x] Exclude viewer and LAB BENCH plugins, interactive cameras, controls, search, HUD and embedded demo spawning.

**Evidence** — `cargo test --features bevy/dynamic_linking --bin animatrwr photographrwr_loads_without_a_window -- --ignored` passed on an RTX 5070 Ti with Vulkan. The schedule loaded in-memory animation XML with a render sub-app and GPU device, zero windows and zero cameras. The runtime deliberately exits non-zero after loading until capture is available. All nine focused catalogue and selection tests, `cargo check --all-targets` and formatting checks on the edited files passed. Installed-game checks remain scheduled for Stage 6.

**Acceptance** — The application advances loading and GPU preparation without creating a window, requesting input or exiting because no window exists.

Suggested commit — `Add windowless Bevy runtime for Photographrwr`

### Stage 4 — Prepare the selected character

```mermaid
flowchart LR
    A[Discover] --> B[Load assets] --> C[Validate]
    C --> D[Spawn character] --> E[Prepare geometry] --> F[Ready]
    C -->|All models| G[Catalogue ready]
```

- [x] Retain strong asset handles while loading asynchronously. Check both load states for failure, validate XML types and particle compatibility, then move the parsed assets into typed collections.
- [x] Spawn one character through the existing [spawn pipeline](../../../src/plugins/voxel_anim/spawn.rs) with hollowing disabled. Pause at the start of the resolved clip. Phase 5 handles requested timestamps and sequences.
- [x] Wait for skeleton creation and both main and outline passes. Check mesh, point buffer and material handles and confirm GPU and source voxel counts agree.
- [x] Retain the prepared character and request at the handoff to Phase 3. The catalogue path reaches readiness after shared clip validation without spawning a grid.
- [x] Print a preparation summary and exit automatically. Until PNG capture is available, return a non-zero status even after successful preparation so scripts cannot mistake it for a completed export.

**Evidence** — The Stage 3 windowless test now prepares an in-memory one-voxel character on Vulkan. It verified the resolved clip paused at zero, two render children, successful preparation and a non-zero exit while PNG capture is pending. The runtime checked matching mesh and buffer handles, both material passes and full voxel counts before extraction. All nine focused tests passed, including catalogue readiness without queuing a character. `cargo check --all-targets` and formatting checks passed. Installed-game checks remain scheduled for Stage 6.

Example diagnostic for an individual request

```text
Photographrwr
Mode: Single photograph
Model: soldier_agent_female
Animation: running
Voxels: 2,009
Resolution: 1024 x 1024
Output: agent.png

Character prepared successfully.
PNG capture is pending Phase 3.
```

**Acceptance** — The prepared character has the requested clip and full-detail geometry for both draws. The diagnostic distinguishes readiness from a failed load or a completed photograph.

Suggested commit — `Prepare selected voxel characters for headless photography`

### Stage 5 — Handle failures and shutdown

- [x] Route terminal failures to stderr and exit once with a non-zero status. Use Bevy’s application exit mechanism once the schedule is running. Never substitute the embedded demo for a CLI request.
- [x] Cover GPU adapter and device failures during startup, including Bevy’s missing-adapter panic path before scheduled systems can run.
- [x] Enforce a 30-second preparation timeout from application startup, excluding compilation. Identify the stalled stage and stop processing.

| Failure | Diagnostic |
| --- | --- |
| Missing installation or invalid override | Suggest `--rwr-dir` or identify the invalid path |
| Missing model directory or shared animation XML | Identify the path and discovery failure |
| Missing or ambiguous model or clip | Include the requested name and conflicting candidates where applicable |
| Unreadable, malformed or unexpected XML | Include the asset path and loader, parser or type error |
| Incompatible skeleton or empty geometry | Report expected and actual particle counts or missing renderable voxels |
| Spawn failure | Propagate the existing character spawn failure reason |
| GPU initialisation or timeout | Identify adapter or device failure, or the stalled preparation stage |

**Acceptance** — Failed requests terminate with actionable diagnostics. Loading and preparation cannot wait indefinitely.

Suggested commit — `Handle Photographrwr discovery and character preparation failures`

### Review checkpoint — Before Stage 6

- [x] Run `cargo check --all-targets`, check formatting of affected Rust files and build with `cargo build --features bevy/dynamic_linking`.
- [x] Record implementation progress and outstanding issues here. **Stop for review before running acceptance tests or committing implementation changes.**

**Stage 5 evidence** — All three checkpoint commands passed, along with 12 focused catalogue and Photographrwr tests and the in-memory Vulkan smoke test. Unit tests simulated adapter and device panics, an expired deadline and competing failures. The CLI starts a shared 30-second deadline before discovery. Scheduled failures use Bevy’s `AppExit`. A CLI watchdog allows one further second for shutdown before forcing an exit if startup or a frame is blocked.

**Outstanding** — No hardware failure or actual driver hang was induced. Bevy’s panic hook may print the original startup panic before the Photographrwr diagnostic. Installed-game acceptance checks await approval. Successful preparation still exits non-zero until Phase 3 adds PNG capture.

### Stage 6 — Acceptance testing after approval

#### Successful preparation

- [x] Verify automatic installation discovery and an explicit `--rwr-dir` override.
- [x] Prepare `soldier_agent_female` with `running` and `costume_panda` with `still`.
- [x] Exercise case-insensitive model and clip names and numeric animation aliases.
- [x] Confirm only the requested model and shared animation load for an individual request. Check equal GPU and source counts and both render passes.
- [x] Confirm no window appears, the readiness diagnostic is correct and the process shuts down automatically with the temporary Phase 2 status.
- [x] Verify `--all-models` reports the ordered candidate count and resolved clip without loading every model.

#### Failure handling

- [x] Exercise missing installations, invalid overrides and missing asset directories.
- [x] Test unknown and ambiguous model and animation names.
- [x] Test missing, malformed and wrong-type assets, incompatible particle counts and empty geometry.
- [x] Simulate a preparation timeout and unavailable GPU resources. Verify the reported cause, non-zero exit and absence of fallback.

#### Regression checks

- [x] Confirm normal viewer startup, embedded fallback and existing benchmark argument handling.
- [x] Run focused catalogue, loading and character spawning tests.
- [x] Record commands, resolved assets, counts, exit statuses and findings here. Tick verified tasks and check in for sign-off.

#### Stage 6 results · 8025089

Tested on Windows with the dynamic debug build, RTX 5070 Ti and Vulkan. Steam discovery found `C:\Program Files (x86)\Steam\steamapps\common\RunningWithRifles`. The same path was passed as `$root` for the override. The shared `models/soldier_animations.xml` contained 556 clips.

Each row used `target/debug/animatrwr.exe --render` with the arguments below. All five runs prepared successfully, showed no viewer window and exited automatically with code 1 and the Phase 3 notice. No PNG was written.

| Arguments | Resolved subject and clip | GPU / source voxels |
| --- | --- | --- |
| `--model soldier_agent_female --animation running --output target/stage6.png` | soldier_agent_female · running | 2,009 / 2,009 |
| `--rwr-dir "$root" --model costume_panda --animation still --output shot.png` | costume_panda · still | 2,914 / 2,914 |
| `--model SOLDIER_AGENT_FEMALE --animation RUNNING --output shot.png` | soldier_agent_female · running | 2,009 / 2,009 |
| `--model costume_panda --animation 0 --output shot.png` | costume_panda · 0 (walking) | 2,914 / 2,914 |
| `--all-models --output catalogue` | 267 candidates · still | No character spawned |

The runtime checks equal counts and shared geometry for the main and outline passes before reporting readiness. In-memory tests verified request scope, candidate ordering and zero model loads for catalogue preparation. Discovery still scans XML candidates. The windowless GPU test passed with no window or camera.

**Failure cases** — Temporary RWR trees exercised a nonexistent root, a file as the override, missing models directory, missing shared animation, unknown and ambiguous model and clip names, malformed model and animation XML, a model in the animation file, incompatible particle counts (2 vs 1) and empty geometry. All 13 cases exited 1 with the expected cause, no fallback and no output. The installed Steam library was left intact.

Setting `WGPU_BACKEND=gl` for one process reproduced an unavailable adapter. Bevy printed its original panic before the GPU diagnostic and exit 1. In a temporary source copy, forcing the deadline to expire at XML loading produced the stage-specific timeout diagnostic and exit 1. A blocked driver and the watchdog’s forced exit were not exercised.

**Viewer regressions** — Normal startup selected soldier_agent_female from 267 usable models. An invalid `--rwr-dir` selected the embedded fallback. `--benchmark --standard --partial-grid --sticks` opened LAB BENCH with partial grid enabled. Each test window exited 0 when closed after startup. No timed benchmark was completed.

**HUD regression resolved** — The initial focused run passed 15 of 16 tests. The fallback round-trip expected the old voxel label. Updated the [viewer tests](../../../src/plugins/viewer/tests.rs) to check the GPU count alone at full detail, both counts and the reduction percentage with hollowing, and the placement of benchmark progress. `cargo test --features bevy/dynamic_linking --lib` passed all 65 enabled tests with two ignored. Formatting passed.

**Phase 2 acceptance** — Photographrwr reliably discovers, resolves, loads and prepares the intended character without a window. Failed requests identify the cause and terminate. Checkpoint A remains open until Phase 3 produces a transparent PNG for visual review.

## Phase 3 — Transparent PNG capture

### Transparency options

| Approach | Benefit | Cost or risk |
| --- | --- | --- |
| Transparent RGBA target with 4× MSAA | Reuses the renderer and gives smooth coverage around opaque outlines | Verify alpha through resolve, colour processing and readback |
| 2× supersampling on each axis | Direct control over coverage while downsampling | Four times as many rendered pixels |
| Separate silhouette mask | Explicit control over alpha | Extra rendering and compositing pass |
| Background colour removal | Simple post-processing | Can erase model colours and leave fringes |

Start with **native RGBA capture and 4× MSAA**. Use Bevy’s `Screenshot::image` for the offscreen target. The [capture example](../../../examples/outline_references.rs) photographs the primary window and writes RGB. Leave it unchanged. Read RGBA directly from `ScreenshotCaptured` because Bevy’s `save_to_disk` drops alpha for 8-bit images.

Run basic checks after each stage and pause for review before committing and continuing. Reserve the full acceptance suite for Stage 6.

### Stage 1 — Create the offscreen render target

- [x] Add a capture module to the [Photographrwr plugin](../../../src/plugins/photographrwr/mod.rs). Create a single-sample `Rgba8UnormSrgb` image with the required render and capture usages. Retain its handle throughout capture.
- [x] Honour `--width` and `--height` (default 1024 × 1024). Target the image with a temporary perspective camera using the [single viewer’s initial front-facing placement](../../../src/plugins/viewer/camera.rs).
- [x] Set a camera-specific transparent black clear colour and 4× MSAA. Preserve the dark backgrounds in both interactive views.
- [x] Update the headless smoke test to verify character preparation, camera target, dimensions, format, clear colour and MSAA with no windows.

**Verification** — `cargo check --all-targets` and eight Photographrwr library tests passed. The windowless Vulkan smoke test verified the 640 × 480 camera and target configuration on an RTX 5070 Ti. The user confirmed `cargo dev` passed. Pixel readback follows in Stage 3.

**Scope** — Capture one full-detail model at the selected animation’s initial pose. Return clear errors for custom camera settings, non-zero playback time, sequences and catalogue exports until their respective phases support them.

Suggested commit — `Create a transparent offscreen render target for Photographrwr`

### Stage 2 — Isolate the photographed character

- [x] Assign a dedicated render layer to the camera and both [voxel draws](../../../src/plugins/voxel_anim/skinned_billboard.wesl). Preserve full geometry, colours, opaque black outlines and shared depth.
- [x] Exclude diagnostic gizmos and ordinary scene entities. Headless mode already excludes UI. Route UI explicitly to the live camera when adding F12 in Phase 7.
- [x] Make capture setup reusable with a future snapshot of the live character.
- [x] Verify both draws share the camera layer, default-layer entities are excluded and playback remains paused at zero seconds. Run existing voxel rendering and preparation tests.

**Verification** — `cargo check --all-targets` passed. Library tests recorded 65 passes and two ignored tests. The headless Vulkan smoke test confirmed both meshes share the camera’s non-default layer, exclude layer 0 and remain paused at zero seconds. Stage 3 will verify rendered pixels.

Suggested commit — `Isolate Photographrwr character rendering on a dedicated layer`

### Stage 3 — Capture the rendered image

- [x] Replace the exit after successful single-character preparation with a capture lifecycle. Wait for pose evaluation, GPU assets, the target and rendering pipelines. Allow a complete rendered frame after readiness. Avoid relying solely on a fixed warm-up delay.
  - **Step 1 verification** — The Vulkan smoke test reached frame readiness at 640 × 480. A unit test verified that lost readiness restarts the wait. Library tests recorded 66 passes and two ignored tests. Screenshot requests and pixel checks remain pending.
- [x] Spawn one `Screenshot::image` request and observe `ScreenshotCaptured`. Match the request entity to the active photograph. Allow only one outstanding request.
- [x] Validate dimensions, pixel format, byte length and foreground coverage. Retain valid RGBA data in memory for encoding.
- [x] Extend timeout and shutdown handling through capture. Reject blank or stale results without saving.
- [x] Capture the in-memory test character headlessly and verify foreground and transparent background pixels. Test unrelated events, duplicate requests, missing data and timeout handling.

**Steps 2–5 verification** — The Vulkan smoke test captured a 640 × 480 RGBA8 sRGB image in memory with visible foreground and fully transparent background pixels. Library tests recorded 69 passes and two ignored tests, including checks for duplicate requests, unrelated or late events, invalid readback data and timeout handling. The existing 30-second deadline covers readback. CLI export still exits unsuccessfully until Stage 4 writes the PNG.

```mermaid
flowchart TD
    A[Character prepared] --> B[Create capture scene]
    B --> C{GPU ready?}
    C -->|Wait| C
    C -->|Yes| D[Complete rendered frame]
    D --> E[Request screenshot]
    E --> F[Receive matching screenshot]
    F --> G{Valid RGBA image?}
    G -->|Yes| H[Encode and publish PNG]
    G -->|No| I[Report failure]
    C -->|Timeout| I
    E -->|Timeout| I
```

Suggested commit — `Capture offscreen Photographrwr images using Bevy screenshots`

### Stage 4 — Encode and save transparent PNGs

- [x] Promote `png` to a runtime dependency in [Cargo.toml](../../../Cargo.toml). Build an independently testable 8-bit RGBA encoder with sRGB metadata. Set fully transparent pixels to transparent black.
- [x] Create missing parent directories as needed. Write a temporary file in the destination directory, publish the completed image respecting `--overwrite` and clean up after failures.
- [x] Report the saved path and dimensions. Exit successfully only after publication succeeds.
- [x] Round-trip synthetic opaque, partially transparent and fully transparent pixels. Use temporary directories to test existing files with and without overwrite, invalid paths, failed writes and cleanup.

**Stage 4 verification** — The Vulkan smoke test saved and decoded a temporary 640 × 480 RGBA PNG with transparent black background pixels and visible foreground. All 72 active library tests and three doctests passed, including PNG round-trip, write failure, cleanup and overwrite checks. Two library tests remained ignored. Partial-alpha edge quality awaits Stage 5.

Suggested commit — `Encode and save transparent Photographrwr PNG images`

### Stage 5 — Investigate alpha and edge quality

- [x] Inspect alpha distributions for a controlled known-colour fixture. Check transparent backgrounds, opaque interiors and black outlines, and partially covered edge pixels.
- [x] Determine whether readback colours are premultiplied and whether camera colour processing changes edge colours.
- [x] If measurements confirm premultiplication, decode sRGB to linear colour, divide by non-zero alpha, clamp and re-encode to sRGB. Add regression tests for any conversion.
- [x] Record findings and retain native capture if edges composite cleanly.

**Stage 5 evidence** — Vulkan on an RTX 5070 Ti, 640 × 480, 4× MSAA. With the outline offset set to zero in the test fixture, an opaque red voxel produced 56 opaque red pixels, 18 pixels at RGBA (137, 0, 0, 64) and 16 at (225, 0, 0, 191) before correction. These match linear coverage weighting followed by sRGB encoding within rounding error. No additional camera correction was indicated. With the normal outline, 20 opaque black pixels and 22 black pixels at alpha 127 surrounded the interior.

**Decision** — Keep native capture. Convert partially covered pixels to straight alpha in the PNG encoder. The corrected fixtures verified red edges, black outlines and transparent black background. This assumes opaque source colours with alpha from coverage. Intrinsically translucent voxel colours were not evaluated. Both GPU tests and 73 library tests passed, with two library tests ignored. Full visual review is pending Stage 6 approval.

```powershell
cargo test --features bevy/dynamic_linking --bin animatrwr photographrwr_ -- --ignored --nocapture --test-threads=1
```

| Finding | Next experiment |
| --- | --- |
| Camera colour processing distorts edges | Isolate capture-specific colour processing |
| Screenshot readback loses alpha | Investigate `Readback::texture` on the same target |
| Native MSAA leaves visible edge defects | Evaluate 2× supersampling with linear premultiplied downsampling |
| Coverage remains unreliable | Investigate a separate silhouette mask |

Pause for discussion before introducing supersampling, a separate mask, shader changes or custom GPU readback. Revisit readback throughput in Phase 5 if sequence exports expose a bottleneck.

Suggested commit — `Verify transparent edge coverage and correct PNG alpha handling`

### Review checkpoint — Before Stage 6

- [x] Review the implementation, automated checks, Bevy limitations and proposed comparisons with the user.
- [x] Obtain approval before running the full acceptance suite.

**Review · `adbe090`** — Ready for Stage 6 pending approval. The previous checks passed formatting, all-target compilation, 73 active library tests and both Vulkan fixtures. Native 4× MSAA and straight-alpha conversion worked on the controlled fixture. Installed-model edge quality remains unverified. The conversion assumes opaque voxels, the camera uses fixed framing and the 30-second deadline ends at readback. Record any clipping separately from alpha defects. Compare all three originals and twelve composites below before signing off Checkpoint A.

### Stage 6 — Acceptance testing after approval

- [x] Capture the following installed models at 1024 × 1024 and zero seconds under `target/photographrwr/phase3/`.

| Model | Animation | Filename | Purpose |
| --- | --- | --- | --- |
| `soldier_agent_female` | `still` | `agent.png` | Primary reference |
| `costume_panda` | `still` | `panda.png` | Black and white contrast |
| `soldier_agent_female` | `running` | `running.png` | Alternative initial pose |

```powershell
cargo run --release -- --render --model soldier_agent_female --animation still --output ./target/photographrwr/phase3/agent.png
```

- [x] Inspect the originals and composite each over white, black, saturated green and a checkerboard. Check for dark halos, bright fringes, missing outlines and background contamination.
- [x] Verify dimensions, RGBA encoding and partial alpha. Repeat captures to check for blank or stale images.
- [x] Verify overwrite refusal and replacement, unwritable destinations, missing models or clips, and clear errors for unsupported camera, time, sequence and catalogue requests.
- [x] Run the regression checks and the separate headless GPU smoke test.

```powershell
cargo fmt --check
cargo check --all-targets
cargo test --features bevy/dynamic_linking
cargo test --features bevy/dynamic_linking --bin animatrwr photographrwr_ -- --ignored --nocapture --test-threads=1
```

- [x] Obtain user sign-off on Checkpoint A. The user approved Phase 3. A separate final `cargo dev` result for both interactive views was not recorded.

#### Stage 6 results · `8546667`

Built with `cargo build --release` and ran `target/release/animatrwr.exe` twice per model and clip using the arguments above. Each fresh process used automatic discovery, Vulkan on an RTX 5070 Ti, the temporary camera and 4× MSAA. Each pair of 1024 × 1024 RGBA8 PNGs matched byte for byte (SHA-256). All three poses produced distinct images.

| Photograph | Transparent pixels | Partial alpha | Opaque pixels | Opaque black pixels |
| --- | ---: | ---: | ---: | ---: |
| Agent still | 940,790 | 2,406 | 105,380 | 7,818 |
| Panda still | 934,779 | 2,278 | 111,519 | 7,374 |
| Agent running | 945,650 | 2,068 | 100,858 | 7,668 |

All zero-alpha pixels had zero RGB. Partial coverage occurred at alpha 64, 127 and 191, with black RGB throughout. All silhouettes fit. The still pose obscures much of the agent’s face and the running pose sits right of centre. Revisit composition in Phase 4. The twelve composites showed no visible halos, bright fringes or background contamination. The cropped comparison sheet `review.png` groups the rows above over white, black, green and checkerboard backgrounds from left to right.

Overwrite refusal preserved the original. Explicit replacement matched the panda reference and restoring the agent matched the original. A locked destination returned access denied and preserved its hash without leaving a temporary file. Invalid paths, missing model or clip, yaw, non-zero time, sequence and catalogue requests all returned non-zero with diagnostics. All four regression commands passed (73 library tests, three doctests and both GPU fixtures, two library tests ignored).

**Acceptance · Checkpoint A** — The background is fully transparent, interiors and black outlines are opaque, and partially covered edge pixels composite cleanly. Obtain user approval of the photographs before marking Phase 3 complete and beginning camera framing.

## Phase 4 — Camera and framing

Replace the temporary fixed camera with automatic perspective framing for different models, poses and image dimensions. Start front-on and compare angles at Checkpoint B before tuning the defaults.

Run focused checks after each stage and pause for review before committing and continuing. Obtain approval before the Stage 6 acceptance suite.

### Camera behaviour

| Argument | Approved default | Behaviour |
| --- | --- | --- |
| `--yaw` | 0° | Positive angles orbit from positive Z towards positive X |
| `--pitch` | 0° | Positive angles raise the camera |
| `--roll` | 0° | Positive angles rotate the camera clockwise from the photographer’s perspective |
| `--zoom` | 1.0 | Optical magnification at a fixed camera location |
| `--fov` | 45° | Base vertical perspective field of view |
| `--distance` | Automatic | Override fitted distance in world units |
| `--target` | Automatic | Override the orbit centre in world coordinates |
| `--padding` | 5% | Minimum automatic margin on each side before zoom |
| `--width`, `--height` | 1024 each | Output dimensions in pixels |

Fit distance using the selected orientation, base FOV, aspect ratio and padding. An explicit target replaces the automatic centre while retaining distance fitting. An explicit distance bypasses fitting and ignores padding. Changing FOV with automatic distance changes perspective while keeping the character fitted.

Apply optical zoom last, including with explicit distance. Values above 1 permit intentional cropping. Values below 1 reveal more of the surroundings. Use quaternion rotations for all finite orbit angles, including overhead views.

### Stage 1 — Extract reusable posed geometry bounds

- [x] Reuse the [posed bone bounds](../../../src/plugins/voxel_anim/bounds.rs). Provide crate-internal access to individual bind-space boxes without changing the public plugin API.
- [x] Provide a reusable iterator or helper over box corners transformed by the evaluated skin matrices and character world transform.
- [x] Read billboard sizes from the actual main and outline materials. Keep viewer culling unchanged.
- [x] Reject missing, empty or non-finite geometry with actionable errors.
- [x] Test identity, translated and rotated bones, multiple transforms, single voxels and degenerate boxes. Verify containment of corresponding skinned voxel centres and run existing bounds and geometry tests.

Individual bone boxes avoid the extra space in the combined bounds used for culling from arbitrary camera angles.

Suggested commit — `Expose reusable posed voxel bounds for Photographrwr framing`

### Stage 2 — Implement automatic perspective fitting

- [x] Introduce a dedicated camera module with pure calculations returning a transform and perspective projection.
- [x] Construct orientation from yaw, pitch and roll. Match the [single viewer](../../../src/plugins/viewer/camera.rs) by starting on positive Z looking towards the pose with Y as world up.
- [x] Transform posed bone corners into camera-aligned coordinates. Use the midpoint of their combined extents as the automatic orbit centre.
- [x] Expand the horizontal and vertical extents once by the largest billboard half-width, including the outline. Account for depth, aspect ratio and per-side padding.
- [x] Calculate a safe distance and clipping planes enclosing the geometry, including the outline depth bias. Allow a small numerical safety margin.

#### Fitting calculation

For each corner relative to the orbit centre, use camera-local coordinates with positive Z towards the camera. Convert the vertical FOV to radians. Use the maximum required distance across all corners.

```text
aspect = width / height
usable_fraction = 1 - 2 × padding / 100
vertical_limit = tan(vertical_fov / 2) × usable_fraction
horizontal_limit = vertical_limit × aspect

horizontal_distance = z + (abs(x) + billboard_half_width) / horizontal_limit
vertical_distance   = z + (abs(y) + billboard_half_width) / vertical_limit
distance = max over all corners of max(horizontal_distance, vertical_distance)
```

- [x] Test square, portrait and landscape outputs with tall, wide, deep and asymmetric poses, including extended limbs.
- [x] Test front, side, oblique and overhead views. Project the outlined corners back into image coordinates and verify the margins and clipping planes.

Suggested commit — `Calculate automatic perspective framing for posed voxel characters`

### Stage 3 — Integrate automatic framing into capture

- [x] Replace the temporary viewer transform with the calculated camera. Remove the capture module’s dependency on the viewer’s initial orbit transform.
- [x] Frame after pose evaluation and world-transform propagation. Configure the camera before GPU readiness checks and screenshot capture.
- [x] Preserve the transparent target, capture layer, native 4× MSAA and PNG pipeline. Leave the live viewer and LAB BENCH cameras unchanged.
- [x] Adapt and run both headless GPU fixtures. Verify single-voxel framing, transparent output and that capture cannot use a previous camera configuration.

Suggested commit — `Automatically frame Photographrwr headless captures`

### Stage 4 — Enable manual camera controls

- [x] Connect the [existing CLI arguments](../../../src/cli.rs) to framing and remove the temporary camera rejection. Retain validation of finite values and numeric ranges.
- [x] Implement explicit target and distance overrides. Apply optical zoom after positioning the camera.

```text
effective_fov = 2 × atan(tan(base_fov / 2) / zoom)
```

- [x] Reject invalid derived projections and configurations placing the entire subject behind the camera. Permit intentional cropping.
- [x] Document units, angle conventions and control interactions in `--help`. Keep unsupported animation timing, sequences and catalogue exports disabled.
- [x] Test positive and negative rotations, ±90° pitch, zoom factors 0.5, 1 and 2, explicit distance with and without zoom, and automatic and explicit targets.
- [x] Test padding of 0%, 5%, 10% and 20%, narrow and wide FOVs, extreme numeric inputs and invalid combinations.

Suggested commit — `Enable Photographrwr camera controls and optical zoom`

### Stage 5 — Prepare framing for sequences and catalogue exports

- [x] Separate geometry accumulation from camera calculation. Accumulate constraints across evaluated poses without retaining complete geometry or animation data for each sample.
- [x] Calculate one fixed camera covering the combined poses. Apply the same override rules as for a single photograph.
- [x] Reset accumulated bounds between catalogue models so each is framed independently.
- [x] Test synthetic movement along all three axes, including an intermediate pose larger than either endpoint. Verify fixed transform and projection, order-independent results and independent framing after reset.

Phase 5 will supply actual animation samples and verify moving poses at Checkpoint C. Phase 6 will drive catalogue iteration.

Suggested commit — `Support accumulated pose bounds for stable Photographrwr framing`

### Review checkpoint — Before Stage 6

- [x] Review implementation, automated checks, camera semantics and remaining limitations with the user.
- [x] Agree on the visual comparisons and obtain explicit approval before running the acceptance suite.

### Stage 6 — Acceptance testing and camera tuning

#### A · Automatic framing

- [x] Export each Phase 3 reference pose at zero seconds in all three formats. Save nine originals under `target/photographrwr/phase4/`.

| Model | Animation |
| --- | --- |
| `soldier_agent_female` | `still` |
| `costume_panda` | `still` |
| `soldier_agent_female` | `running` |

| Format | Resolution |
| --- | --- |
| Square | 1024 × 1024 |
| Portrait | 768 × 1024 |
| Landscape | 1024 × 768 |

- [x] Measure non-transparent pixel bounds, margins, subject occupancy and offset from the image centre. Verify minimum padding at default zoom within one pixel of rasterisation tolerance.

#### B · Default camera angle exploration

- [x] Generate a labelled comparison sheet for the agent’s still pose. Inspect preferred candidates with the panda and running pose.

| View | Yaw | Pitch |
| --- | ---: | ---: |
| Front | 0° | 0° |
| Slight left | −15° | 0° |
| Slight right | 15° | 0° |
| Three-quarter left | −30° | 0° |
| Three-quarter right | 30° | 0° |
| Elevated front | 0° | 10° |
| Elevated oblique | 30° | 10° |
| Side | 90° | 0° |

#### C · Padding and perspective

Vary one setting at a time while holding the others fixed.

- [x] Compare padding of 5%, 10%, 15% and 20%.
- [x] Compare vertical FOVs of 30°, 45° and 60°.
- [x] Compare optical zoom factors of 0.75, 1 and 1.25.

#### D · Manual controls

- [x] Verify orbit, roll, target and distance overrides produce predictable compositions.
- [x] Confirm optical zoom preserves camera position and perspective relationships. Verify intentional cropping.
- [x] Check invalid configurations fail cleanly and transparency and outline quality remain intact.

#### E · Regression checks

- [x] Run the automated checks below.
- [x] Confirm both interactive modes with a manual `cargo dev` check.

```powershell
cargo fmt --check
cargo check --all-targets
cargo test --features bevy/dynamic_linking
cargo test --features bevy/dynamic_linking --bin animatrwr photographrwr_ -- --ignored --nocapture --test-threads=1
```

#### Stage 6 results · `235dc0f`

Tested on Windows with Vulkan and an RTX 5070 Ti. The review folder `target/photographrwr/phase4/` contains 42 original PNGs, the exact `cargo dev -- --render` commands in `captures.txt`, exit codes in `status.txt`, pixel measurements in `metrics.csv` and five comparison sheets (`formats.png`, `angles.png`, `padding.png`, `perspective.png`, `controls.png`). These local outputs are ignored by Git.

All nine captures with the original 10% default met the 10% minimum margin. Measurements use all pixels with nonzero alpha. Offsets are measured from the image centre to the silhouette bounding-box centre, positive right and down.

| Pose | Height occupied | Smallest margin across formats | Square offset (px) |
| --- | ---: | ---: | ---: |
| Agent still | 77.7% | 10.29% | +1, −8 |
| Panda still | 76.4% | 10.16% | 0, +17 |
| Agent running | 78.6% | 10.16% | +13.5, +5.5 |

- Compared all eight angles on all three poses. Yaw −30° exposes more of the still agent’s face. Yaw +30° separates the running legs more clearly.
- At 5%, 10%, 15% and 20% padding, the still agent occupied 86.8%, 77.7%, 68.6% and 59.2% of image height. At 30°, 45° and 60° FOV with 10% padding, occupancy was 79.5%, 77.7% and 76.1%.
- At distance 125, zoom 1.25 increased the agent’s height from 597 to 746 pixels. Zoom 2 with automatic distance cropped the top and bottom as intended. Roll 30° tilted the composition and target (10,28,0) moved the subject left. All 42 PNGs contained partial alpha and opaque black pixels.
- A behind-camera pose exited 1 and zero zoom exited 2 with actionable errors. Neither produced a PNG.
- Formatting, all-target checks, 85 unit tests, three doctests and both GPU fixtures passed. The second GPU fixture logged a duplicate global logger registration in the shared test process. No GPU validation failures were observed.

The user approved Checkpoint B and both interactive modes. The new 5% default produced a byte-identical PNG to the reviewed explicit 5% capture (`approved.png` and `agent_p5.png`).

### Checkpoint B — User review and sign-off

- [x] Present comparison sheets and measurements. Confirm complete outlined characters fit at every tested aspect ratio and asymmetric poses are appropriately centred.
- [x] Confirm predictable camera overrides, preserved transparency and intact outlines.
- [x] Agree on default yaw, pitch, FOV and padding with the user before finalising settings.
- [x] Record the revision, commands, output paths, findings and approved defaults in the review log. Obtain user sign-off before completing Phase 4.

Suggested commit — `Verify Photographrwr camera framing and tune default composition`

## Phase 5 — Animation sampling and sequences

- [x] Reuse [clip sampling and skinning](../../../src/plugins/voxel_anim/animation.rs). Evaluate explicitly requested poses independently of render-loop speed.
- [x] For a single photograph, convert playback seconds using the authored clip speed. Apply normal looping or one-shot endpoint behaviour and hold the pose until capture completes.
- [x] For `--sequence` alone, export each authored keyframe in chronological order.
- [x] For `--sequence --fps`, calculate each timestamp from its frame index and rate. Match viewer interpolation and the clip speed multiplier.
- [x] Export one complete loop without a duplicate seam. Include a non-looping clip’s final pose exactly once. Export a single image for a single-frame or zero-duration clip. Report unsupported speeds clearly.
- [x] Number files from one with at least four digits. Advance after a successful save and report progress and the final frame count.

### Checkpoint C evidence

Used `cargo dev -- --render --model soldier_agent_female --width 256 --height 256` with the arguments below. Outputs and `metrics.csv` are under `target/photographrwr/phase5/`. Review `motion.png` for the loop (first row) and one-shot (remaining rows).

| Additional arguments | Output directory | Result |
| --- | --- | --- |
| `--animation running --sequence` | `keys` | Six authored poses after removing the repeated loop seam |
| `--animation running --sequence --fps 10` | `loop` | Six frames, 13 px minimum margin |
| `--animation "throwing self over" --sequence --fps 20` | `one` | Eleven frames, 18 px minimum margin |
| `--animation still --sequence` | `still` | One frame |

Both fixed-rate sequences matched repeat runs byte for byte. With `--target 0,28,0 --distance 120`, frame 0004 at 10 FPS matched a single shot at 0.3 seconds. An existing 0002.png blocked export before 0001.png was written. One-shot exports sample until the final key, then emit the endpoint once, omitting repeated ticks in a trailing hold. Each successful save renews the capture timeout.

Formatting, all-target checks, 89 unit tests, three doctests and both GPU fixtures passed.

**Acceptance · Checkpoint C** — Repeat runs give matching poses, dimensions, filenames and counts. Verify a large movement stays in frame without camera drift, recentering or zoom changes.

Suggested commit — `Export deterministic animation keyframes and fixed-rate PNG sequences`

## Phase 6 — Catalogue export

- [x] Walk the discovered catalogue in stable order. Apply one shared animation, playback time, camera configuration and output resolution.
- [x] Use each model’s file stem as its PNG name. Detect destination collisions before rendering and honour `--overwrite`.
- [x] Process one model at a time. Reuse the camera, target and shared animation asset. Release each completed model’s handles and derived geometry when no longer needed.
- [x] Report progress by model. Continue after individual failures where possible, list skipped or failed entries and summarise successful outputs. Return a non-zero exit status if requested photographs failed.

### Checkpoint D evidence

```powershell
cargo dev -- --render --all-models --width 256 --height 256 --output target/photographrwr/phase6/all
```

The installed catalogue produced 267 PNGs for 267 candidates. Peak geometry cache size was one entry. All filenames matched discovery. FFmpeg decoded every 256 × 256 RGBA image with both transparent and opaque pixels. Four visually inspected images matched individual captures byte for byte, including the first and last models.

| Discovery position | Model |
| --- | --- |
| 1 | `chick_bananchick` |
| 24 | `costume_panda` |
| 134 | `soldier_bunnycub_4` |
| 267 | `ww2_soldier_ss_radio_undead` |

Repeating the command without `--overwrite` returned exit code 1 before capture. With `--overwrite`, all 267 files were replaced successfully and the cache again peaked at one entry. Preflight tests cover duplicate stems, existing files and directory conflicts. A GPU fixture with a missing model between two differently coloured characters saved both valid images and returned a failure exit code. Model-specific errors count as failures. Timeouts stop the batch.

Formatting, all-target checks, 90 unit tests, three doctests and three GPU fixtures passed. Strict Clippy still flags the argument counts of `apply_selection` and `update_results` in the viewer search UI.

**Acceptance · Checkpoint D** — Each compatible discovered model has one valid PNG. Reconcile counts against the current installation and verify that completed models do not accumulate in the geometry cache.

Suggested commit — `Export transparent photographs of the complete model catalogue`

## Phase 7 — F12 viewer capture

- [x] Add `F12: Save photograph` under `SPECIAL:` in the [viewer HUD](../../../src/plugins/viewer/ui/hud.rs). Support discovered characters and the embedded fallback. Suppress capture during search, LAB BENCH and automated runs.
- [x] Snapshot the selected character’s evaluated pose, including cross-fades, current mesh and point buffer, hollowing mode, skinning bypass, colour settings and both material passes.
- [x] Copy the current camera transform, projection and physical viewport dimensions. Use the shared offscreen pipeline so the live background, UI and skeleton lines stay out of the PNG.
- [x] Allow playback to continue during readback. Hold snapshot resources until completion, prevent overlapping requests and release temporary entities and assets on success or failure.
- [x] Save under `screenshots/` with unique filesystem-safe names such as `soldier_agent_female_running_0001.png`. Give brief feedback with the saved path or error.

### Checkpoint E evidence

The GPU fixture uses the viewer with an offscreen 320 x 240 viewport and the embedded character. Two captures of the same pose matched byte for byte with the HUD and skeleton enabled and disabled. Playback resumed during the second readback. Both PNGs contained transparent and opaque pixels. Only the live camera and two original draws remained after each save.

The input test checks search, LAB BENCH, automated runs, repeated presses and timeout cleanup. Filename tests cover unsafe characters and existing files. Formatting, all-target checks, 92 unit tests, three doctests and four GPU fixtures passed. Strict Clippy still reports the two viewer search argument counts recorded in Phase 6.

```powershell
cargo test --features bevy/dynamic_linking --lib f12_preserves -- --ignored --nocapture
cargo test --features bevy/dynamic_linking --bin animatrwr photographrwr_ -- --ignored --test-threads=1
```

**Acceptance · Checkpoint E** — Use `cargo dev` to compare the live view and exported images while playing, paused, blending clips and displaying the bind pose. Check camera alignment, colour modes and hollowing. Confirm the viewer stays visible without UI flicker.

Suggested commit — `Capture transparent single-view photographs with F12`

## Phase 8 — Verification and documentation

- [x] Test CLI defaults, argument conflicts, invalid values, name resolution and output collisions.
- [x] Test timing, interpolation, speed, loop seams, one-shot endpoints and numbering.
- [x] Test framing at multiple aspect ratios and check PNG dimensions, colour channels, alpha, failure handling and resource cleanup.
- [x] Compare equivalent viewer and headless captures at 512, 1024 and 2048 pixels. Inspect representative models and verify the full installed catalogue for missing, empty or duplicate output.
- [x] Confirm the normal viewer and LAB BENCH retain their dark backgrounds and controls.
- [x] Document the CLI, camera conventions, transparency, frame timing, output naming and F12 in the [README](../../../README.md).
- [x] Run the project checks and record outcomes.

```powershell
cargo fmt --check
cargo check
cargo test
```

**Acceptance · Checkpoint F** — Record the checks and reviewed outputs below, including any limitations and follow-up decisions.

Suggested commit — `Verify Photographrwr exports and document headless rendering`

### Phase 8 evidence · `66369bc` plus regression tests

Outputs are under `target/photographrwr/phase8/`. The three project checks above passed with 94 unit tests and three doctests. These additional checks passed separately.

```powershell
cargo test --lib installed_catalog_and_grid -- --ignored --nocapture
cargo test --lib f12_preserves -- --ignored
cargo test --bin animatrwr photographrwr_ -- --ignored --test-threads=1
cargo dev -- --render --all-models --width 256 --height 256 --output target/photographrwr/phase8/all
```

| Check | Findings |
| --- | --- |
| Equivalent captures | A temporary variant of the offscreen F12 fixture saved square PNGs at 512, 1024 and 2048 pixels. CLI used the same embedded Christmas agent and animations via a local discovery fixture, `--animation "dancing, flossing" --time 0 --target "5,28.5,0" --distance 101.735`. Each `view*.png` matched its `cli*.png` byte for byte. The temporary instrumentation was removed. |
| Motion | Reviewed `loop.png` and `one.png` contact sheets for `costume_panda`. Running at 10 FPS produced six 256 × 320 frames. Throwing self over at 20 FPS produced eleven 320 × 256 frames. Both stayed in frame without camera drift. |
| Catalogue | 267 distinct names matched discovery with one cached geometry at peak. Every 256 × 256 RGBA8 PNG contained transparent, partial and opaque alpha and matched Phase 6 byte for byte. The 263 unique hashes reflect four pairs of identical XML inputs across sunglasses, vest and navy variants. Reviewed panda, agent and chick in `samples.png`. |
| Viewer | Tests verified the dark clear colour, mode switching, controls and cache reuse. Corrected the installed-grid test to account for separate full-detail and Faces cache entries. User approved the live `cargo dev` review. |

## Review log

| Checkpoint | Revision | Command or settings | Evidence and decision |
| --- | --- | --- | --- |
| A · Transparency | `8546667` | Phase 3 Stage 6 release commands, 1024 × 1024 at 0 s | `target/photographrwr/phase3/review.png` and originals. Automated and composite checks passed. User approved Phase 3. Retain native 4× MSAA and straight-alpha PNG conversion. |
| B · Camera | `235dc0f` plus default update | Stage 6 commands in `target/photographrwr/phase4/captures.txt`. Rechecked with `cargo dev -- --render --model soldier_agent_female --animation still --output target/photographrwr/phase4/approved.png` | User approved 5% padding for tighter framing, 0° yaw, pitch and roll, 45° FOV and 1× zoom. See Stage 6 results and `metrics.csv`. |
| C · Sequences | `66369bc` | Panda portrait loop and landscape one-shot | All 17 poses reviewed. See Phase 8. |
| D · Catalogue | `66369bc` | Default pose, 256 x 256 | 267/267 matched Phase 6. Four identical pairs confirmed against source XML. |
| E · F12 | `463b144` plus Phase 7 changes | Embedded viewer fixture, 320 x 240 | Temporary PNGs matched with and without overlays. User confirmed the live `cargo dev` check passed. |
| F · Verification | `66369bc` plus test additions | Phase 8 checks above | Automated verification passed. Live review passed at E. |

## Future possibilities

These are optional experiments. The commands below use existing features. Start with the camera preset if the goal is to reproduce the panda view, or sprite sheets if the goal is to use the animations in a game.

### Camera presets and orthographic sprites

The preferred panda view uses a narrow perspective field of view. Keep this command as a reference for an **isometric-style preset**.

```powershell
cargo dev -- --render --model costume_panda --animation running --sequence --fps 30 --yaw 45 --pitch 30 --fov 15 --output ./renders/panda-reference
```

A preset could supply those three defaults while allowing individual overrides. Compare its output with the explicit command frame by frame. Check whether the same angles keep faces and limbs readable on smaller models before offering it as a general shortcut.

**Orthographic projection** would keep objects the same apparent size as they move towards the camera. For a true isometric view, try 45° yaw and approximately 35.264° elevation so the three world axes have equal projected lengths. Compare that with the preferred 30° elevation. Fit the projected pose bounds using a fixed world-space height across the sequence. Check billboard size, outline thickness and foot placement at 64 and 128 pixels. Decide whether sprites need a shared pixels-per-world-unit scale across models, since fitting each model independently loses relative height.

### Turntables and animation ranges

| Experiment | First trial | What to check |
| --- | --- | --- |
| Turntable | Freeze one pose and orbit in 24 steps of 15°. Export 0° through 345°. | Fit one distance across all angles and hold the pivot fixed. Check the last-to-first transition for a pause or apparent size changes. |
| Directional sprites | Export the same running loop from eight yaw angles 45° apart. | Reuse timestamps and a common ground anchor so switching direction preserves the stride and foot position. |
| Animation ranges | Sample a short interval in playback seconds, including the start and excluding the end. | Compare adjacent ranges with the full sequence at the same FPS. Define how off-grid boundaries, loop crossings and the final one-shot pose work before exposing flags. |

### Sprite sheets and backgrounds

**Sprite sheets** can be prototyped as a separate packing step over numbered PNGs. Start with a fixed grid of equal-sized cells and a small manifest containing frame rectangles, playback times and a shared pivot. Test the six-frame running loop in a 3 × 2 sheet by extracting each cell and comparing it with its source PNG. Trimming transparent borders saves space but requires a per-frame offset to prevent jitter. Test gutters with linear filtering before packing multiple clips together.

**Custom backgrounds** already work for animation delivery through the [sequence converter](../../../scripts/Convert-Sequence.ps1). It supports transparent WebP and solid backgrounds for WebP, GIF and MP4. See the [conversion plan](plan_00005_sequence_conversion.md) for the verified workflow. For stills, try compositing the existing RGBA PNG over a colour or image in a separate step. Compare edges over white, black and a saturated colour. A scene with contact shadows or occlusion would justify investigating an in-render background pass.

### Batch configuration and catalogue sequences

Start with a short list of model, clip, camera and output combinations invoking the current CLI. Separate processes isolate failures but repeat discovery and GPU startup. Measure that cost before adding a batch file format and a shared runtime. Validate names and destination collisions before rendering, and record completed jobs so an interrupted batch can resume safely.

For **catalogue-wide sequences**, use one directory per model and clip so every sequence can start at `0001.png`. At 267 models and 30 frames each, one clip produces 8,010 PNGs. First sample three models of different sizes and estimate disk usage from actual encoded files. Then test interruption and restart, incompatible clips, stale frames and geometry release between models. Keep one camera fit per sequence unless the batch explicitly requests a shared scale.
