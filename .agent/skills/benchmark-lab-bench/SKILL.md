---
name: benchmark-lab-bench
description: Run and resume supervised animatrwr LAB BENCH comparisons with Compare-LabBench.ps1. Use for serial latency, bounded throughput, headless A/A noise checks, matched A/B timings, windowed controls, culling, skeleton overlay cost and geometry cache investigations.
---

# Benchmark LAB BENCH

Start with [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) and `-Supervised` for [matched comparisons](#run-matched-comparisons). Live runs require a GPU and a compatible installed catalogue. Pressing `X` in the viewer opens the interactive grid without collecting samples.

## Choose the measurement

| Question | Recommended run |
| --- | --- |
| How long does one update take with the GPU drained? | Use supervised serial pacing, the default. Each update waits for its submitted work. |
| How quickly can updates overlap? | Add `-QueueDepth 2` for bounded throughput. Playing and paused samples can overlap. Each window includes its final drain. Setup, warm-up and transitions stay serial. |
| Which GPU pass is expensive? | Collect [GPU timestamps](../../../tools/gpu-benchmark/src/timestamps.rs) in a separate profiling run. Keep diagnostics out of wall timings. |
| How noisy is this build today? | Supply `-Baseline` alone for A/A pairs of the same executable. |
| Did a change affect performance? | Add `-Candidate` and `-Difference`. The runner measures A/A first, then A/B. |
| How much do skeletons cost? | Use `-CompareOverlay` with one binary. Only the B runs of the A/B series enable sticks. |
| Does culling help? | Compare full and partial grids in separate series. Confirm windowed. Moving closer also changes projected size and overdraw. |
| Does the change affect presentation or transitions? | Use `-Windowed`. Keep the window visible, avoid input and let each process exit. |
| Did a rendering change alter the image? | [Compare deterministic captures](#compare-deterministic-captures) outside timed runs. |

**Headless scope.** The script defaults to an 800 × 600 image. Full-grid `playing` and `paused` medians were calibrated on the RTX 5070 Ti with Vulkan, 4× MSAA and the vanilla roster. Treat headless partial grids, p95 and transitions as exploratory. Confirm marginal results windowed and recalibrate after changing hardware or workload. Keep image and window series separate. Offscreen intervals cannot predict displayed FPS.

## Prepare the workload

Run from the repository root. Keep the machine, power settings, catalogue, language, rotation and camera fixed. Avoid competing builds and GPU workloads. Record revisions, local edits and build flags. Build once per variant and save A under a distinct name **before** building B. Both Cargo builds normally write the same executable.

The default is `game/vanilla` with its own animations. For another roster, check the pairing first. The library needs an exact looping `running` clip. Review rejections and investigate nonzero exits. Timed runs require external content and disable package switching.

```powershell
cargo build --release --locked --bin animatrwr
if ($LASTEXITCODE) { throw 'Release build failed' }
$exe = '.\target\release\animatrwr.exe'

# Optional checks for a different package and animation library
& $exe packages list
& $exe packages check game/vanilla.winter --animations-from game/vanilla
```

For catalogue or cache changes, first run `cargo test --locked -p animatrwr --lib installed_catalog_and_grid -- --ignored --nocapture`. Set `RWR_DIR` for the test if needed. The CLI takes `--rwr-dir` and the other [discovery options](../../../README.md#packages-and-workshop).

## Compare deterministic captures

Use this workflow when an experiment also needs evidence of rendering correctness. `Compare-LabBench.ps1` hashes executables to identify builds. Capture hashes answer a separate question about the rendered bytes. Neither measures performance.

On Windows, prefer [a compressed capture root](../smart-cargo-target-dir-cleaning-strategy/references/captures.md#transparent-ntfs-compression) at `target/captures/<study>/<run>/` for new raw outputs when paths are configurable. Keep existing replay paths intact. Keep compression, hashing and capture writes outside timed runs.

1. Look in the owning plan for an approved manifest. If none exists, [record a reviewed baseline](../smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before replacing build A. Keep GPU readbacks, screenshots and hashing outside timed runs.
2. Capture B with the same case paths and inputs. Record the actual backend, camera, resolution, MSAA and other settings for each run. Prefer raw RGBA when available. Keep runs from different backends independent even if their pixels match.
3. Compare B with the manifest. On a match, skip rebuilding A for image checks. On a difference, check the inventory and settings first. Use the [viewer regression checks](../photographrwr/SKILL.md#viewer-regression-checks) for pixels and the [visibility comparator](../../../tools/voxel-visibility/compare.py) for counters and slot mappings.
4. Record the manifest and comparison paths, matched cases, exceptions and conclusion in the plan. Keep timing CSVs, logs and run settings separately. [Archive independent captures](../smart-cargo-target-dir-cleaning-strategy/references/captures.md#archive-and-restore-captures) when the original files matter.

## Reuse measured VRAM peaks

For repeat workloads, especially with Liftoff, Factorio or Running With Rifles open, size the **additional** allocation from comparable successful runs before asking the user to close a game. The supervisor already counts the game in current adapter use. Never subtract its memory or relax the 85% stop, free reserve (at least 2 GiB), recovery checks or resize allowance. A busy GPU can still distort timings. Use idle runs for performance decisions.

1. Match the adapter, driver, backend, renderer, roster, camera sweep, resolution, MSAA, pacing and readback behaviour. Verify the requested route ran. Include both variants and the heaviest stop. Keep captures separate from timing. For new workloads or changing allocations start from the resource estimate and a small supervised pilot.
2. Select at least two complete reports from accepted runs. The [read-only estimator](estimate_peak.py) checks completion, boundaries, recovery, adapter, driver, backend and pacing. Check workload equivalence yourself. Use explicit run patterns when a series contains rejected attempts.

```powershell
python -B .agent/skills/benchmark-lab-bench/estimate_peak.py $previousSeries 'attempt-*/result.json'
```

3. Take the largest `peak_used_mib - idle_adapter.used`, add the larger of 50% or 512 MiB, then round up to 256 MiB. This margin is a starting estimate for sampled board readings. Use the higher of that result and the known allocation requirement. Budget additional simultaneous resize copies separately. If another process released memory during sampling or evidence is missing, use the conservative resource estimate.
4. Record the reports, maximum growth and chosen budget in the plan. Keep the same budget for both sides. A new estimate requires a fresh series. If admission still fails, inspect the stop and wait for headroom.

## Run matched comparisons

Use PowerShell, Python 3.11+ (`python` or `python3`), a current instrumented release and NVIDIA's `nvidia-smi` on PATH. Run from the repository root. Vulkan is the default. Select `-Backend dx12` in a separate series. On multi-GPU systems, use `nvidia-smi -L` and `-GpuUuid` to select the monitor. The renderer must independently match that board. Stop if telemetry is unavailable or ambiguous.

**Budget first.** [Reuse measured VRAM peaks](#reuse-measured-vram-peaks) for `-PeakMiB` and estimate overlap while replacing resources (`-ResizeMiB`, explicitly zero if none). Use [the qualified Low full-grid example](../../plans/archive/plan_00036_gpu_benchmark_harness.md#4d-serial-pilot--a95eb04) below only for a comparable workload. Never lower an estimate just to pass admission.

```powershell
$compare = '.\scripts\Compare-LabBench.ps1'
$out = "target/gpu-benchmark/aa-$(Get-Date -Format yyyyMMdd-HHmmss)"
$trial = @{
    Supervised = $true
    Baseline = $exe
    Output = $out
    RenderPath = 'vertex-direct'
    BenchmarkArgs = @('--package','game/vanilla')
    Preset = 'quick'
    Pairs = 2
    PeakMiB = 3072
    ResizeMiB = 256
    ReserveMiB = 2048
}
& $compare @trial -DryRun
```

The preview checks the plan and executable hashes offline. Review the order and flags, then run `& $compare @trial` for four headless processes, AB then BA, with the same build on both sides. Live admission checks memory before launch and at the child's request. Two pairs suffice for a smoke check. Use four for an order-balanced noise estimate.

- For a new throughput series, set `$trial.QueueDepth = 2` **before** the preview. Keep pacing identical across both sides. Use a fresh output directory under `target/` for every new series.
- Add `-CompareOverlay` to test sticks, or `-Candidate .\target\candidate.exe -Difference 'Change cache allocation'` for another build. Include the same options in the preview and any resume. Check the budget for the heavier variant.
- The default is three Quick pairs per series, alternating AB, BA, AB. That makes six fresh processes for A/A alone or twelve with A/B. Use `-Pairs` to change repetitions and `-Preset standard` to increase samples per run.
- Use `-Grid partial` or `-Skeleton overlay` for **both** sides. Replace shared arguments together, for example `$trial.BenchmarkArgs = @('--package','game/vanilla.winter','--animations-from','game/vanilla')`.
- Supply `-BaselineRevision`, `-CandidateRevision`, `-BaselineBuild` and `-CandidateBuild` when known. The script hashes binaries and checks for changes before each launch. The output directory name alone cannot identify the binaries.
- Older binaries without the supervisor handshake require a separate legacy comparison. Keep unsupervised, serial and two-frame timings in separate reports. Never retry a rejected supervised workload by silently removing its safeguards.

### Stop and resume

Stop on any failed attempt. Check `comparison.json` for the last attempt's error and inspect its directory. Keep the logs, events, telemetry and manifests together. A zero child exit alone cannot establish success.

| Signal | Action |
| --- | --- |
| Admission rejected | Check the adapter and idle VRAM. Current use plus peak and overlap must stay below 85% and leave at least the reserve (minimum 2 GiB). A preflight failure can occur before any child logs exist. |
| Memory warning or stop | At 75% review whole-board use. At 85% or below the free reserve the supervisor stops the owned workload. Sampled peaks can miss short spikes. |
| Stalled or incomplete | Check `events.tsv` for the last completed frame and boundaries, then both logs. Allow 15 s without progress and 300 s per supervised comparison process. Treat missing telemetry or a missing handshake as failures. |
| Recovery failed | Inspect `result.json` → `recovery` and `telemetry.jsonl`. Check which counter failed and wait for stable readings before considering a retry. |

**Recovery scope.** On Windows the supervisor looks for a live dedicated GPU memory counter for the renderer PID in `workload.pid`. With `scope=process`, that PID has 10 s after exit to disappear from a working counter provider or fall to at most 256 MiB across its adapters. A missing PID gives `remaining_bytes=null`. Losing the provider during recovery fails the check. The wrapper PID is separate.

If the supervisor cannot establish a live workload counter, `scope=adapter` uses the original 256 MiB above idle rule. Check `fallback` for the reason. Admission, the free reserve, live pressure limits and timing boundaries always use the whole adapter. Report `adapter_delta_mib` as a board reading. Other applications can affect both memory and timing.

Reuse the **original** `$out` and arguments. Reconstruct them from the saved plan if the shell changed. The offline preview verifies the accepted prefix and lists outstanding jobs. On live resume an interrupted pair starts again in its original order. A previously accepted pair is reused only if its evidence matches.

```powershell
$state = Get-Content -Raw -LiteralPath "$out/comparison.json" | ConvertFrom-Json
$state.Attempts | Format-Table Number,Group,Session,Status,Error
& $compare @trial -Resume -DryRun
```

After resolving the cause and reviewing the preview, run `& $compare @trial -Resume`. A changed executable, plan, budget, queue depth, backend, driver, device, working directory or tracked environment requires a fresh series. Start fresh if the installed assets changed, accepted evidence is damaged or no manifest exists. Preserve the original evidence.

**Recovery drills only.** For a fresh supervised series, `-TestStopAt AA-02-A` targets an exact job label from the preview. It adds a 32 MiB sampled growth trigger after frame progress while keeping every normal safeguard. The attempt always fails, even if the trigger is missed. Verify the test stop reason, process exit, recovery and partial reports. Omit `-TestStopAt` on resume. The whole interrupted pair must run again.

### Read the reports

1. Require `Status=complete` in `comparison.json`. Only accepted pairs contribute. A partial series can have `pairs.partial.csv` and `summary.partial.csv` or no reports yet. Withhold conclusions until completion. Never discard a slow pair.
2. Check each run's `command.json`, `stdout.log`, `stderr.log`, `result.json` and `parsed.json`. Verify package and library, adapter, driver, target, locale, model count, grid points, pacing, both memory boundaries and recovery. At depth two, `Observed.queue` records 498 oldest waits for Quick or 998 for Standard, two drains and elapsed microseconds per state.
3. Read `pairs.csv` for individual A and B timings. The change is **B − A**, so positive means slower even in BA execution order. Percentages use A as the denominator.
4. Read `summary.csv` for the median paired change, ranges and faster/slower/tied counts. `NoiseMs` is the largest absolute A/A change for that scenario and statistic. Fewer than three pairs or a change within noise is inconclusive. Check direction consistency and repeat with Standard before claiming a regression. The report is advisory.

```powershell
Import-Csv "$out/summary.csv" |
    Where-Object { $_.Metric -eq 'median_ms' -and $_.Scenario -in 'playing','paused' } |
    Format-Table Series, Scenario, DeltaMs, DeltaPct, NoiseMs, Faster, Slower, Assessment
```

### Verify renderer selection

For a same-binary comparison replace `-RenderPath` with `-BaselinePath vertex-direct -CandidatePath compute-direct` or `-BaselinePath compute-direct -CandidatePath compute-indirect`. If using the example above, remove the shared path with `$trial.Remove('RenderPath')` first. The script runs the A/A control on the baseline path. Keep graphics flags out of `-BenchmarkArgs`. Check the requested and active paths, support, member count, calls, dispatches and reuse in each parsed report.

For two builds of the same renderer, use `-Baseline`, `-Candidate`, `-Difference` and a shared `-RenderPath gpu-indirect` (or another explicit path). This holds the renderer fixed across both A/A and A/B.

Compare Medium indirect with High using `-BaselinePath compute-indirect -CandidatePath compact-indirect`. High uses `--graphics high` in standard builds. From [Plan 27 · 2.5](../../plans/archive/plan_00027_point_cloud_render_strategies.md#stage-25--separate-high-and-ultra), strict High also requires the hardware Standard composite. Record the outline style when comparing against older two-instance Classic High. Medium still uses billboards in all builds. Check for `active=compute-indirect` on both sides and `compacted_members` equal to `members` on High. These count submitted character commands, including empty draws. Use [F7](../../../tools/voxel-visibility/README.md#live-visibility-diagnostics) outside timed runs for retained voxel counts. A bypass during measured frames or transitions invalidates a High run.

Use `-BaselinePath compact-indirect -CandidatePath compute-raster` to compare High and Ultra with Standard outlines. For Ultra require `active=compute-raster`, zero billboards, partial and hidden actors, and full composition. The full-grid total is models × frames × 2. A camera can report Pending during initial warmup. Reject missing, stale or mixed reports in samples and transitions. Measure proximity fades and the hardware main-only control separately using the [9.6D probes](../../plans/archive/plan_00025_compute_rasterisation.md#96d--measure-the-integrated-route).

For historical comparisons only, `-LegacyCompact` is incompatible with `-Supervised`. With `-RenderPath compact-indirect` it passes `--graphics medium --submission indirect --compact-voxels` to both older probe binaries. Keep their original feature flags in each build description.

Compare CPU-built and GPU-built commands with `-BaselinePath compute-indirect -CandidatePath gpu-indirect`. The latter requires native indirect count support. Its call count records submitted API calls. Its member total is the CPU visibility reference, so use a separate GPU readback test when verifying exact counts.

For a single run, use `--graphics medium` for compute and add `--submission indirect` or `--submission gpu-indirect` for multi-draw. Auto uses vertex/direct. For legacy binaries only, include `experimental-compute-skinning` or `experimental-multi-draw` in build descriptions to require capability logs. Verify legacy submissions separately because the limits alone cannot prove which path drew.

Check dispatch during playback, centre reuse while paused, vertex fallback and direct versus indirect submissions. Distinguish native support from possible emulation. Exclude unexpected fallback during sampling. Keep GPU diagnostics, screenshots and verbose tracing outside timed runs. The runner clears `RUST_LOG` in its child processes. If the report format changes, run the [offline parser checks](../../../scripts/benchmark/Test-Report.ps1).

## Run a single benchmark

To qualify one process before pairing, run [supervise.py](../../../tools/gpu-benchmark/supervise.py) directly with a fresh output path. This example uses the Low pilot budget. Require a zero exit, both boundaries in `result.json`, no stop reason and successful recovery. Check the workload report separately.

```powershell
$out = "target/gpu-benchmark/pilot-$(Get-Date -Format yyyyMMdd-HHmmss)"
python -B tools/gpu-benchmark/supervise.py --case lab-quick-low-full --backend vulkan `
    --peak-mib 3072 --resize-mib 256 --reserve-mib 2048 --deadline 300 --output $out -- `
    $exe benchmark --headless --preset quick --grid full --skeleton off `
    --package game/vanilla --graphics low --submission direct
if ($LASTEXITCODE) { throw "Stopped. Inspect $out before another run." }
```

### Ordinary CLI runs

Direct CLI runs use the application's usual pacing without external memory supervision. The CLI defaults to a visible window with `AutoNoVsync`. Add `--headless` for an image with no presentation. The aliases `bench` and `lab` accept the same options.

| Preset | Example using the release executable | Warmup per state | Samples per state | Grid cycles |
| --- | --- | ---: | ---: | ---: |
| Quick | `& $exe benchmark --headless` | 30 | 250 | 3 |
| Standard | `& $exe benchmark --preset standard` | 120 | 500 | 10 |

Append `--grid partial` to move to 30% of the full-grid camera distance. All characters still animate. Append `--skeleton overlay` to draw the green sticks.

Save both streams under a fresh `$out`. In PowerShell, inspect the native exit code immediately. Bevy writes normal diagnostics to stderr.

```powershell
$out = "target/gpu-benchmark/ordinary-$(Get-Date -Format yyyyMMdd-HHmmss)"
New-Item -ItemType Directory -Path $out -ErrorAction Stop | Out-Null
& $exe benchmark --headless > "$out/stdout.log" 2> "$out/stderr.log"
if ($LASTEXITCODE) { throw "Benchmark failed. Inspect $out/stderr.log" }
Get-Content "$out/stdout.log"
```

Require `LAB BENCH target=image` for headless or `target=window` for the visible control. Check size, scale, MSAA and all five timing rows. Reject missing or incomplete summaries even if a window closed normally. Keep screenshots and image comparisons in a different run.

## Register a new workload

For a custom serial fixture, follow the [surface trial](../../../crates/bevy_rwr_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs). Run one instrumented release executable through the single-process supervisor. Replace the command after `--` and give the case a distinct label. Estimate peak buffers, attachments and scratch space in MiB, rounding up. Count old allocations that survive a resize separately. For example, 512 MiB of peak growth with 128 MiB of additional overlap uses `--peak-mib 512 --resize-mib 128`.

Install the [driver](../../../tools/gpu-benchmark/src/lib.rs) on a synchronous Bevy app after render setup and before its first update. Request [admission](../../../tools/gpu-benchmark/src/supervision.rs) before allocating or resizing targets. The final timing request covers one fixed workload. In a fixture returning `std::io::Result<()>` with `app: &mut App` and a ready renderer, the core sequence is

```rust
use gpu_benchmark::{completed, install, supervision};

assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
install(app, false);
supervision::admit(app, "startup")?;
// Allocate the scene here. Call admit again before each target change.
supervision::admit_timing(app, "steady")?;
for _ in 0..30 { app.update(); }
let start = completed(app);
supervision::boundary(app, "before")?;
let clock = std::time::Instant::now();
for _ in 0..250 { app.update(); }
let elapsed = clock.elapsed();
assert_eq!(completed(app), start + 250);
supervision::boundary(app, "after")?;
eprintln!("250 serial updates in {elapsed:?}");
```

Gate sampling on readiness and verify the expected draws, feature path and results in the fixture. Fail on missing work. The harness reports completed frames after the GPU wait. Keep setup, boundary acknowledgements and readbacks outside timing. For a runner-driven app, see [LAB BENCH](../../../src/plugins/viewer/benchmark.rs) for `install_if_supervised`, phase changes and queue windows. Independent fixtures remain serial.

## Interpret the measurements

| Scenario | What one sample measures |
| --- | --- |
| `playing`, `paused` | Wall time between application updates, including render waits. Each state warms up separately. Paused holds time zero. |
| `first_entry_5_frames` | One cold entry including initial grid geometry creation. |
| `entry_5_frames`, `exit_5_frames` | Total time over five frames beginning with the toggle. Each measurement is followed by 30 settling frames. |

Compare median and nearest-rank P95 in milliseconds. Lower is faster. For both presets the transition P95 is the slowest observed transition in that direction. Keep cold entry separate. Frame intervals include renderer backpressure and cannot isolate GPU time or presentation latency.

- **Voxel bindings** describe how resources are bound. `voxel_bindings mode=custom material_assets=0` means voxel draws use custom bind groups. Inspect render-world `VoxelBindGroups::len()` and `created()` for resident groups and cumulative creations per device. Track appearance component changes and GPU uploads separately. Older builds report `material_writes` as Bevy asset modification events. Event counts do not measure GPU transfers.
- **Cache reuse** — Compare `first_grid` and `last_grid` for cumulative hits, misses, retained entries and payload bytes. The legacy `buffers_built` field counts model ranges built on misses. Several ranges can share a single GPU page. The legacy `meshes_built` field stays at zero with the shared index buffer. Further hits are expected. Investigate new builds or misses after warmup with unchanged models.
- **Scene and cache** — `scene_points` counts bound voxels once per spawned character, including repeats and off-screen characters. `cached_points` counts each cached model once, including inactive ones. Returning to single view can reduce the scene count while the cache stays warm.
- **Geometry bytes** — `payload_bytes` covers cached point records and the shared index buffer once. Check `shared_index_buffer_quads` and `shared_index_buffer_bytes` for retained capacity after larger draws. Account for unused page capacity, temporary resize copies, CPU recovery records and evicted ranges held by draws or captures separately. Use an untimed diagnostic run to measure physical page counts, growth and upload traffic.

### Historical runs

The full-detail renderer draws all bound points. For the same 266-model vanilla roster, `first_grid` now reports `scene_points=562442`. Older `hollowing=Faces` runs reported `gpu_points=522837` and `source_points=562442`. Compare the old `gpu_points` with the new `scene_points` to identify workload differences. Use the recorded revision and filter when reviewing historical results. Keep timings from different point counts separate.

The `geometry_cache` line no longer includes `hollowing`, `source_points`, `gpu_points`, `removed_points` or `reduction_pct`. Timing CSV columns are unchanged.

## Report the result

Include the commands, package and library keys, conditions, repetitions and any exclusions. Treat different rosters or libraries as separate workloads. Use one row per scenario and configuration.

| Revision | Preset / view / sticks | Models / grid points | Scenario | Samples | Median ms | P95 ms |
| --- | --- | --- | --- | ---: | ---: | ---: |
| | | | | | | |

For comparisons, include the target, pacing, binary identities, evidence directory, pair count, median paired change in ms and percent, A/A noise and direction consistency. For supervised runs include the budget, peak growth over idle, recovery and any interrupted attempts. State which submission paths were verified and any outstanding limits. Report cache changes and paused writes when measured.

See the [benchmark implementation](../../../src/plugins/viewer/benchmark.rs) for measurement boundaries, the [runtime cache](../../../crates/bevy_rwr_anim/src/cache.rs) for payload accounting and the [README](../../../README.md#benchmark-lab-bench) for user commands.
