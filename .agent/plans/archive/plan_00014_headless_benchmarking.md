# animatrwr — Headless benchmarks and A/B regression checks

**Status** — Complete · Checkpoint F signed off

Run routine LAB BENCH comparisons without opening a window. Keep the real viewer, catalogue, animation, HUD and GPU workload. Keep windowed runs as the control for presentation and historical results.

**First consumer** — [Plan 18, 6D.5](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) compares direct and multi-draw indirect submission with compute skinning on both sides. Resume that experiment after Checkpoint D. Explore GPU timings before designing the comparison report. Keep wall-clock comparisons available on every supported adapter.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Audit existing hosts and share windowless startup](#stage-1--establish-controls-and-share-windowless-startup) | [Complete](#stage-1-windowless-viewer) · A signed off |
| 2 | [Run LAB BENCH offscreen](#stage-2--run-lab-bench-offscreen) | [Complete](#stage-2-results) · B signed off |
| 3 | [Verify rendering and calibrate timings](#stage-3--verify-rendering-and-calibrate-timings) | [Complete](#checkpoint-c-decision) · C signed off |
| 3.5 | [Explore GPU timestamps](#stage-35--explore-gpu-timestamps) | [Complete](#stage-35-gpu-diagnostics--538776e) · C.5 signed off |
| 4 | [Automate matched A/B comparisons](#stage-4--automate-matched-ab-comparisons) | [Complete](#stage-4-results) · D signed off |
| 5 | [Extend visual regression checks](#stage-5--extend-visual-regression-checks) | [Complete](#stage-5-results) · E signed off |
| 6 | [Verify and document the workflow](#stage-6--verify-and-document-the-workflow) | [Complete](#stage-6-results) · F signed off |

Pause at each checkpoint. Record the revision, commands, evidence, limitations and decision in the review log. Keep raw logs and images under `target/headless-review/<revision>/<run>/`.

## What we can reuse

| Existing path | What it proves | What to keep separate |
| --- | --- | --- |
| [Standalone playback](../../../crates/bevy_voxel_anim/examples/playback.rs) and catalogue tests | CPU pose evaluation, clip timing and asset selection without a GPU | Use `VoxelPlaybackPlugin` for simulation. GPU benchmarks need the full `VoxelAnimPlugin`. |
| [Photographrwr](../../../src/plugins/photographrwr/runtime.rs) | Windowless GPU startup, offscreen targets and explicit shutdown | Keep the 60 Hz export runner, isolated camera, transparent output and PNG publication specific to exports. |
| [F12 fixtures](../../../src/plugins/viewer/photo.rs) | A real viewer camera can target an image with UI and sticks enabled. Frozen captures survive model switches. | Preserve the 320 × 240 fixture and its overlay exclusion checks. |
| [Grid submission test](../../../tests/voxel_submission.rs) | The real viewer renders to an 800 × 600 image and compares direct and indirect draws after camera motion and culling. | Its paused scene, hidden UI, 16 ms runner interval and screenshot waits suit pixel checks. |
| [LAB BENCH](../../../src/plugins/viewer/benchmark.rs) | Drives the grid, measures wall time between updates and reports cache snapshots and CSV results. | Reuse this state machine for both targets. Keep presentation, focus, desktop DPI and input latency checks windowed. |

Plan 30 verified **266 / 266 / 119** submitted characters for the installed vanilla full, moved and partial test cameras. All three direct and native multi-draw image pairs matched. These counts describe that fixture, catalogue and pose. The timed partial camera and other installations need their own matched controls.

## Benchmark interface

Keep `benchmark` windowed by default. Support `--headless` on `benchmark`, `bench` and `lab` only. Preserve preset, grid, skeleton, language, rotation, package, library and root options. Keep `--window-size` exclusive to the interactive viewer.

```powershell
# Existing windowed control
cargo run --release --locked -- benchmark

# Offscreen runs
cargo run --release --locked -- benchmark --headless
cargo run --release --locked -- benchmark --headless --preset standard --grid partial --skeleton overlay
```

```mermaid
flowchart TD
    Request[Benchmark request] --> Shared[ViewerPlugin and LabBenchPlugin]
    Shared --> Target{Viewer camera target}
    Target -->|Window| Visible[Winit and AutoNoVsync]
    Target -->|Image| Offscreen[No window and no runner delay]
    Visible --> Run[Same catalogue, grid and sample schedule]
    Offscreen --> Run
    Run --> Mode{Separate processes}
    Mode -->|Timing| CSV[Workload metadata and CSV]
    Mode -->|Verification| Check[Submission counters and selected images]
    Mode -->|Optional profiling| GPU[GPU timestamps and CPU spans]
```

## Delivery stages

### Stage 1 — Establish controls and share windowless startup

- [x] Record a fresh windowed release Quick control with the [LAB BENCH skill](../../skills/benchmark-lab-bench/SKILL.md). Save the full command, build features, adapter, driver, backend, actual viewport, scale, projection, MSAA, package, library and output. Reuse Plan 30's results as context. Defer the outline controls until Stage 5.
- [x] Trace startup in [main](../../../src/main.rs), Photographrwr, F12, the grid fixture and [index growth test](../../../tests/shared_index_buffer.rs). Identify who owns asset-source registration, plugins, camera creation, image lifetime, pacing and exit. Preserve source registration before Bevy's asset plugin.
- [x] Extract a small application-level helper for common windowless GPU setup. Use no primary window, disable Winit, keep one schedule runner and require explicit exit. Let each caller choose pacing and target settings. Keep benchmark logic out of the reusable animation crate. Avoid expanding the public API just to share test setup.
- [x] Retarget the existing [viewer camera](../../../src/plugins/viewer/camera.rs) before the first render. Hold the image handle and preserve the dark clear colour, projection, scene layers, default UI camera and green gizmos. Avoid a second camera or dummy window.
- [x] Audit window queries, input and UI sizing. Supply the image's 800 × 600 logical extent at scale 1 to the [toolbar](../../../src/plugins/viewer/ui/tools/layout.rs) and [HUD](../../../src/plugins/viewer/ui/hud.rs) while preserving windowed sizing.

**Checkpoint A** — Render a known character and the viewer HUD to a non-empty target with zero window entities and no Winit plugin. Verify dimensions and layout. Rerun the grid, F12 and Photographrwr GPU fixtures. Confirm ordinary viewer startup with the user.

#### Stage 1 control · `c8b418e`

Ran `cargo run --release --locked --bin animatrwr -- benchmark` before editing the application. Default vertex skinning, local transport 150°–175°, full grid, sticks off, `game/vanilla` with its local `running` clip. The RTX 5070 Ti used Vulkan, driver 617.42 and AutoNoVsync. The first and last grids both held 266 models, 562,442 points, 266 cache misses and 4.70 MB of payload. Hits rose from 1 to 802.

| Quick scenario | Samples | Median ms | p95 ms |
| --- | ---: | ---: | ---: |
| Playing | 250 | 1.536 | 2.111 |
| Paused | 250 | 1.449 | 2.007 |
| First entry, five frames | 1 | 20.341 | — |
| Warm entry, five frames | 3 | 8.942 | 9.237 |
| Exit, five frames | 3 | 7.480 | 7.645 |

The unchanged run is under `target/headless-review/c8b418e/windowed-quick/`. The existing summary hard-codes the viewport. A separate diagnostic copy of the same revision in `window-probe/` logged the actual camera at each change of far plane. Both modes used 800 × 600 physical and logical pixels, scale 1, 4× MSAA, 45° vertical perspective, 4:3 aspect and a near plane of 0.1. Far planes were 1,000 in single view and 7,735 in the grid. Excluded probe timings. One control run cannot establish a performance change.

#### Startup audit

| Host | Registration and target ownership | Pacing and exit |
| --- | --- | --- |
| Windowed viewer and LAB BENCH | `prepare_viewer` configures sources before `DefaultPlugins`. `ViewerPlugin` creates the scene camera and Winit supplies the primary window. | LAB BENCH requests continuous updates and exits through its measurement state machine. |
| Photographrwr | [CLI shutdown wrapper](../../../src/plugins/photographrwr/shutdown.rs) configures the package first. [Capture](../../../src/plugins/photographrwr/capture.rs) retains its target and isolated cameras. | 60 Hz runner, preparation deadlines, watchdog and explicit exit. |
| F12 fixtures | The installed case registers RWR first. The embedded case needs no installation. The viewer camera owns the 320 × 240 target. F12 uses a separate frozen capture. | 16 ms loop, assertions and bounded exit. |
| Grid and index growth integration tests | The grid registers vanilla and retains its target in `Comparison`. The index test owns synthetic assets, camera and target in its test scene. | Both use 16 ms loops, bounded screenshot checks and explicit exit. |

#### Stage 1 windowless viewer

The private [startup helper](../../../src/plugins/windowless.rs) installs the GPU plugins, a caller-supplied schedule runner and `VoxelAnimPlugin` without Winit or a primary window. Photographrwr retains its original pace and shutdown policy. The [viewer fixtures](../../../src/plugins/viewer/tests/offscreen.rs) share a `PostStartup` system that assigns an RGBA8 sRGB image to the existing camera. Its strong handle keeps the image alive. F12 retains the 16 ms runner. The new tests use the runner's no-wait default. The separate integration binaries still exercise their own host setup without requiring a new public API.

The [UI](../../../src/plugins/viewer/ui/mod.rs) uses the primary window when present and otherwise reads the viewer target's image size divided by its scale. Timed mode disables input and omits the toolbar. Tab navigation and fullscreen require a primary window, and the grid cursor query tolerates no matches. The progress HUD has 776 px available at 800 × 600, compared with 494 px beside the interactive tools.

The first capture check found a prepared skeleton while the status panel still had automatic width. Reading the image size alone did not establish HUD readiness. Wait for the selected clip's text before checking layout, then retry one readback at a time until the character, status text and frame statistics are visible. Keep a timeout. Carry this distinction between asset, UI and render readiness into Stage 2.

The embedded `soldier_agent_female_xmas` rendered with `dancing, flossing`, one 3D camera marked as the default UI camera, zero windows, no Winit, scale 1 and 4× MSAA. Inspected `stage1/viewer.png` under the evidence directory. The dark background, outlines, control groups and bottom-left statistics were visible. Set `ANIMATRWR_VIEWER_TEST_PNG` to a fresh PNG path to retain the next capture. The embedded character is specific to this fixture. Timed benchmarks still require a compatible external catalogue.

**Verification on `feature/headless-benchmarking`** — Logs are under `target/headless-review/c8b418e/stage1/`. The toolbar test confirmed that the primary window takes precedence and a 1,600 × 1,200 image at scale 2 gives the 800 × 600 layout when the window is absent.

- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and [both strict Clippy checks](../../../README.md#rust-and-clippy-checks) passed. `cargo test --workspace --locked` passed 318 tests with 28 ignored.
- Ran the GPU and installation fixtures separately with `cargo test --locked -p animatrwr <selection> -- --ignored --test-threads=1`. Passed `--lib tests::offscreen`, `--lib f12_preserves_`, `--bin animatrwr photographrwr_`, `--test voxel_submission`, `--test shared_index_buffer` and `--lib installed_catalog_and_grid`.
- Repeated `--test voxel_submission` with `--features bevy_voxel_anim/experimental-multi-draw`. All three image pairs matched byte for byte. The native multi-draw trace showed 266 characters in the full views and 119 in the partial view.

Camera retargeting remains in the viewer test module until Stage 2 introduces the first CLI consumer. No headless benchmark timings were collected.

### Stage 2 — Run LAB BENCH offscreen

- [x] Route `--headless` through [BenchmarkArgs](../../../src/cli/benchmark.rs), `ViewerMode::Benchmark` and the existing viewer setup. Test aliases, defaults and invalid combinations. Apply continuous Winit settings only to visible runs.
- [x] Keep the full-detail catalogue, looping `running` clip, real animation time, `ToggleGrid` messages, camera distances, progress HUD and optional green sticks. Run offscreen without a deliberate delay. Keep PNG readback, verbose tracing, file writes and forced GPU waits outside timed samples.
- [x] Preserve the [measurement boundaries](../../../src/plugins/viewer/benchmark.rs) below. Retain the separate first entry, paused repeat transitions, five CSV scenarios and `scenario,samples,median_ms,p95_ms` header. Preserve `geometry_cache`, `voxel_bindings`, rotation and package reports.
- [x] Add a separate metadata line for target, actual physical and logical size, scale, MSAA, backend, adapter, driver and locale. Report presentation as inapplicable offscreen. Retain `AutoNoVsync` for the windowed control.
- [x] Fail with a diagnostic and non-zero exit on unavailable GPU, missing or incompatible content, invalid clip, stalled rendering or incomplete samples. Bound startup and shutdown. Never silently open a window or substitute embedded content. Optional GPU jobs may explicitly skip unavailable hardware.

| Preset | Warmup per state | Samples each for playing and paused | Grid cycles | Transition / settle frames |
| --- | ---: | ---: | ---: | ---: |
| Quick | 30 | 250 | 3 | 5 / 30 |
| Standard | 120 | 500 | 10 | 5 / 30 |

**Checkpoint B** — Both presets complete unattended without a window and produce complete text reports. Verify failure exits and unchanged windowed commands. Hold performance conclusions until calibration.

#### Stage 2 implementation · based on `5cd9f42`

The [CLI](../../../src/main.rs) uses the same discovery, preset and viewer configuration for both targets. [ViewerPlugin::install_offscreen](../../../src/plugins/viewer/mod.rs) now owns the image setup shared with the Stage 1 and F12 fixtures. The timed CLI supplies Bevy's default schedule runner with no wait. Only a host with Winit requests continuous window updates.

The [render check](../../../src/plugins/viewer/benchmark/target.rs) advances a counter during render cleanup when a camera has a view target. The benchmark checks for progress at phase boundaries. A five-minute CLI watchdog covers discovery through shutdown, including a blocked driver. Catalogue loading retains its one-minute limit. The timing report requires a non-zero first entry and complete sample counts. An early successful exit without a report fails the command.

This checks that the render schedule is advancing. Stage 3 still needs to verify visible content, submitted work, GPU completion and timing comparability. Keep both timing series separate.

#### Stage 2 results

Built with `cargo build --locked --release --bin animatrwr` on `feature/headless-benchmarking` with default features. Ran each command in a fresh process, sequentially. All four exited successfully with one cold entry, the expected samples in all five CSV rows and four cache snapshots. Commands, logs and exit codes are under `target/headless-review/5cd9f42/stage2/`.

| Arguments to `animatrwr` | Target / presentation | Playing / paused samples | Exit / entry cycles |
| --- | --- | ---: | ---: |
| `benchmark --headless` | Image / n/a | 250 / 250 | 3 |
| `bench --headless --preset standard` | Image / n/a | 500 / 500 | 10 |
| `lab --headless --grid partial --skeleton overlay --language en-GB` | Image / n/a | 250 / 250 | 3 |
| `benchmark` | Window / AutoNoVsync | 250 / 250 | 3 |

The camera reported 800 × 600 logical and physical pixels at scale 1, 4× MSAA and `en-GB`. Vulkan used the NVIDIA GeForce RTX 5070 Ti with driver 617.42. Each run used `game/vanilla`, local `running`, local transport 150°–175°, 266 models and 562,442 points. First and last grids retained 266 cache misses and 4.70 MB of payload. Final hits were 802 for Quick and 2,671 for Standard.

**Failures** — A missing installation, an incompatible rig, a missing or non-looping `running` clip and an unavailable backend (`WGPU_BACKEND=gl` on this build) each exited 1. Bevy's panic hook still prints its adapter diagnostic before the CLI startup error. `lab --headless --window-size 800x600` exited 2. None produced timing CSVs. Unit tests covered an absent renderer, stalled phase boundaries, incomplete samples and an early successful exit. A real driver hang and the five-minute timeout were not induced.

**Regression checks** — `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, [both strict Clippy checks](../../../README.md#rust-and-clippy-checks) and `cargo test --workspace --locked` passed with 321 tests and 28 ignored. Reran the Stage 1 `tests::offscreen`, `f12_preserves_` and `installed_catalog_and_grid` selections separately. All five passed.

### Stage 3 — Verify rendering and calibrate timings

- [x] In separate untimed runs, compare fixed-pose windowed and offscreen views. Verify non-empty characters, surface and outline instances, HUD progress and the pixel change from `--skeleton overlay`. Check the full and partial cameras separately. Preserve all spawned characters during culling.
- [x] Compare roster, scene points, cache reuse, visible entities, submitted characters, index counts, instance counts and skinning dispatches or reuse. Distinguish API calls from the draws inside a multi-draw. Record actual skinning and submission paths, fallback reasons and native or emulated support. A successful image comparison alone can hide direct fallback.
- [x] Correlate update, render submission and GPU completion counts by frame or phase. Account for pipelining at warmup, sample boundaries and exit. Inspect outstanding work and drain after timing with a timeout. Confirm the renderer keeps pace. Reject a missing target, stalled queue or growing backlog. If completion monitoring changes throughput, keep it in diagnostic runs and document the limitation.
- [x] Run matched release Quick and Standard controls on the same adapter. Start with full grid, then vary partial view and sticks independently. Verify stage order, sample counts, camera and workload parity. Repeat identical builds per target to estimate noise. Record any systematic differences in playing, paused, cold entry, warm entry and exit.
- [x] Test whether a known change in workload has a repeatable effect in each mode. If the direction differs beyond noise, investigate pacing, surface format, UI sizing, GPU waits and queue depth. Qualify headless comparisons per workload. Keep the two timing series separate.

**Checkpoint C** — Decide which scenarios support headless A/B comparisons. Equivalent work and repeatability matter more than equal timings. Offscreen update intervals include renderer backpressure and cannot establish presented FPS or input latency. Keep uncalibrated scenarios windowed.

#### Stage 3 timing controls · `cf71ec9`

Ran 36 fresh processes sequentially using the same default release executable from Stage 2 (SHA-256 `00C173B0AA71CC2000EBBB28F8F8572D16C2CA1CFA06EB2B1B55D92D6686B2A8`). Each preset had three rounds. Rotated workload order and alternated which target ran first. Used `benchmark --preset quick` or `benchmark --preset standard`, adding either `--grid partial` or `--skeleton overlay` independently, and `--headless` for the image member of each pair. Logs under `target/headless-review/cf71ec9/timing/` include commands and exit codes.

Every run used Vulkan on the RTX 5070 Ti, driver 617.42, 800 × 600 at scale 1, 4× MSAA, en-GB, vertex skinning and local transport 150°–175°. Verified vanilla's 266 models, 562,442 points, local `running`, all grid toggles, sample counts, four cache snapshots, 266 misses and final hits of 802 or 2,671. Windowed runs used AutoNoVsync.

Each cell shows the **median of three run medians / median of three run p95s**, in ms. First entry has one sample per run. All transitions cover five frames. These are wall-clock update intervals.

| Preset | Grid | Target | Playing | Paused | First entry | Warm entry | Exit |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Quick | Full | Window | 1.710 / 2.136 | 1.659 / 2.070 | 22.653 | 9.886 / 10.691 | 7.676 / 8.620 |
| Quick | Full | Image | 1.255 / 1.833 | 1.190 / 1.572 | 18.458 | 6.877 / 6.910 | 5.815 / 6.145 |
| Quick | Partial | Window | 1.695 / 2.074 | 1.621 / 2.013 | 22.907 | 9.714 / 11.458 | 7.875 / 8.399 |
| Quick | Partial | Image | 1.213 / 1.661 | 1.159 / 1.532 | 18.530 | 7.202 / 7.651 | 5.423 / 6.151 |
| Quick | Full + sticks | Window | 1.961 / 2.537 | 1.893 / 2.373 | 26.678 | 11.015 / 11.950 | 8.239 / 8.529 |
| Quick | Full + sticks | Image | 1.443 / 1.938 | 1.390 / 1.896 | 19.829 | 8.650 / 9.699 | 6.250 / 7.312 |
| Standard | Full | Window | 1.522 / 2.111 | 1.445 / 1.941 | 21.071 | 8.759 / 9.707 | 7.360 / 8.376 |
| Standard | Full | Image | 1.219 / 1.601 | 1.183 / 1.569 | 17.884 | 7.924 / 8.699 | 5.953 / 6.871 |
| Standard | Partial | Window | 1.484 / 2.117 | 1.442 / 2.076 | 19.171 | 8.704 / 9.833 | 6.777 / 8.072 |
| Standard | Partial | Image | 1.209 / 1.606 | 1.173 / 1.615 | 18.282 | 8.173 / 8.521 | 6.151 / 6.928 |
| Standard | Full + sticks | Window | 1.714 / 2.357 | 1.684 / 2.319 | 21.064 | 9.983 / 10.757 | 6.913 / 8.033 |
| Standard | Full + sticks | Image | 1.433 / 1.923 | 1.347 / 1.651 | 19.342 | 9.222 / 9.889 | 6.283 / 7.238 |

**Repeatability.** Full-grid image medians ranged from 1.246–1.267 ms playing and 1.182–1.220 ms paused in Quick, then 1.205–1.246 ms and 1.178–1.235 ms in Standard. Windowed Standard playing varied from 1.508–1.762 ms. Retained all runs. Recheck noise with identical binaries on the day of any A/B trial.

**Sensitivity.** Compared each change with the full grid in the same round. Skeletons increased image playback medians in all six rounds by 0.168–0.214 ms and paused medians by 0.104–0.366 ms. Windowed playback rose in five of six rounds and paused in all six. The one playback reversal (−0.036 ms) fell within the windowed spread. No consistent reversal exceeded the observed noise.

The partial camera saved 0.013–0.062 ms playing in all six windowed rounds, but only four image rounds improved. The camera also changes projected size and overdraw. Paused changes were mixed. Transition results were particularly sensitive to order and timing. For example, Standard partial cold entry rose in all three image runs and fell in all three windowed runs, but the 1.900 ms decrease between windowed medians was smaller than the 3.600 ms full-grid range. Avoid inferring a culling benefit or a transition regression from this sample.

#### Stage 3 rendering and completion evidence

Used a separate local copy of `cf71ec9` under `experiments/headless-review/cf71ec9/`. Its `build.py`, `capture.py` and `analyse.py` run from the main workspace root. The source copy and scripts are local experiments. Images, per-frame logs and commands are under `target/headless-review/cf71ec9/`. The regular executable retained its original hash.

**Pixels.** Captured Quick paused frame 80 at `running` time zero on the actual benchmark cameras. Fixed the displayed statistics at 60 FPS and progress at 20/250 for comparison. Inspected the HUD, model silhouettes and green sticks. All ten 800 × 600 window/image pairs matched exactly in decoded RGB. The vertex and native multi-draw paths each covered both views with sticks off and on. A compute direct control covered both views with sticks off. Corresponding images also matched across paths.

| Paused camera | Spawned | Visible and submitted | Indices before instancing | Surface + outline instances | Pixels changed by sticks |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full | 266 | 266 | 3,374,652 | 532 | 16,931 |
| Partial | 266 | 173 | 2,195,574 | 346 | 40,599 |

**Work submitted.** Counted [direct calls](../../../crates/bevy_animated_pointclouds/src/render/draw.rs), [indirect members](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs) and [skinning work](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) at the submission sites. Each visible character used two instances. Direct paths issued one indexed call per character. Native multi-draw issued one call containing all visible draws. The partial camera saw 171–173 characters during playback as bounds moved. The original fixture's 119 belongs to a different camera.

The default path used vertex skinning. The experimental multi-draw build reported native support. Used `NoIndirectDrawing` on the camera to force the compute direct control in that build. Both compute paths dispatched once per playing sample for the visible characters, recomputed the pause pose once and reused it throughout paused sampling. Both took the vertex path on single-character warmup frame zero while compute preparation became ready. No measured grid sample fell back. Emulated multi-draw and the separate compute-only release build remain unverified here.

**Completion.** Tagged updates through extraction and registered one `on_submitted_work_done` callback per rendered frame after Bevy submitted its camera work. This counts frame boundaries, including prior skinning work on the queue. It does not count individual queue submissions or measure GPU time. Checked the outgoing frame intervals beginning at warmup index 30 or 120 through 279 or 619. The next update changes phase, so its rendered pose belongs to the new phase.

All 20 Quick captures tracked 802 updates each. Four Standard full-grid diagnostics without screenshots tracked 2,062 each. Through the final settle frame all 24,288 update IDs matched render frames with a camera target and completed callbacks after draining. Outstanding counts were one on 24,285 frames, two on two frames and three on one. The Standard vertex image run returned to one by playing frame 578. Every run had one outstanding callback before its final bounded device poll, which completed in 0.25–0.67 ms against a 10 s limit. No sustained growth. Local analysis rejected synthetic missing targets, stalled completion and a rising backlog.

Keep all probes out of ordinary runs. The instrumented Standard vertex image run measured 1.316 ms playing and 1.279 ms paused, above the uninstrumented ranges. Counters, callbacks and per-frame logging changed together, so their individual costs are unknown.

#### Checkpoint C decision

- Approved headless A/B comparisons for **full-grid playing and paused medians** on this machine. Compare matched offscreen runs, establish A/A noise first and confirm marginal results windowed. Keep windowed and offscreen timing series separate.
- Keep **partial-grid comparisons, p95 and five-frame transitions** exploratory. Require windowed confirmation for decisions. Keep cold entry separate. Avoid projecting offscreen intervals onto displayed FPS.
- At Stage 4 verify actual submission paths on each release binary before any indirect comparison. This calibration establishes no direct versus indirect performance result. Recalibrate for different adapters or workloads.

### Stage 3.5 — Explore GPU timestamps

Can Bevy explain how much GPU time goes into skinning and drawing the grid? Use a local experiment under `experiments/` with the full-grid Quick workload and `bevy_voxel_anim/experimental-compute-skinning`. Keep profiling opt-in and the ordinary timing CSV unchanged.

- [x] Check timestamp and pipeline statistics support on the adapter and which features the device enabled. Record unavailable metrics explicitly.
- [x] Enable Bevy's `RenderDiagnosticsPlugin` alone first. Inventory CPU and GPU timings and counters. Label `main_opaque_pass_3d` as the whole opaque pass, which includes the [voxel draws](../../../crates/bevy_animated_pointclouds/src/render/draw.rs).
- [x] Try one diagnostic span around the [compute skinning pass](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs). Distinguish dispatch, paused centre reuse and vertex fallback. Avoid per-character queries or splitting the opaque pass.
- [x] Check whether delayed results can be matched to source frames and playback phases. Count missing samples and drain outside sampling. Compare repeated profiling-off and profiling-on runs of the same release build against A/A variation.

**Checkpoint C.5** — Review sample coverage, measurement scope and overhead. Decide which metrics, if any, belong in a separate diagnostic report alongside Stage 4. Keep CPU argument construction, uploads and submission costs separate from GPU timings. If Bevy cannot provide reliable results, record the limitation and defer custom query buffers or external profiling. Stage 4 can proceed with wall-clock measurements alone.

#### Stage 3.5 GPU diagnostics · `538776e`

Used an isolated copy under `experiments/headless-review/538776e/`. Built once with `cargo build --locked --release --manifest-path experiments/headless-review/538776e/Cargo.toml --target-dir target --bin stage35_probe --features bevy_voxel_anim/experimental-compute-skinning`. Ran `stage35_probe.exe benchmark --headless --preset quick`. The local `PROBE35` switch controls diagnostics. The production renderer, command line and CSV are unchanged.

**Capabilities and stock inventory.** Vulkan on the RTX 5070 Ti with driver 617.42 supported and enabled all four requested features on the existing device. These were timestamp queries, timestamps inside encoders and passes, and pipeline statistics. The queue reported 1 ns per tick. This conversion factor does not establish measurement accuracy.

The first pilot enabled only Bevy 0.20.1's `RenderDiagnosticsPlugin` and read fresh measurements from `DiagnosticsStore`. All nine spans reported CPU and GPU elapsed time.

| Stock spans | Additional counters |
| --- | --- |
| `main_opaque_pass_3d`, `ui` | Vertex and fragment shader invocations, clipper invocations and primitives out |
| `bin_unpacking`, `early_mesh_preprocessing`, `uniform_allocation` | Compute shader invocations |
| `auxiliary_views`, `clustering`, `per_view_shadow_pass`, `upscaling` | None |

`main_opaque_pass_3d` covers the whole opaque pass, including voxel draws and any alpha-mask draws. Stock diagnostics expose neither voxel-only draw time nor the separate skinning submission. The full probe added one `voxel_skinning` pass span around pipeline binding and all dispatches. It excludes job preparation, uploads and queue submission. CPU spans measure recording time. These timings cannot isolate CPU argument construction or total frame latency.

**Trial design.** After three pilots (`stock`, `tagged`, `full`), ran `python experiments/headless-review/538776e/bench.py pairs` and checked the logs with `analyse.py` from the workspace root. All 24 fresh processes completed sequentially. Four rounds each included a separate off/off control pair, an off/full pair and the two intermediate configurations. Reversed pair order on alternate rounds. Retained all results. Commands, executable hash, exit codes and logs are under `target/headless-review/538776e/`.

Verified identical workload and cache reports, including 266 vanilla models, 562,442 points, local `running`, full grid, direct draws with compute skinning, sticks off, 800 × 600 image at scale 1, 4× MSAA, en-GB and local transport 150°–175°. The same release binary ran all modes (SHA-256 `518B50034E3B4A63087A480C9BBC010C8362031A56B6F1A9688A265ECCB52256`).

**Pass timings.** Medians of four full-probe run medians. Each phase covers outgoing frames 30–279. Missing batches are excluded and counted below.

| Pass and phase | Matched samples | GPU median | GPU run medians | CPU recording median |
| --- | ---: | ---: | ---: | ---: |
| Skinning, playing | 1,000 / 1,000 | 17.66 µs | 17.66–17.92 µs | 0.9 µs |
| Whole opaque pass, playing | 1,000 / 1,000 | 422.91 µs | 422.66–422.91 µs | 30.55 µs |
| Skinning, paused | No dispatch | Reused | — | — |
| Whole opaque pass, paused | 995 / 1,000 | 416.51 µs | 416.51–416.77 µs | 29.8 µs |

Every sampled frame in both tagged configurations issued 266 posed draws. Playing dispatched a skinning pass each frame. Pausing recomputed time zero once during warmup, then reused the centres. The only vertex fallback occurred on single-character warmup frame zero in each run. The skinning counter gave 34,048 invocations (266 workgroups × 128 lanes). Each lane loops over points. The opaque counter gave 4,499,536 vertex invocations and 2,249,768 clipper invocations and output primitives per matched sample, consistent with two layers of indexed quads.

**Attribution and loss.** A render-world extraction ID identified each phase and step. Bevy's `record_u32` copied that ID into the same batch as the timings. Joined measurements by their common store timestamp, then by ID to the source log. After reporting wall times, polled the device with a 10 s limit and allowed 12 report/drain updates to collect late results. The probe buffered its logs in memory and added no explicit GPU waits during sampling.

Across eight tagged runs, 6,387 of 6,408 tagged frames arrived once and in order. The delay was three updates for 6,376 and two for 11. All 2,000 playing samples arrived. Nine of 2,000 paused samples were missing, including paused step 39 in every run. Another 12 losses were outside sampling, including the last tagged frame in every run. Bevy 0.20.1 passes only the latest completed batch through `RenderDiagnosticsMutex` to `sync_diagnostics`. Overwriting a pending batch could explain gaps. Their exact cause remains unverified. Never infer source phase from arrival time or carry an old value forward.

**Wall-clock overhead.** Median of four run medians in ms. The off row uses the dedicated off/full pairs.

| Probe mode | Playing | Paused |
| --- | ---: | ---: |
| Off | 1.319 | 1.219 |
| Stock diagnostics and store reader | 1.367 | 1.278 |
| Stock plus frame tags and path counters | 1.388 | 1.276 |
| Tagged plus skinning span | 1.384 | 1.312 |

The independent off/off differences ranged from −0.031 to +0.034 ms playing and −0.009 to +0.043 ms paused. Full minus off had a paired median of +0.049 ms playing (+3.7%, three of four slower, range −0.127 to +0.077 ms). The reversal included a 1.515 ms off run. Paused increased in all four pairs by +0.048 to +0.146 ms, with a paired median of +0.086 ms (+7.0%). The intermediate configurations do not establish an isolated cost for tagging or the extra span.

**Recommendation for C.5.** Keep Stage 4's timed comparisons profiling-free. Use separate, optional diagnostic runs for whole opaque and dispatched skinning GPU medians, invocation counts, dispatch/reuse/fallback counts and matched/expected coverage by phase. Report unsupported or missing metrics explicitly. Keep CPU spans as context only. Defer custom query buffers and external profiling. This trial measured direct draws only.

### Stage 4 — Automate matched A/B comparisons

- [x] Add a PowerShell script accepting two prebuilt executables, a shared workload, the intended difference, pair count and fresh output directory. Record hashes, revisions and build settings when known. Run fresh processes sequentially without rebuilding. Save commands, stdout, stderr, exit codes and parsed results per run.
- [x] Establish A/A noise with the same binary on both sides. Default to three Quick pairs, alternating AB then BA. Limit headless conclusions to [full-grid playing and paused medians](#checkpoint-c-decision). Label other headless metrics exploratory. Support two visible controls for older revisions. Reject mixed targets, adapter changes, workload mismatches, unexpected fallback, missing scenarios and interrupted runs.
- [x] Report per-run medians and p95s, paired changes in ms and percent, ranges and direction consistency. Separate cold entry, warm entry, exit, playing and paused. Transition p95 is the slowest cycle for these presets. Treat changes within A/A variation as inconclusive. Repeat with Standard before claiming a regression.
- [x] Test the parser with complete, malformed and mismatched reports. Exercise an A/B trial where only the intended variable differs. Fail invalid comparisons and keep timing changes advisory until repeatability supports a threshold.

#### Stage 4 results

[Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) starts with three pairs of the same release executable. Supply `-Candidate` and `-Difference` for a second series, or use `-CompareOverlay` to change only the skeleton overlay. Each series runs AB, BA, AB by default. Use `-Windowed` for visible controls. The script checks SHA-256 before each launch, clears verbose Rust logging in child processes and saves each command, exit code, both streams and parsed results. Use a fresh output directory.

```powershell
.\scripts\benchmark\Test-Report.ps1
.\scripts\Compare-LabBench.ps1 -Baseline .\target\release\animatrwr.exe `
    -BaselineRevision cf71ec9 -BaselineBuild 'release default vertex' `
    -CompareOverlay -Output target/headless-review/4901c45/overlay
```

The [report parser](../../../scripts/benchmark/Report.ps1) writes per-run timings and signed B − A changes to `pairs.csv`. In `summary.csv`, noise is the largest absolute A/A difference for that scenario and statistic. Report the median of pair differences and the median of pair percentages separately. Fewer than three pairs or a median within noise is inconclusive. Outside noise, require a consistent direction for an advisory signal. Keep headless p95, transitions and partial grids exploratory. Transition p95 is the slowest cycle. Cold entry has one sample per process.

**Quick trial.** Used the [Stage 3 release binary](#stage-3-timing-controls--cf71ec9) with the same hash, RTX 5070 Ti, Vulkan 617.42, 800 × 600 image, 4× MSAA, en-GB, vanilla local `running`, 266 models and 562,442 points. All 12 processes completed. Positive values mean slower with the overlay enabled.

| Full-grid median | A/A changes in ms | A/B changes in ms | Median paired change | Slower pairs |
| --- | --- | --- | ---: | ---: |
| Playing | +0.049, +0.043, −0.008 | +0.182, +0.345, +0.334 | +0.334 ms (+26.76%) | 3 / 3 |
| Paused | −0.015, −0.013, −0.001 | +0.355, +0.270, +0.538 | +0.355 ms (+28.70%) | 3 / 3 |

This confirms sensitivity to extra drawing on this setup. Repeat with Standard before claiming a regression. No direct versus indirect timing comparison was attempted.

**Checks on Windows PowerShell 5.1.** The [offline tests](../../../scripts/benchmark/Test-Report.ps1) passed, including malformed, missing and duplicate rows, wrong sample counts, non-finite timings, workload and adapter mismatches, reported fallback, paired arithmetic and exploratory labels. Replayed all 36 Stage 3 reports and the pre-headless Stage 1 control. Older windows require an adapter log and leave actual viewport, MSAA and locale unverified.

Local evidence under `target/headless-review/4901c45/` includes a one-pair Standard smoke test using identical release copies and a spaced installation path, an A/A-only run with inherited trace settings, and a rejected CLI error (exit 2). In `build-mismatch/`, deliberately declaring the vertex candidate as compute-enabled rejected AB-01-B. Logs survived, neither CSV was published and repeating the output path was refused.

**Limit for 6D.5.** Include exact Cargo feature names in `-BaselineBuild` and `-CandidateBuild` to require their capability logs. The script rejects reported fallback and insufficient support. The current timing output cannot identify a silent per-draw fallback. Verify actual submissions separately on the same binaries before interpreting renderer timings. Keep profiling out of the timing series.

#### First application — Plan 18, 6D.5

| Build | Feature on `animatrwr` | Required evidence |
| --- | --- | --- |
| A · Direct | `bevy_voxel_anim/experimental-compute-skinning` | Compute centres and direct indexed draws |
| B · Indirect | `bevy_voxel_anim/experimental-multi-draw` | Compute centres and actual indirect groups, with native or emulated support identified |

Build and save A before building B, since both produce the same executable name. Use the [submission fixture](../../../tests/voxel_submission.rs) for correctness. Confirm the paths on the actual release binaries outside timing and report any fallback during sampling. Exclude fallback runs from the intended comparison. Keep the default vertex renderer as a separate reference.

**Checkpoint D** — Demonstrate the A/A report and rejection of a mismatched pair. Agree on the calibrated workloads and hand the performance comparison back to [Plan 18](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect). Stages 5–6 can proceed independently.

### Stage 5 — Extend visual regression checks

The outline example now defaults to headless capture. Use `--windowed` for the visible control. The benchmark CLI still defaults to a window.

- [x] Before changing the [outline example](../../../examples/outline_references.rs), capture two windowed controls in separate directories. Preserve the optional installation path, default `target/outline-references/` output and all eight filenames. Leave the [historical two-camera references](../../../docs/outline-baseline/README.md) untouched.
- [x] Use `Screenshot::image` for the offscreen path. Preserve 800 × 600 RGB output, dark background, 4× MSAA, hidden HUD and sticks, paused `running` at 0.100 s, camera transforms, visibility and depth swaps.
- [x] Replace fixed 120- and 15-frame waits with asset, pose, pipeline and draw readiness followed by a complete rendered frame. Match one outstanding readback to the scene. Fail on timeouts, stale or blank images, missing files and incorrect dimensions.
- [x] Add a separate image comparison mode for prebuilt examples. Compare two offscreen repeats with the matching visible controls in the same colour space. Start with exact decoded pixels. Report changed counts, maximum channel delta and difference bounds. Save both images and a difference image on failure. Investigate format, gamma, MSAA and scale before reviewing any per-fixture tolerance. Never overwrite references automatically.
- [x] Add an opt-in HUD fixture with fixed pose, FPS, frame time, progress, language and notices. Test British English and expanded text. Keep transparent exports under the [Photographrwr workflow](../../skills/photographrwr/SKILL.md).

**Checkpoint E** — Review all eight pairs and verify a deliberate pose or camera change is detected. Switch the example to headless by default only after approval.

#### Stage 5 results

**18 December 2026 · based on `90a691d`.** Captured two controls with the original release example in separate working directories before editing it. Rebuilt with default features and ran the new [example](../../../examples/outline_references.rs) twice in each mode. All runs used the same RTX 5070 Ti, Vulkan driver 617.42 and installed vanilla catalogue of 266 models. Kept the historical references untouched.

| Comparison | Result |
| --- | --- |
| Original windowed repeat, revised windowed repeat and headless repeat | 8/8 exact in each comparison |
| Original windowed vs headless, both runs | 8/8 exact each |
| Revised windowed vs headless, both runs | 8/8 exact each |
| Deliberate camera change, `close.png` vs `side.png` | Correctly failed with 75,796 changed pixels, maximum channel delta 240 and inclusive bounds (93, 22) to (569, 532) |

Inspected the grid, agent and panda depth swaps and all five single-character cameras. The [comparator](../../../examples/outline_references/images.rs) found zero differing RGB channels across 56 matched image pairs. No tolerance was needed on this adapter. The deliberate failure saved both inputs and an absolute difference under `camera-change/image/`. Missing inputs and attempts to overwrite an existing capture returned errors.

The capture waits for the full catalogue and a paused pose, stable visible billboards, pipeline readiness and draw confirmation for each visible character. It checks one draw per frame using the renderer's existing acknowledgement, so a dense grid can take longer than a single character. Only one screenshot can be outstanding. The whole run has a 90 s timeout. This is an untimed correctness check.

**HUD.** The [opt-in tests](../../../src/plugins/viewer/tests/offscreen.rs) use the embedded character without requiring an installation. Freeze `dancing, flossing` at 0.100 s, the clock at 60.0 FPS (16.67 ms), Quick single warmup at 20/30 and notices off. Require the selected language, visible character, status and statistics, then two identical readbacks before saving an RGB image. Expanded text remains test-only. Both locales reproduced exactly across separate test processes. Changing language affected 13,163 pixels. The expanded labels fit in the panel at 800 × 600.

**Reproduction.** Local evidence is under `target/headless-review/90a691d/stage5/` in `original1`, `original2`, `window1`, `window2`, `headless1`, `headless2`, `hud2` and `hud3`. Use fresh paths for new captures. Without `ANIMATRWR_HUD_OUTPUT` the tests still check the images in memory.

```powershell
cargo build --locked --release --example outline_references
$exe = './target/release/examples/outline_references.exe'
$out = 'target/headless-review/local/stage5'
& $exe --windowed --output "$out/control"
& $exe --headless --output "$out/candidate"
& $exe --compare "$out/control" "$out/candidate" --output "$out/diff"
$env:ANIMATRWR_HUD_OUTPUT = "$out/hud"
cargo test --locked --lib tests::offscreen -- --ignored --test-threads=1
Remove-Item Env:ANIMATRWR_HUD_OUTPUT
```

**Checks passed.** Four example tests, four opt-in viewer GPU tests, 144 application library tests (10 ignored by default), workspace formatting, example compilation and strict application Clippy across all targets. Multiple Bevy apps in the same test process log an existing global logger warning. No GPU validation failures were observed.

### Stage 6 — Verify and document the workflow

- [x] Run the [workspace checks](../../../AGENTS.md#verification) plus installed-content and GPU fixtures. Verify viewer startup, F12, transparent exports, visible and offscreen benchmarks, and the reference example.
- [x] Update the [README](../../../README.md), [LAB BENCH skill](../../skills/benchmark-lab-bench/SKILL.md) and [Photographrwr skill](../../skills/photographrwr/SKILL.md#viewer-regression-checks) with verified commands, prerequisites, artifact paths and guidance on which mode to use.
- [x] User review in `cargo dev` — Check normal startup, enter and leave the grid with X, then press F12 in single view and check the saved pose.

**Checkpoint F** — Routine text and PNG checks run unattended. Every report identifies its execution path. Invalid runs cannot pass. Windowed controls remain available for presentation, input and historical comparisons.

#### Stage 6 results

**18 December 2026 · `6929722` · default features.** Evidence under `target/headless-review/6929722/stage6/`. Windows, Vulkan, RTX 5070 Ti, driver 617.42. Ran timing checks after builds and fixtures finished. Both targets reported 800 × 600 physical and logical pixels, scale 1, 4× MSAA and en-GB. Vanilla supplied 266 models, 562,442 points and the looping `running` clip.

| Check | Result |
| --- | --- |
| Workspace | Formatting, all-target check and both strict Clippy checks passed. `cargo test --workspace --locked` passed 321 tests. The outline example passed four more. |
| Opt-in fixtures | All 29 default-feature opt-in tests passed separately. Ten viewer tests covered installed content, startup, switching, grid, HUD and both F12 cases. Five Photographrwr tests covered transparency, skeletons and recovery. Three catalogue, two rendering integration and nine plugin tests passed. The generated Fluent doctest remains ignored. |
| Outline example | All eight default captures in `candidate/` matched `control/` with `--windowed` and Stage 5's first original control exactly. Both `hud/` locales matched Stage 5. |
| Transparent export | Inspected `agent.png` from `render shot soldier_agent_female -a running -t 0.1 -s 512x512`. The image had 39,829 opaque, 1,361 partially covered and 220,954 transparent pixels. |
| Quick full grid | Both `benchmark --headless` and `benchmark` finished all five CSV rows. Playing and paused medians were 1.256 / 1.161 ms on the image and 1.550 / 1.478 ms in the window. These are single workflow checks with different presentation costs. |
| Reports and failures | The offline report tests passed. One A/A pair produced `smoke/comparison.json`, `pairs.csv`, `summary.csv` and per-run logs. One pair cannot establish noise or performance. An unknown package, incomplete image set and changed camera each exited 1. The camera change again identified 75,796 pixels. |

After the [workspace checks](../../../AGENTS.md#verification), run the GPU tests serially. The commands below cover the default renderer. Plan 18 still needs separate evidence of actual compute and indirect submissions.

```powershell
cargo test --locked --example outline_references
cargo test --locked -p animatrwr --lib -- --ignored --test-threads=1
cargo test --locked -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1
cargo test --locked --workspace --test catalog --test shared_index_buffer --test voxel_submission -- --ignored --test-threads=1
cargo test --locked --workspace --lib -- --ignored --test-threads=1 --skip plugins::viewer::
powershell -NoProfile -File scripts/benchmark/Test-Report.ps1
cargo build --release --locked -p animatrwr --bin animatrwr --example outline_references
```

Use the [outline commands](../../../README.md#rendering-checklist) and [benchmark commands](../../skills/benchmark-lab-bench/SKILL.md#run-a-single-benchmark) on the resulting binaries. The startup and F12 fixtures run offscreen. The visible control exercised window creation and rendering. The user signed off on interactive startup, grid switching and F12 capture in `cargo dev`.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Windowless viewer | [Stage 1 checks based on `c8b418e`](#stage-1-windowless-viewer) | Signed off after the user confirmed `cargo dev` worked. Proceed to offscreen LAB BENCH. |
| B · Offscreen benchmark | [Stage 2 results based on `5cd9f42`](#stage-2-results) | User signed off. Proceed to rendering checks and timing calibration. |
| C · Calibration | [36 timing runs](#stage-3-timing-controls--cf71ec9) and [24 diagnostics](#stage-3-rendering-and-completion-evidence) · `cf71ec9` | User approved [headless full-grid playing and paused medians](#checkpoint-c-decision). Partial grids, p95 and transitions require windowed confirmation. |
| C.5 · GPU timestamps | [Three pilots and 24 Quick runs](#stage-35-gpu-diagnostics--538776e) · `538776e` | User approved separate optional tagged diagnostics. Keep profiling off during wall-clock comparisons. |
| D · Matched comparisons | [Stage 4 results](#stage-4-results) · `4901c45` | User signed off. Retain full-grid playing and paused medians for headless comparisons. Plan 18 can resume 6D.5 with separate submission evidence. |
| E · Reference parity | [Stage 5 results](#stage-5-results) · based on `90a691d` | User signed off. Make headless the default for outline references and retain `--windowed` as the control. |
| F · Workflow adoption | [Stage 6 results](#stage-6-results) · `6929722` | Automated checks passed. User signed off on the interactive review. Resume Plan 18 at 6D.5. |

## Future workloads

- For [pose evaluation](plan_00018_voxel_rendering.md#parallel-cpu-and-gpu-pose-evaluation), measure CPU-only sampling separately from end-to-end frame times. Record clip and clock distribution, paused fraction, character and point counts, features, worker count and active paths. Keep Quick and Standard unchanged.
- If the [archived grid transition regression](plan_00013_lab_bench_transition_regression.md) returns, verify it with matched visible runs and interactive X switches. The historical **+5.180 ms** warm-entry result was windowed.
