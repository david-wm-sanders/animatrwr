# Voxel visibility probe

Compare hardware billboards with a compute rasteriser before resolving 4× MSAA. Add `--redraw` to check the compacted draw through the hardware colour resolve. The probe blocks on GPU readback, so use [LAB BENCH](../../.agent/skills/benchmark-lab-bench/SKILL.md) for timings.

## Measure Plan 25 hardware coverage

The [workload test](../../src/plugins/viewer/tests/offscreen/colour/outlines/workload.rs) uses the 274-character vanilla roster and the Plan 33 cameras. It captures the unfiltered hardware draws at four samples per pixel. The compute visibility filter and indirect redraw are off. Keep the older 266-character comparison below separate.

Build with `cargo test --release --locked -p animatrwr --features visibility-probe --lib --no-run`. Use the printed test executable for `$exe`. Set `RWR_DIR` to the game installation and choose a fresh `$root`. Run one size at a time using the [supervisor](../../.agent/skills/benchmark-lab-bench/SKILL.md#register-a-new-workload). Check recovery before proceeding to 1080. Allow about 1 GB of disk space for the two sizes.

```powershell
$height = 600
$out = "$root/workload-$height"
$env:RWR_OUTLINE_HEIGHT = "$height"
$env:RWR_CAMERA_OUTPUT = "$out/frames"
python tools/gpu-benchmark/supervise.py --case "workload-$height" --backend vulkan `
    --peak-mib 4096 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output $out `
    -- $exe --ignored hardware_workload --nocapture --test-threads=1
```

After both runs, use `python tools/voxel-visibility/workload.py "$root/workload-600" "$root/workload-1080" --output "$root/results.csv"`. Compare the counters and hashes with [Plan 25](../../.agent/plans/archive/plan_00025_compute_rasterisation.md#stage-1--measure-visibility-and-define-the-workload). IDs include allocated slots. Check the draw table before comparing independent processes.

- `draws.csv` lists actors in draw order with slots, clip times and point counts. Each little-endian `points.bin` record has two u32 counts of covered samples before depth rejection and the f32 projected main width in pixels. Negative marks a point whose **whole outline** lies outside the viewport.
- `owners.bin` and `depth.bin` are four little-endian u32 words per pixel each, in row-major sample order. Depth uses float bits. For a nonzero ID subtract one, then decode the slot above bit 14, local point in bits 1–14 and layer in bit 0. Main-only replays still use the same ID encoding.
- The summary counts hidden points only when they touched a sample. Width percentiles include in-view points missing all sample positions. Overdraw divides all covered samples before depth rejection by occupied lanes. Changed lanes include transitions to and from background. Empty views have no draw to replay, so verify the cleared RGBA target instead.

## Reproduce Plan 18

Run from the workspace root with Python 3.10+ and an installed vanilla RWR catalogue. Set `RWR_DIR` to the installation root if automatic discovery fails. The historical reference used 266 models and 562,442 points. Current runs record the ordered catalogue and `running` key fingerprint in `fixture.tsv`. Compare manifests from the same build before comparing images. The Classic probe still requires `soldier_agent_female` with 2,009 points. It requires no scratch workspace, previous captures or third-party Python packages.

```powershell
cargo build --locked --features visibility-probe --example voxel_visibility
python tools/voxel-visibility/compare.py --output target/visibility/run-01
```

Choose a **fresh output directory** each time. Open `index.html` to inspect strict ownership by frame or use `comparison.csv`. The two runs used about 2.6 GB of local storage on the reference machine. Keep the entire output under `target/`. If you use a different Cargo target directory, pass `--exe <path>`.

Add `--check-reference` to require every per-frame counter to match the [original CSV](../../.agent/plans/ref/7c2/comparison.csv). The [original report](../../.agent/plans/ref/7c2/index.html) records the same experiment on an RTX 5070 Ti, Vulkan driver 617.42. A different GPU or driver may be internally consistent and still disagree on boundary samples. Inspect the local report and logs before changing any reference.

## How the check works

- The [example](main.rs) requests compute skinning with direct submission and explicitly inserts `VisibilityProbe` before `VoxelAnimPlugin`. Enabling the feature alone leaves other hosts unchanged.
- At 800 × 600 and 1920 × 1080, each run measures near and distant single views, full and partial grids, and a two-character overlap control. Each ordinary scene has two identical paused captures, twelve playback steps at 30 Hz and twelve 1.5° orbit steps. The four control frames check isolation, occlusion, equal-depth draw order and the foreground alone.
- The [diagnostic](../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/mod.rs) replays the hardware draws using the production vertex shader, recording coverage and the winning ID at each sample. The [compute shader](../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/project.wgsl) projects the existing posed centres independently. It resolves reverse-Z first and breaks ties by draw, layer and point. Reference bits classify differences without affecting which candidate wins.
- The runner checks paused repeats, both overlap controls, character identities, reference bitsets and saved sample IDs across two fresh runs. It fails on incomplete captures, diverging repeats or a requested baseline mismatch. Inspect the failing case's log under `first/` or `repeat/`.
- A passing repeat can contain differences between renderers. In the original 216 frames the compute mask lost 167 contributing voxels counted once per frame. See [7C.2 results](../../.agent/plans/archive/plan_00018_voxel_rendering.md#7c2ab-results--c6e1916) for the remaining limitations.

## Compare conservative masks

A second hardware draw needs every point that contributes **any** main or outline sample. The default probe checks a GPU-generated list and its commands. Add `--redraw` to submit them on a supported adapter.

- Open `mask-summary.csv` for all 24 settings or filter `masks.csv` by case and frame. Each count is one character-local point per frame, even when both layers contribute. Compare `retained` with `submitted` for potential draw reduction and `extra` with `reference` for excess work. Reject settings with any `missing` points.
- `margin` is in 1/256-pixel units. Zero uses strict triangle coverage. Positive values expand the possible footprint and shrink the interior allowed to hide other points. `ulps` allows a point to sit that many representable reverse-Z float steps behind the closest accepted occluder. Even at zero, tied points all survive. The strict comparison picks one winner in draw order.
- Each frame saves a `.masks` table and a `.candidates` file in entity then local point order. Each little-endian 32-bit word contains four groups of six bits, from low to high. Margins are 0, 1, 2 and 4. Depth allowances within each group are 0, 1, 2, 4, 8 and 16 ULPs.
- The runner checks the exact masks across runs, paused repeats and overlap controls. The probe checks that every strict winner survives and increasing either allowance never removes a point. The runner fails if no setting preserves every hardware winner across the entire suite. A passing mask only establishes point retention for those views.

## Verify compaction and draw arguments

The headless run also builds a separate bitset for **1/256 px and 4 ULPs**. Both layers mark the same point. After the visibility passes, [compact.wgsl](../../crates/bevy_animated_pointclouds/src/render/diagnostics/compact.wgsl) scans up to 128 words per batch and writes ordered local point indices and one indexed indirect command per character. The [job table](../../crates/bevy_animated_pointclouds/src/render/diagnostics/job.wgsl) uses draw order for commands and posed-centre offsets for remap ranges.

- The CPU checks every bit, live index and command field against the original candidate mask (bit 9). Empty draws have zero indices. Each `.draws` row includes the start of the reserved range and the verified survivor count.
- Open `compaction.csv` to compare retained points, empty commands, batch counts and scratch bytes by frame. Padding lanes have no input word. The remap column includes any gaps between ranges. The three byte columns cover the bitset, remap and commands only.
- The runner requires zero missing hardware winners at this setting. Repeated candidate words and matching CPU scans establish remap identity. Commands must agree in draw order after mapping character slots to entities.

Exercise partial words, multi-batch models, separate views and command reuse without an installed catalogue using the GPU test below.

```powershell
cargo test --locked -p bevy_voxel_anim --lib compact_points_and_commands -- --ignored
```

## Test the indirect redraw

After building the probe, run the full comparison with a fresh directory.

```powershell
python tools/voxel-visibility/compare.py --output target/visibility/redraw-01 --redraw
```

For a quick overlap check, append `--redraw` to a single scene command such as `voxel_visibility.exe controls small target/visibility/overlap-01`. Indirect execution and nonzero first-instance support are required. The log reports native or potentially emulated multi-draw support. An unavailable path fails the explicit request. Omit the flag to keep the original direct-only probe.

The [redraw pass](../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/redraw.rs) compares two additional private hardware renders. Both use the same compute-skinned centres. The control draws all points directly. The candidate reads the GPU-written remap and submits one fixed-count indexed multi-draw per contiguous binding run, including zero-index commands. The probe reads back diagnostics only after recording the comparison.

Inspect `redraw.csv` or a frame's `.redraw` file. The probe checks all four samples and the hardware-resolved `Rgba8UnormSrgb` images. It compares every pixel, including the background, before viewer post-processing or UI. Any difference fails the run.

| Counters | Meaning |
| --- | --- |
| `runs`, `occupied` | Indirect calls and non-background control samples |
| `owner_diff`, `depth_diff`, `color_diff` | Samples with different original owner IDs, depth bits or RGBA values |
| `pixels`, `pixel_diff` | Non-clear control pixels and unequal RGBA pixels after resolve |
| `outline_only` | Points that won samples only in the outline layer of the original hardware reference |

Each resolution adds two controls after `front`. Both characters leave the frustum for `empty`. The probe checks that there are no billboard draws and that both reused targets resolve to transparent black. Then `restored` brings back the foreground character. Its reference sample IDs and redraw counters must match `front`. These four extra frames bring `redraw.csv` to 220 rows. The original 216 rows in `comparison.csv` stay comparable with the recorded reference.

## Try High in the viewer

Both commands use a standard build. Keep the model, animation and camera matched. Press `X` to switch between the single character and the interactive LAB BENCH grid.

```powershell
cargo dev -- view soldier_cowboy_pink -a running --graphics medium --submission indirect
cargo dev -- view soldier_cowboy_pink -a running --graphics high
```

High selects indirect submission automatically. The CPU keeps the character order and command count. Compute tests the body footprint for Standard and writes the point remap and index counts. Only Classic also tests the outline footprint. Hardware still decides the visible surface. The HUD counts the original scene. F12 uses its own direct camera and does not reuse the live remap.

Look for `Voxel compaction active` and the selected backend in the console. High supports Vulkan and DX12 with standard 4× MSAA locations, one eligible indirect view with a single pipeline and a full, unjittered perspective viewport. It accepts up to 512 character commands within device buffer and dispatch limits. The depth plane alone uses 16 bytes per pixel. Unsupported views or pending pipelines use ordinary rendering in the viewer and log the reason. At extreme zoom or near the clipping plane the GPU can retain extra points and leave clipping to hardware.

On Windows, Vulkan wins a tie between equally ranked adapters. To repeat the comparison on DX12, set `$env:WGPU_BACKEND = 'dx12'` for both commands and restore the previous setting afterwards. Compare each backend against its own Medium indirect reference. Avoid the separate experimental `gpu-indirect` path on DX12 while the [missing characters](../../.agent/plans/archive/plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity) are under investigation.

High skips visibility traversal for individual layers wider or taller than 16 px. The point is retained for hardware drawing. The separate `--redraw` audit keeps the original 127 px safety limit so its point list remains comparable with the independent coverage calculation.

Verify the live path headlessly with `cargo test --locked --test voxel_submission high_matches -- --ignored --test-threads=1`. This compares High with Medium indirect while paused and playing through two grid visits, viewport changes, close-ups across the cutoff and a temporary switch to 1× sampling. The playback test synchronises both runs eight updates before each capture. Run `cargo test --locked --test voxel_submission playing_partial_grid -- --ignored --test-threads=1` to check that F7 readings keep updating as the visible character count changes.

### Live visibility diagnostics

In interactive High, press **F7** to cycle the preview. The shortcut also appears in F1 help. It works in both views. The normal FPS line keeps the scene total, including off-screen characters.

| F7 | Live camera | What to look for |
| --- | --- | --- |
| 1 | Normal colours | Retained / submitted on the second line. Watch the denominator change as characters leave the frustum. |
| 2 | Retained point colours | Each original local point index selects a repeating palette colour, with a darker outline. Colours stay attached to points when their compacted positions change. |
| 3 | Camera depth | Near is bright and far is dark. This is logarithmic view depth including outline bias. The hardware still decides which samples appear. |
| 4 | Off | Restore normal colours and stop readback. |

The [sampler](../../crates/bevy_animated_pointclouds/src/render/diagnostics/live.rs) copies just the live indirect commands at most four times per second. For each member it compares the original index count with the GPU count from that frame. Six indices make one point. Classic shares that point across both instances. A zero-index command contributes only to the submitted total. The 16 px limit can retain the entire model. Use the offline ownership probe to find exact winners and overdraw.

Sampling is asynchronous. A pending copy prevents another request. Both numbers come from one sampled frame and stay visible while animated characters cross the edges of the view. Switching scenes, resizing or stopping at a new camera position can briefly show a waiting message. A bypass means ordinary indirect drawing without compaction, for example on an unsupported MSAA pattern. Fallback or a failed readback leaves counts unavailable. F12 and Photographrwr use ordinary colours.

## Check Standard visibility

The [Standard control](../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/visibility.rs) draws the same opaque members with and without the point remap. It checks all four owner, depth and colour samples before filtering and the resulting RGBA image. Use the [supervisor](../../.agent/skills/benchmark-lab-bench/SKILL.md) with the renderer library test executable and `--ignored --exact --nocapture --test-threads=1 render::surface::tests::proximity::visibility::standard_visibility`. Use case `candidate` for strict equality. The sibling test `visibility_layers` exercises resized Standard and Classic views with live counts. The historical `baseline` exception exists only at `20c4c2e`.

The Medium versus High viewer comparisons explicitly use Classic on both sides. The playing partial-grid diagnostic still uses Standard on High. Keep the two-layer redraw separate from the Standard control.

## Sweep camera distance

Use the [headless sweep](sweep/sweep.py) for the [Plan 34](../../.agent/plans/plan_00034_voxel_visibility_optimisation.md) close-up investigation. Run from the workspace root on a quiet Vulkan desktop with timestamp queries inside passes and native multi-draw indirect. Use the same installed vanilla roster as the probe.

```powershell
cargo build --release --locked --features visibility-probe --example visibility_sweep
if ($LASTEXITCODE) { throw 'Sweep build failed' }
$out = "target/voxel-visibility/$(git rev-parse --short HEAD)/$(Get-Date -Format yyyyMMdd-HHmmss)"
python tools/voxel-visibility/sweep/sweep.py --output $out
```

Open `index.html` locally. Choose a resolution, toggle individual paths, then hover the graph or use the slider. The grid table switches between the two LAB BENCH cameras. The report is self-contained. Keep `manifest.json`, the process logs and raw CSVs to reproduce the analysis with `--report-only --output $out`. Use `--exe` for a custom Cargo target directory. For a short validation add `--distances 102 48 14 --samples 12 --repeats 1`.

- The [Rust example](sweep/main.rs) pauses the vanilla pink cowboy 0.35 s into `running`. At 800 × 600 and 1920 × 1080 it approaches `(0, 29, 0)` from positive Z, then enters the full and partial grids. The same pose and camera stops apply to Medium indirect and High at 127, 64 and 16 px. High waits for Standard before advancing. Each process warms up for 80 frames at the start and grid entry, then 16 frames after each other move.
- The example writes the ordered fixture beside each CSV with a `.tsv` extension. Keep both files. `--playing` on the Rust example advances the grids at 60 Hz from a fresh 0.35 s seek per grid. Use `frames` and `gpu` separately. Keep counts paused. High adds `standard_draw`, `standard_filter` and `standard_present` to the GPU sum. The opaque pass alone misses all three.
- A full sweep starts 54 processes. Each resolution gets three timing repetitions in alternating path order, separately for frame intervals and GPU timestamps. Each stop holds 24 measured frames. The example waits for the GPU after each frame to avoid queuing work across stops. Use these timings to locate expensive camera positions. Confirm playback results with [LAB BENCH](../../.agent/skills/benchmark-lab-bench/SKILL.md).
- The third mode runs once per High cutoff and resolution. It counts the first retention of each point, on-screen layers skipped by size, offscreen bounds, depth bounding pixels and sample visits, and mask exits. It counts sample-loop iterations before coverage rejection. These extra atomic writes and readbacks are absent in timing runs. Near-plane exceptions can still retain points. Use the ownership probe for true winners.
- `runs.csv` holds per-run estimates. `summary.csv` takes their median at each stop. Times are in µs. `stages` sums the measured GPU stages per frame before taking the median. `low` and `high` bound the frame medians across repetitions. The sweep rejects fallback, missing camera stops, incomplete diagnostics, inconsistent counts and counter overflow. Reported widths are estimates at the target depth.

To isolate readback overhead, run the release example separately with and without `--live` and fresh filenames. This does not measure HUD layout or text formatting. The live columns repeat the most recent completed sample until the next one arrives. Allow at least 250 ms per stop.

```powershell
& ./target/release/examples/visibility_sweep.exe --mode frames --cutoff 16 --distances 102,14 --samples 500 --live "$out/live.csv"
```

## Benchmark the compacted draw

Use `benchmark --graphics high` in a standard build with the vanilla catalogue, one LAB BENCH camera and 4× MSAA on Vulkan or DX12. Keep the backend fixed across runs. For comparisons with older probe binaries, add `-LegacyCompact` to the script to request `--graphics medium --submission indirect --compact-voxels` on both builds. Both spellings require actual compacted submissions.

```powershell
cargo build --release --locked --bin animatrwr
if ($LASTEXITCODE) { throw 'Build failed' }
.\scripts\Compare-LabBench.ps1 -Baseline .\target\release\animatrwr.exe `
    -BaselinePath compute-indirect -CandidatePath compact-indirect `
    -Output target/visibility/bench-01
```

The control uploads full-model indirect arguments. The [candidate](../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) keeps the same skinning, character order and binding runs. It examines one footprint per point for Standard and both for Classic. For each frame it clears a reverse-Z depth plane and a point bitset, projects billboards twice using only 1/256 px and 4 ULPs, then writes the remap and indirect commands on the GPU. Bevy submits that work before the ordinary opaque draw. The experiment recomputes visibility even while paused.

Neither benchmark registers the comparison probe, copies images or point counts to the CPU, or waits for readback. Both report `active=compute-indirect`. Only the candidate reports `compacted_members`, the number of character commands submitted with remapped indices during measured playback and pause. This must equal `members`, including zero-index commands. It is not a surviving voxel count. The runner checks this and labels that route `compact-indirect`.

Use the audited `--redraw` matrix separately. It regenerates the selected point bitset with the benchmark shader and compares the remap to the independent 24-setting audit. For a second check through the actual opaque phase, run the following GPU test outside the benchmark.

```powershell
cargo test --locked --test voxel_submission compacted_grid -- --ignored --test-threads=1
```

## Inspect one scene

```powershell
./target/debug/examples/voxel_visibility.exe full small target/visibility/full-small
```

Use an existing parent directory and a new leaf. Choose `near`, `far`, `full`, `partial` or `controls`, followed by `small` or `large`. On Linux omit `.exe`. Each frame has counters, draw metadata and hardware winner bitsets. Paused and control frames also save the raw coverage and both sets of unresolved sample IDs. The files use little-endian 32-bit words. ID zero is background. Subtract one to recover character slot (bits 15 and above), local point (bits 1–14) and layer (bit 0). Slots can move between processes.

The diagnostic targets one perspective view with standard 4× sample locations verified on Vulkan and DX12, a multisampled `R32Uint` render target, fragment storage atomics and eight compute storage bindings. It checks the fixed limits of 512 slots, 16,384 voxels per character and a bounded coverage tile per layer. Other sample patterns and near-plane intersections need separate investigation.
