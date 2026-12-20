---
name: benchmark-lab-bench
description: Run animatrwr LAB BENCH and compare prebuilt releases with Compare-LabBench.ps1. Use for headless A/A noise checks, matched A/B timings, windowed controls, culling, skeleton overlay cost and geometry cache investigations.
---

# Benchmark LAB BENCH

Use [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) for comparisons. Use `animatrwr benchmark` for a single run. Both require a GPU and a compatible installed catalogue. Pressing `X` in the viewer opens the interactive grid without collecting samples.

## Choose the measurement

| Question | Recommended run |
| --- | --- |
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

1. Look in the owning plan for an approved manifest. If none exists, [record a reviewed baseline](../smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before replacing build A. Keep GPU readbacks, screenshots and hashing outside timed runs.
2. Capture B with the same case paths and inputs. Record the actual backend, camera, resolution, MSAA and other settings for each run. Prefer raw RGBA when available. Keep runs from different backends independent even if their pixels match.
3. Compare B with the manifest. On a match, skip rebuilding A for image checks. On a difference, check the inventory and settings first. Use the [viewer regression checks](../photographrwr/SKILL.md#viewer-regression-checks) for pixels and the [visibility comparator](../../../tools/voxel-visibility/compare.py) for counters and slot mappings.
4. Record the manifest and comparison paths, matched cases, exceptions and conclusion in the plan. Keep timing CSVs, logs and run settings separately. [Archive independent captures](../smart-cargo-target-dir-cleaning-strategy/references/captures.md#archive-and-restore-captures) when the original files matter.

## Run matched comparisons

Use a fresh output directory per invocation. These PowerShell examples assume Windows release paths. Replace the two saved executable paths and example change description with the actual comparison.

```powershell
$compare = '.\scripts\Compare-LabBench.ps1'
$out = "target/headless-review/$(git rev-parse --short HEAD)/$(Get-Date -Format yyyyMMdd-HHmmss)"

# Choose one. Both comparison modes already include their own A/A controls.
& $compare -Baseline $exe -Output "$out/noise"
& $compare -Baseline $exe -CompareOverlay -Output "$out/overlay"
& $compare -Baseline .\target\baseline.exe -Candidate .\target\candidate.exe `
    -Difference 'Change cache allocation' -Output "$out/cache"
```

- The default is three Quick pairs per series, alternating AB, BA, AB. That makes six fresh processes for A/A alone or twelve with A/B. Use `-Pairs` to change repetitions and `-Preset standard` to increase samples per run.
- Use `-Grid partial` or `-Skeleton overlay` for **both** sides. Pass other shared options as individual arguments, for example `-BenchmarkArgs @('--package','game/vanilla.winter','--animations-from','game/vanilla')`.
- Supply `-BaselineRevision`, `-CandidateRevision`, `-BaselineBuild` and `-CandidateBuild` when known. The script hashes binaries and checks for changes before each launch. The output directory name alone cannot identify the binaries.
- For older window-only builds, use `-Windowed` for the whole series. If only the legacy adapter log is available, verify actual viewport, MSAA and locale separately. Older output formats may require manual comparison.

### Read the reports

1. Check `comparison.json` and each run's `command.json`, `stdout.log`, `stderr.log` and `parsed.json`. Verify the intended change, package and library, adapter, driver, target, locale, model count and grid points. On rejection, inspect the failed run, correct the cause and start a fresh series. Never discard a slow pair just because it is slow.
2. Read `pairs.csv` for individual A and B timings. The change is **B − A**, so positive means slower even in BA execution order. Percentages use A as the denominator.
3. Read `summary.csv` for the median paired change, ranges and faster/slower/tied counts. `NoiseMs` is the largest absolute A/A change for that scenario and statistic. Fewer than three pairs or a change within noise is inconclusive. Check direction consistency and repeat with Standard before claiming a regression. The report is advisory.

```powershell
# Full-grid overlay example. NoiseMs comes from the matching A/A controls.
Import-Csv "$out/overlay/summary.csv" |
    Where-Object { $_.Series -eq 'AB' -and $_.Metric -eq 'median_ms' -and $_.Scenario -in 'playing','paused' } |
    Format-Table Scenario, DeltaMs, DeltaPct, NoiseMs, Faster, Slower, Assessment
```

### Verify renderer selection

Current releases include all billboard paths. For a same-binary comparison pass `-BaselinePath vertex-direct -CandidatePath compute-direct` or `-BaselinePath compute-direct -CandidatePath compute-indirect` alongside `-Baseline` and a fresh `-Output`. The script runs the A/A control on the baseline path. Keep graphics flags out of `-BenchmarkArgs`. Check the requested and active paths, support, member count, calls, dispatches and reuse in each parsed report.

For two builds of the same renderer, use `-Baseline`, `-Candidate`, `-Difference` and a shared `-RenderPath gpu-indirect` (or another explicit path). This holds the renderer fixed across both A/A and A/B.

Compare Medium indirect with High using `-BaselinePath compute-indirect -CandidatePath compact-indirect`. High uses `--graphics high` in standard builds. Check for `active=compute-indirect` on both sides and `compacted_members` equal to `members` on High. These count submitted character commands, including empty draws. Use [F7](../../../tools/voxel-visibility/README.md#live-visibility-diagnostics) outside timed runs for retained voxel counts. A bypass during measured frames or transitions invalidates a High run.

For an older probe binary, use `-RenderPath compact-indirect -LegacyCompact` in a two-build comparison. The script then passes `--graphics medium --submission indirect --compact-voxels` to both builds. Keep the original feature flags in that binary’s build description.

Compare CPU-built and GPU-built commands with `-BaselinePath compute-indirect -CandidatePath gpu-indirect`. The latter requires native indirect count support. Its call count records submitted API calls. Its member total is the CPU visibility reference, so use a separate GPU readback test when verifying exact counts.

For a single run, use `--graphics medium` for compute and add `--submission indirect` or `--submission gpu-indirect` for multi-draw. Auto uses vertex/direct. For legacy binaries only, include `experimental-compute-skinning` or `experimental-multi-draw` in build descriptions to require capability logs. Verify legacy submissions separately because the limits alone cannot prove which path drew.

Check dispatch during playback, centre reuse while paused, vertex fallback and direct versus indirect submissions. Distinguish native support from possible emulation. Exclude unexpected fallback during sampling. Keep GPU diagnostics, screenshots and verbose tracing outside timed runs. The runner clears `RUST_LOG` in its child processes. If the report format changes, run the [offline parser checks](../../../scripts/benchmark/Test-Report.ps1).

## Run a single benchmark

The CLI defaults to a visible window with `AutoNoVsync`. Add `--headless` for an image with no presentation. The aliases `bench` and `lab` accept the same options.

| Preset | Example using the release executable | Warmup per state | Samples per state | Grid cycles |
| --- | --- | ---: | ---: | ---: |
| Quick | `& $exe benchmark --headless` | 30 | 250 | 3 |
| Standard | `& $exe benchmark --preset standard` | 120 | 500 | 10 |

Append `--grid partial` to move to 30% of the full-grid camera distance. All characters still animate. Append `--skeleton overlay` to draw the green sticks.

For a single run, save both streams under a fresh `$out`. In PowerShell, inspect the native exit code immediately. Bevy writes normal diagnostics to stderr.

```powershell
New-Item -ItemType Directory -Path $out -ErrorAction Stop | Out-Null
& $exe benchmark --headless > "$out/stdout.log" 2> "$out/stderr.log"
if ($LASTEXITCODE) { throw "Benchmark failed. Inspect $out/stderr.log" }
Get-Content "$out/stdout.log"
```

Require `LAB BENCH target=image` for headless or `target=window` for the visible control. Check size, scale, MSAA and all five timing rows. Reject missing or incomplete summaries even if a window closed normally. Keep screenshots and image comparisons in a different run.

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

For comparisons, include the target, binary identities, evidence directory, pair count, median paired change in ms and percent, A/A noise and direction consistency. State which submission paths were verified and any outstanding limits. Report cache changes and paused writes when measured.

See the [benchmark implementation](../../../src/plugins/viewer/benchmark.rs) for measurement boundaries, the [runtime cache](../../../crates/bevy_voxel_anim/src/cache.rs) for payload accounting and the [README](../../../README.md#benchmark-lab-bench) for user commands.
