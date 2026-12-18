---
name: benchmark-lab-bench
description: Run and interpret animatrwr LAB BENCH benchmarks. Use for performance baselines, regression checks, culling comparisons, skeleton overlay cost and geometry cache investigations.
---

# Benchmark LAB BENCH

Use the automated release benchmark for reproducible measurements. Pressing `X` in the viewer opens the interactive grid and does not collect timed samples.

## Choose the workload

```mermaid
flowchart TD
    A{Formal results or more samples needed?} -->|Yes| B[Standard]
    A -->|No| C[Quick]
    B --> D{What are you measuring?}
    C --> D
    D -->|Baseline| E[Full grid]
    D -->|Culling| F[Compare full and partial grid]
    D -->|Skeleton cost| G[Compare sticks off and on at the same view]
```

Run from the repository root with Rust and a compatible package. The default workload is `game/vanilla` with its own animations. If discovery fails, append `--rwr-dir "C:/path/to/Running With Rifles"`. For Workshop or custom content, use the same [root options](../../../README.md#packages-and-workshop) for inventory, checks and timing.

For a different roster, verify the pairing before timing. This winter example uses only winter models and explicitly selects vanilla animations.

```powershell
cargo run --release -- packages list
cargo run --release -- packages check game/vanilla.winter --animations-from game/vanilla
cargo run --release -- benchmark --package game/vanilla.winter --animations-from game/vanilla
```

Review stderr for rejected models and investigate a nonzero check result before comparing timings. A compatible library must also contain an exact looping `running` clip for timed runs. Missing clips stop the benchmark. There is no embedded fallback or package switching during measurement.

| Preset | Command | Warmup per state | Samples per playback state | Grid cycles |
| --- | --- | ---: | ---: | ---: |
| Quick (routine default) | `cargo run --release -- benchmark` | 30 | 250 | 3 |
| Standard (formal or requested) | `cargo run --release -- benchmark --preset standard` | 120 | 500 | 10 |

The aliases `bench` and `lab` run the same benchmark. Append either or both options to either preset. Keep the other variables fixed.

- `--grid partial` moves the camera to 30% of its normal distance from the grid centre. The entire catalogue still animates, including culled characters.
- `--skeleton overlay` enables the G overlay. Sticks follow the evaluated pose through cross-fades and reuse transformed joints between connected lines.

For example, compare the two views sequentially for a formal culling investigation.

```powershell
cargo run --release -- benchmark --preset standard
cargo run --release -- benchmark --preset standard --grid partial
```

## Collect comparable runs

For a catalogue or cache change, first run `cargo test -p animatrwr --lib installed_catalog_and_grid -- --ignored --nocapture`. This checks grid transitions without opening a window. Set `RWR_DIR` for this test if needed. The timed CLI uses `--rwr-dir` instead.

1. Record the revision, local changes, GPU from the renderer log, driver, display settings and workload. Use the same machine, power settings and catalogue throughout.
2. Launch a fresh process per run. Keep the window visible, avoid input and let the benchmark exit on its own. Watch the HUD for stage progress.
3. Save the `LAB BENCH package=… animations=… origin=… models=… clip=…` line, `partial_grid`, `sticks`, `geometry_cache`, `voxel_bindings` and CSV rows. For older builds save `material_writes` when available. Confirm both keys, local or explicit origin, model count, `running` clip, 800×600 window, `AutoNoVsync`, preset and `first_grid` scene point count match the intended comparison.
4. Repeat baseline and candidate runs under matching conditions. If a run fails, is interrupted or lacks a complete summary, record the problem and exclude it from comparisons.

## Interpret the measurements

| Scenario | What one sample measures |
| --- | --- |
| `playing`, `paused` | Wall time between application updates, including render waits. Each state warms up separately. Paused holds time zero. |
| `first_entry_5_frames` | One cold entry including initial grid geometry creation. |
| `entry_5_frames`, `exit_5_frames` | Total time over five frames beginning with the toggle. Each measurement is followed by 30 settling frames. |

Compare median and nearest-rank P95 in milliseconds. Lower is faster. For both presets the transition P95 is the slowest observed transition in that direction. Keep cold entry separate. Frame intervals include renderer backpressure and cannot isolate GPU time or presentation latency.

- **Voxel bindings** identify the renderer. `voxel_bindings mode=custom material_assets=0` means voxel draws use custom bind groups. Inspect render-world `VoxelBindGroups::len()` and `created()` for resident groups and cumulative creations per device. Track appearance component changes and GPU uploads separately. Older builds report `material_writes` as Bevy asset modification events. Event counts do not measure GPU transfers.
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

Summarise run-to-run variation, paused writes and changes in cache counters. If the difference is within normal variation, report it as inconclusive. Use Standard for closer investigation and vary one factor at a time.

See the [benchmark implementation](../../../src/plugins/viewer/benchmark.rs) for measurement boundaries, the [runtime cache](../../../crates/bevy_voxel_anim/src/cache.rs) for payload accounting and the [README](../../../README.md#benchmark-lab-bench) for user commands.
