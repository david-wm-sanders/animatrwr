# animatrwr — Headless benchmarks and A/B regression checks

**Status** — Proposed · Stage 1 next · Based on `c3ed53b`

Make routine LAB BENCH comparisons, regression reports and reference PNGs possible without repeatedly opening a window. Keep the real renderer, viewer scene and workload. Use a visible window when the question involves presentation, desktop interaction or the experience of switching views.

## Which path should a check use?

| Question | Preferred path | Evidence |
| --- | --- | --- |
| Did parsing, catalogue selection, playback, grid membership or cache reuse change? | Existing Rust tests and package commands | Assertions, counts and diagnostics. No graphics adapter needed for these checks. |
| Did character colours, framing, skeletons or transparent edges change? | Existing Photographrwr CLI and GPU fixtures | Fixed-pose RGBA PNGs or decoded pixels |
| Does F12 preserve the viewer pose and exclude overlays? | Existing windowless [F12 test](../../src/plugins/viewer/photo.rs) | Snapshot and cleanup assertions |
| Did outlines, depth ordering, grid culling or the viewer HUD change? | Offscreen viewer with an image target | Opaque reference PNGs from the viewer camera |
| Did rendering, playback or grid transitions get faster under the same workload? | Unthrottled offscreen LAB BENCH, after calibration | Timings, cache snapshots and material writes |
| Did presentation, input latency, fullscreen, focus, pointer capture or monitor DPI change? | Windowed benchmark or interactive release viewer | Visible playback and platform behaviour |

Headless GPU checks still need a working adapter. Keep CPU-only checks available everywhere. A missing GPU must produce an explicit skip in optional test jobs or a failure for a requested GPU run. Never silently substitute a visible window, embedded model or different adapter for a comparison.

## Proposed interface

Keep `--benchmark` windowed for compatibility with existing scripts and historical measurements. Make `--benchmark --headless` the recommended routine command once verified. Photographrwr already runs headlessly with `--render`.

```powershell
# Proposed commands after implementation
cargo run --release --locked -- --benchmark --headless
cargo run --release --locked -- --benchmark --headless --standard --partial-grid --sticks
cargo run --release --locked --example outline_references -- --output target/references/candidate
cargo run --release --locked --example outline_references -- --windowed --output target/references/control
```

- Require `--benchmark` for `--headless`. Keep the existing preset, grid, sticks, language, package, library and root arguments. Keep the fixed 800 × 600 target. Preserve existing CLI conflicts, including `--window-size` and `--render`.
- Move the reference example to a headless default only after matching the visible path. Preserve its optional positional installation path, eight filenames and default `target/outline-references/` directory. Add `--output` for isolated runs and `--windowed` for comparison.
- Keep timing and screenshot collection in separate processes. A timing run writes text only. A capture run can wait for readback, compare pixels and write files without affecting measured frames.

## Design choices

| Option | Benefit | Trade-off and decision |
| --- | --- | --- |
| Reuse Photographrwr unchanged for everything | Existing transparent output and pose sampling | Its single-character camera, isolated layers and 60 Hz schedule change the workload. Keep it for character exports. |
| Share the windowless runtime and attach the real viewer to an image | Exercises the same grid, render passes, culling, HUD and cache | Requires explicit viewport and pacing. **Preferred for new GPU checks.** |
| Hide or minimise a native window | Smallest startup change | Still depends on the desktop, surface and focus. Retain visible runs as the presentation control. |
| Skip rendering or replace the viewer with a synthetic scene | Fast logic tests | Use existing CPU tests for this. Such a run cannot establish renderer performance. |

```mermaid
flowchart TD
    Q{Needs GPU output?} -->|No| CPU[Tests and package reports]
    Q -->|Yes| W{Needs a real window?}
    W -->|Yes| Live[Visible viewer or LAB BENCH]
    W -->|No| Runtime[Windowless Bevy runtime]
    Runtime --> Photo[Photographrwr character exports]
    Runtime --> Viewer[Viewer camera targeting an image]
    Viewer --> Timed[Unthrottled LAB BENCH]
    Viewer --> Fixed[Fixed scene and pose]
    Timed --> Text[Timing and workload reports]
    Fixed --> Pixels[Readback and image comparisons]
```

## Delivery stages

### Stage 1 — Establish controls and share windowless startup

- [ ] Record a fresh release Quick run and two runs of the current [outline example](../../examples/outline_references.rs) before changing it. Save commands, revision, package and library, driver, adapter, backend, DPI, actual viewport, projection, MSAA and outputs under `target/headless-review/<revision>/<run>/`. Keep committed [historical images](../../docs/outline-baseline/README.md) intact. They illustrate an earlier two-camera renderer.
- [ ] Extract the common setup from [Photographrwr](../../src/plugins/photographrwr/runtime.rs) and the F12 test. Use no primary window, no Winit event loop, explicit shutdown and one schedule runner. Keep the current capture cadence for exports and use Bevy’s no-wait loop for timing. Keep normal asset, render and voxel plugins.
- [ ] Share image-target creation, GPU startup diagnostics and bounded shutdown where useful. Keep character selection, transparent compositing, PNG publication and the two voxel draw readiness checks specific to their existing callers. A grid needs its own readiness checks.
- [ ] Retarget the existing [viewer camera](../../src/plugins/viewer/camera.rs) before the first render. Keep its projection, clear colour, default UI camera, scene layers and green skeleton gizmos. Hold the image handle for the run. Avoid a second viewer camera or a dummy window.
- [ ] Audit window-dependent UI and input systems. In particular, the [toolbar](../../src/plugins/viewer/ui/tools/layout.rs) falls back to 1280 × 720 and the [HUD](../../src/plugins/viewer/ui/hud.rs) uses automatic width without a window. Supply the target’s actual logical size at scale 1 for offscreen layout. Keep normal window sizing intact.

**Checkpoint A** — Prove the real viewer renders a known character into a non-empty image with zero window entities and no Winit plugin. Run existing Photographrwr and F12 GPU tests. Confirm normal windowed startup still works.

### Stage 2 — Convert visual regressions first

- [ ] Use `Screenshot::image` for offscreen references. Keep the existing 800 × 600 RGB output, dark background, 4× MSAA, hidden HUD and sticks, paused `running` at 0.100 s, camera transforms, character visibility and depth swaps. Preserve all eight scenes, including the close grid view.
- [ ] Confirm the expected catalogue, model identities, pose, camera, geometry and visible pipelines before capture. Replace fixed waits of 120 and 15 frames with readiness followed by a complete rendered frame. Allow one outstanding readback, match it to its scene and fail on timeout, stale results, blank frames or incorrect dimensions. Check foreground against the background colour for opaque images.
- [ ] Compare two headless repeats and the matching current windowed shots. Compare decoded RGB or RGBA in the same colour space. Report changed pixels, maximum channel delta and difference bounds. Save A, B and a difference image on mismatch. Keep alpha comparisons separate for transparent exports.
- [ ] Start with exact equality on the same adapter and build. Investigate surface format, channel order, gamma, MSAA and viewport differences before accepting any tolerance. Document unavoidable differences per fixture. Never automatically replace a reference or loosen a threshold.
- [ ] Add a separate opt-in viewer fixture for the HUD and benchmark progress at fixed values. Freeze animation, FPS, frame time, progress, locale and transient notices. Test British English and the expanded test locale. Leave desktop focus, clipboard, cursor and native DPI checks interactive.

**Checkpoint B** — Review all eight pairs, including foreground occlusion and silhouettes. Verify a deliberate pose or camera change is detected. Switch the example default only after visual parity is accepted.

### Stage 3 — Run LAB BENCH offscreen

- [ ] Route the new flag through the existing [entry point](../../src/main.rs), `ViewerPlugin` and [LabBenchPlugin](../../src/plugins/viewer/benchmark.rs). Use the same catalogue, looping `running` clip, `ToggleGrid` messages, camera distances, hollowing defaults, progress HUD and optional green sticks. Apply continuous Winit settings only to visible runs.
- [ ] Preserve wall-clock intervals between updates, real animation time, warmup, sample counts, five-frame transitions and 30 settling frames. Keep first entry separate and repeated transitions paused. Preserve Quick and Standard exactly. Never use fixed simulation time, the export runner’s 60 Hz wait, PNG readback, file output or forced GPU waits inside the timing windows.
- [ ] In a separate untimed verification run, prove both voxel passes reach the image, the partial camera changes visibility, and `--sticks` changes the expected pixels. Record submitted work or render completion counters at settling boundaries to catch a missing render target or runaway queue. If the CPU gets ahead of rendering, quantify the backlog before interpreting throughput.
- [ ] Keep the five CSV scenarios and existing columns, cache lines, material writes and exit codes. Add a distinct metadata line recording windowed or headless, actual image size, MSAA, backend, adapter, driver and language. Report presentation as inapplicable offscreen. Remove the hard-coded `AutoNoVsync` label from headless summaries only.
- [ ] Exercise invalid combinations, missing or incompatible packages, missing looping clips, GPU startup failure, stalled rendering and early exit. Fail clearly on an incomplete run. Keep logs and sample summaries available without requiring desktop interaction.

**Checkpoint C** — Compare Quick and Standard with matched visible controls. Verify model and point counts, cache reuse, material writes, stage ordering and sample counts. Check partial-grid and sticks independently. Record timing differences by scenario. Offscreen update intervals include backpressure but cannot establish presented FPS or input latency.

### Stage 4 — Automate matched A/B comparisons

**Future workload · [Pose evaluation](plan_00018_voxel_rendering.md#parallel-cpu-and-gpu-pose-evaluation)** — Keep Quick and Standard unchanged. For a separate crowd comparison, record the clip and clock distribution, paused fraction, character and point counts, enabled Bevy features, worker count and actual pose and skinning paths. Match those inputs across runs except for the variable under test. Separate CPU-only sampling throughput from calibrated end-to-end frame times.

- [ ] Add a PowerShell comparison script accepting two prebuilt executable paths, a shared workload, run count and fresh output directory. Use a separate reference comparison mode for prebuilt capture examples. Record executable hashes, source revisions when known, build settings, resolved content and hardware. Avoid switching branches or rebuilding during sampling.
- [ ] Default to three matched pairs of headless Quick runs. Launch fresh processes sequentially and alternate A/B then B/A. Use identical settings except for the declared variable. Save arguments, stdout, stderr, exit codes and raw results per run. Reject mixed targets, unexpected workload differences, partial output and missing scenarios.
- [ ] Summarise per-run medians and P95s, paired deltas in milliseconds and percent, ranges and direction consistency. Keep cold entry, warm entry, exit, playing and paused separate. Record invalid runs and reasons. Establish noise with identical binaries first. Treat overlapping results as inconclusive and repeat with Standard before claiming a regression.
- [ ] Test the report parser with complete, interrupted and mismatched logs. Exercise identical images, a known changed image and a missing shot. Return a failing exit status for invalid comparisons and unexpected pixel changes. Keep performance changes advisory until repeatability supports a threshold.

**Checkpoint D** — A/A establishes local variation. A/B detects an intentional visual difference and rejects mismatched workloads. Both sides must support the same execution path. For older revisions use two visible runs or backport identical instrumentation to both in isolated builds.

### Stage 5 — Adopt the workflow

- [ ] Run workspace formatting, locked checks, tests and strict Clippy. Run installed-content and GPU checks separately on a supported adapter. Verify the ordinary viewer, F12, transparent PNGs, visible benchmark and reference example.
- [ ] Update the [README](../../README.md), [LAB BENCH skill](../skills/benchmark-lab-bench/SKILL.md) and [Photographrwr skill](../skills/photographrwr/SKILL.md) with the verified commands, artifact paths, prerequisites and decision table. Keep generated captures, logs and binaries under ignored `target/` directories.

If the [archived grid transition regression](archive/plan_00013_lab_bench_transition_regression.md) returns, use headless comparisons only as a diagnostic. The historical **+5.180 ms** warm-entry result was windowed. Verify any recurrence with matched visible runs and interactive X switches. Keep offscreen results in their own series.

**Acceptance** — Routine text and PNG regression checks run unattended without a desktop window. Every report identifies its execution path. A failed capture or invalid pair cannot produce a passing comparison. Visible checks remain available for presentation and interaction.

## Review log

| Checkpoint | Revision and commands | Evidence and decision |
| --- | --- | --- |
| A · Windowless viewer | | |
| B · Reference parity | | |
| C · Benchmark calibration | | |
| D · Matched comparisons | | |
| E · Workflow adoption | | |
