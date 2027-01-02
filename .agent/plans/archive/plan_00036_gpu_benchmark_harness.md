# animatrwr — Common GPU benchmark harness

> **Historical commands.** Use revision `62f9a5c` for `dense_4k_gpu_pilot` and `sparse_surface_cost`. See [Plan 42’s filter inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Use `2123fd6` for the original camera colour experiment retired in [4C.1](../ref/plan_00042_renderer_inventory.md#stage-4c1-review).

**Status** — Complete · Checkpoint C signed off · Archived 21 December 2026

A rendering experiment should describe its scene, variants and measurements once. The harness should bound GPU work, watch memory independently and reject incomplete runs. A benchmark that stalls must leave enough evidence to explain where it stopped.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Bound frame submission](#stage-1--bound-frame-submission) | [CPU checks passed](#stage-1-results) |
| 2 | [Supervise memory and progress](#stage-2--supervise-memory-and-progress) | [Checkpoint A approved](#stage-2-results) |
| 3 | [Qualify the first workload](#stage-3--qualify-the-first-workload) | [Checkpoint B approved](#synchronised-4k-pilot) |
| 4 | [Extend to other benchmarks](#stage-4--extend-to-other-benchmarks) | [Checkpoint C approved](#review-log) |
| 4A | [Audit GPU workloads](#4a--audit-gpu-workloads) | [Complete](#4a-results--a84a5bc) |
| 4B | [Share Rust benchmark support](#4b--share-rust-benchmark-support) | [CPU checks passed](#4b-results--a84a5bc) |
| 4C | [Supervise and resume comparisons](#4c--supervise-and-resume-comparisons) | [CPU checks passed](#4c-results--896412e) |
| 4D | [Calibrate bounded LAB BENCH throughput](#4d--calibrate-bounded-lab-bench-throughput) | [Quick controls complete](#4d-windowed-aa-calibration) · Pacing approved |
| 4E | [Document the workflow](#4e--document-the-workflow) | Complete · Examples checked offline |
| 4F | [Verify recovery and reporting](#4f--verify-recovery-and-reporting) | [Recovery drill passed](#4f-recovery-drill--503ceb5) |

## Build on the headless benchmark work

[Plan 14](plan_00014_headless_benchmarking.md) established windowless startup, [timing calibration](plan_00014_headless_benchmarking.md#checkpoint-c-decision) and paired comparisons. Keep [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) for A/A noise, alternating A/B order and reporting. Its fresh processes isolate trials, but one process can still submit frames faster than the GPU completes them.

The [3D.2 incident](plan_00035_surface_storage.md#3d2-timing-interruption) exposed two independent risks. A loop can run ahead of the GPU, and a single frame can allocate large temporary buffers repeatedly. This plan owns pacing and supervision. Plan 35 owns atlas scratch lifetime and rendering correctness.

| Owner | Responsibility |
| --- | --- |
| Rust benchmark support | Advance a bounded number of frames, observe completion, attribute samples and drain before changing cases |
| External supervisor | Preflight the selected adapter, sample memory, enforce deadlines, stop the owned run and preserve evidence even if Rust blocks |
| Workload | Declare a case, estimate its resource needs, check readiness and render path, supply metrics and validate output |
| Comparison runner | Match settings and builds, alternate trials, reject incomplete pairs and report variation |

Start with private test support beside the [surface fixtures](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs). Keep process policy outside the rendering plugin. Revisit a shared development crate when a second Rust consumer needs the same code.

## Stage 1 — Bound frame submission

- [x] Inventory every update and submission in the [sparse trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs). Include startup, readiness, resize, pool calibration, warm-up, sampling, readback, transitions and teardown. Identify the render submission associated with each update.
- [x] Extract the [camera trial’s completion wait](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/camera_colour.rs) into one driver. Start with one outstanding frame. Wait for its submitted work with a finite deadline before advancing. Confirm the render world has submitted the intended frame before waiting. Drain before replacing resources or switching cases.
- [x] Count attempted updates, submitted and completed frames, fresh complete timestamp sets, stale or missing sets and timeouts separately. Attribute delayed reports to their source case and frame. Bound retries and drain time. Reject incomplete samples and failed render-path assertions.
- [x] Test simulated slow completion, stale reports, missing spans, resize and timeout without a GPU. Prove the outstanding limit and that a failure prevents subsequent cases from starting.

**Timing contract.** Label a wall interval including the wait as serial frame latency. Collect GPU spans in separate profiling runs. Keep setup, readback and reporting outside timed intervals. Rebaseline both variants with identical pacing. Historic unpaced timings and LAB BENCH throughput answer different questions.

### Submission inventory · `6922699`

The [headless fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests.rs) builds Bevy 0.20.1 without pipelined rendering. Startup finishes plugins before the first update. Each update runs the render sub-app synchronously. Bevy submits the graph, runs its finish systems, then submits screenshot and readback commands. Wait after both submissions. GPU diagnostics arrive later through the next render recorder cycle and main-world `PreUpdate`.

| Phase | Original path and risk |
| --- | --- |
| Readiness | `scene`, partial-grid repositioning, `ready` and atlas routing use `update_until` with up to 300 updates per call. A sleep cannot guarantee completion. |
| Resize and calibration | Ten updates per target change, then one pilot update per tile size before reading the reservation counter. |
| Timing | Per variant, 60 warm-up updates followed by 120 host samples and 16 allocator probes, or up to 480 profiling attempts for 120 complete sets. Only these loops used the camera wait. |
| Correctness and readbacks | Screenshots advance via `update_until`. The overflow test advances once. Separate staging copies for counters, winners, slots and overlays submit directly and wait for mapping. |
| Transitions and exit | Replacing the fixed fixture, changing target, advancing to the next scene and dropping the app rely on the previous update and any staging copies having finished. |

### Stage 1 results

Based on `6922699`. The [driver](../../../tools/gpu-benchmark/src/lib.rs) runs only in the surface review fixtures. Extraction records the main frame number. After graph submission it checks for unsubmitted encoders and verifies that a configured trial pass recorded exactly once for that frame. After rendering and cleanup, a native device wait covers the latest submission, including screenshot copies. Timeout aborts the test before another case can start. Frame waits and separate sparse staging readbacks each have a 10 s limit.

The [collector](../../../tools/gpu-benchmark/src/timestamps.rs) tags profiling frames with `record_u32`. Only the case’s 120 source frames are eligible. Up to eight additional updates allow delayed reports to arrive. Reject duplicates, warm-up frames, mismatched timestamps, incomplete gathers and non-finite spans. An incomplete case lists missing frame IDs and fails. Counters report attempted, submitted and completed updates, timeouts, fresh sets, stale sets and missing observations. The `serial_frame_ms` interval includes the wait. Rebaseline the sparse, camera-colour and earlier D.6 timing fixtures that share this setup.

**CPU verification.** Eight new tests cover simulated slow completion, two target changes through Bevy extraction and render schedules, attempts to overtake an outstanding frame, missed submission, timeout stopping the next case, delayed reports, mixed spans and incomplete drain. The simulated app initially replaced the graph after installing its hooks. Registering the base graph first, as Bevy does, corrected the fixture.

- `cargo test --locked -p bevy_voxel_anim --lib --quiet` passed 88 tests with 60 ignored.
- `cargo fmt --all --check`, `cargo check --locked -p bevy_voxel_anim --all-targets` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` passed.

**Limits.** No GPU workload ran. Real submission, diagnostic delivery, memory recovery and timing remain unverified. An in-process wait cannot protect against a blocked driver call or a single oversized allocation. Complete Stage 2 and [scratch reuse](plan_00035_surface_storage.md#3d2-restart-checklist) before Checkpoint A.

## Stage 2 — Supervise memory and progress

- [x] Launch one owned process tree at a time. Identify the actual rendering adapter and match it to the monitor. Start with NVIDIA telemetry on the development machine. Record device identity, backend, dedicated capacity, idle use, driver and sampling cadence. Distinguish whole-adapter use, process figures where available and requested buffer bytes.
- [x] Preflight the next case against free memory, estimated peak including resize overlap and a configurable reserve. Refuse large runs if the adapter is ambiguous, telemetry is stale or missing, or headroom is inadequate.
- [x] Propose initial guardrails for review. Sample every 250 ms, warn at 75% of dedicated capacity and stop at 85% or less than 2 GiB free, whichever comes first. Check arithmetic on smaller adapters. These are provisional limits. Polling can miss short spikes, so keep the submission bound and allocation checks in force.
- [x] Monitor independently of the Rust frame loop. Stop on a memory breach, lost telemetry, stalled progress or elapsed deadline. Request clean shutdown, then terminate only the owned process tree after a short grace period. Cancel remaining pairs, preserve partial logs, return failure and verify memory recovery. Never restart automatically. Record utilisation separately. A busy GPU alone is expected under load.
- [x] Save the revision, executable, arguments, case, pacing, adapter, budgets, timestamped readings, sampled peak, last completed frame and stop reason under `target/`. Exercise the supervisor with fake telemetry and disposable child processes, including a hung child and an unrelated process that must survive.

**Checkpoint A** — Review the CPU-only tests, proposed thresholds and [Plan 35 scratch reuse](plan_00035_surface_storage.md#3d2-restart-checklist). Agree the smallest supervised GPU smoke test before running it.

### Stage 2 results

Based on `fc4e057`. The [Python supervisor](../../../tools/gpu-benchmark/supervise.py) runs one instrumented executable per invocation. Its checkout lock covers preflight through recovery. The [process wrapper](../../../tools/gpu-benchmark/process_tree.py) waits for Windows Job Object membership before launching the workload. Closing the job terminates remaining descendants. The POSIX fallback uses a new process group and has not been exercised here.

The [Rust handshake](../../../tools/gpu-benchmark/src/supervision.rs) requests admission after device creation and before the first frame, each target change and each sparse timing variant. The sparse timing test requires supervision. [NVIDIA telemetry](../../../tools/gpu-benchmark/telemetry.py) matches the selected UUID to Bevy’s backend, vendor, device and available PCI location. A missing bus requires a unique matching model. With DX12 reject identical boards even with a bus because wgpu-hal 30.0.2 looks up a location by vendor and device ID. The UUID selects the monitor. It cannot force Bevy onto that GPU.

| Approved policy | Initial setting |
| --- | --- |
| Admission | Add the declared incremental peak and extra resize overlap to current use. Enforce both limits before launch and again at each request. |
| Dedicated memory | Warn at 75%, stop at 85% or below 2 GiB free, whichever occurs first. An idle 4 GiB adapter with 1 GiB used can admit at most 1 GiB extra under this reserve. |
| Monitoring | Aim for 250 ms intervals. Reject stale or missing readings. A one-second query timeout bounds a blocked telemetry command. GPU utilisation alone never triggers shutdown. |
| Progress | Fail after 15 s without progress or 180 s total by default. Give the child 2 s to honour the stop file before terminating the owned tree. |
| Recovery | Allow 10 s to return within 256 MiB of initial use. A failed check or lost telemetry invalidates the run. Never retry automatically. |

Use `python -B tools/gpu-benchmark/supervise.py --help` for arguments. Choose a fresh directory under `target/`. Keep `result.json`, `telemetry.jsonl`, `events.tsv`, stdout and stderr together. The report records the last observed frame, with periodic progress and explicit timing boundaries. Memory readings cover the whole board, including other applications. Estimated workload bytes and logged scratch allocations are separate. The sampled peak can miss short spikes. Budget estimates remain caller-supplied. A failed invocation returns nonzero. Series orchestration stays in Stage 4.

**Verification on Windows.** `python -B -m unittest discover -s tools/gpu-benchmark` passed all 17 [CPU tests](../../../tools/gpu-benchmark/test_supervise.py). Synthetic data exercised ambiguous adapters, stale telemetry, thresholds, a second admission refusal, stalls, deadline, recovery and CLI output. A hung descendant stopped while an unrelated child survived. The plugin suite passed 89 tests with 60 ignored. Workspace formatting, plugin all-target checks and strict plugin Clippy passed. No hardware query, GPU trial or real VRAM measurement took place.

**Approved first pilot.** Add Stage 3 single-case controls first. Start on Vulkan with the single paused cowboy, 256 × 256, 4× MSAA, dense storage, three warm-up frames and eight serial latency samples. Review the trace and recovery before an 8 × 8 sparse counterpart. No full matrix or 4K run is authorised at this checkpoint.

## Stage 3 — Qualify the first workload

- [x] Expose single-case selection and a short sample count. Reject missing or invalid settings before creating a device.
- [x] Run the approved dense pilot. Record completion, memory and recovery.
- [x] Review the dense trace together before the 8 × 8 sparse counterpart.
- [x] Run the matched 256 × 256 Vulkan sparse pilot. Check tile occupancy, allocation stability, completion and memory recovery.
- [x] Exercise an intentionally low stop threshold safely, inspect the report and confirm no orphan process remains.
- [x] Isolate one supervised parity fixture per invocation. Check unfiltered dense results against both compacted storage paths.
- [x] Verify small Vulkan cases, including a resized two-page overlap and both tile sizes on the full grid.
- [x] Repeat the same small cases on DX12. Keep per-backend references separate.
- [x] Check 1080p image parity and recovery on Vulkan.
- [x] Repeat the 1080p image checks on DX12 with independent hashes.
- [x] Verify bounded serial and GPU sampling, stable allocations after warm-up and recovery on both backends. Include full-grid dense, 8 × 8 and 4 × 4 cases.
- [x] Estimate 4K headroom from the guarded 1080p runs.
- [x] Review the estimate together and approve one short, supervised Vulkan 4K dense full-grid profiling case.
- [x] Run the isolated dense Vulkan 4K pilot and check completion, scratch allocation, timestamp sets and recovery.
- [x] Review the gap in periodic telemetry, add synchronised readings and repeat the single guarded Vulkan 4K case.
- [x] Review the synchronised trace together and agree the limits for paired timings. Any failed guard or unexplained sustained growth pauses progression.

### Single-case qualification

The supervisor passes its recorded `--case` string to the child as `RWR_GPU_CASE`. The [surface trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) reads `scene,width,height,storage,warmup,samples`. Use `single`, `partial` or `full`, up to 1920 × 1080, `dense` or tile side `8` (`4` for full grid only), 1–60 warm-ups and 1–120 samples. The old `RWR_SPARSE_ROUND` loop is retired. Rotate variants across supervised processes when paired runs resume. Only sparse cases calibrate a tile pool. Allocator readings bracket sampling without extra probe frames.

Based on `fc4e057` with Stage 2 and 3 edits. Workspace formatting, strict all-target plugin Clippy, 91 plugin tests (60 ignored) and 17 CPU supervisor tests passed, including command-line case propagation and rejection of malformed cases and 4K requests.

### Vulkan dense pilot

20 December 2026 · RTX 5070 Ti, driver 617.42. One paused vanilla pink cowboy, `running` at zero, 4× MSAA and a linear camera. All three admissions passed. The release test exited successfully and the first recovery reading passed.

| Observation | Result |
| --- | --- |
| Serial updates | 8 startup + 10 target replacement + 3 warm-up + 8 measured. All 29 attempted, submitted and completed, zero timeouts. |
| Whole-board VRAM | 1,745 MiB idle, 1,966 MiB sampled peak (+221 MiB), 1,744 MiB after exit. Minimum sampled free memory 14,030 MiB. |
| Allocations | One page, one 1,048,820-byte visibility allocation and 7,732 compaction bytes per frame. The allocator reported 61,297,584 bytes both before and after sampling. |
| Serial latency | Median 1.148 ms, P95 1.457 ms. Eight frames verify the measurement path only. The 250 ms monitor can miss peaks inside this short interval. |

**Reproduction.** Build with `cargo test --locked --release -p bevy_voxel_anim --lib --no-run`. Set `$exe` to that test executable, `RWR_DIR` to the game, `RWR_CAMERA_HDR=1` and leave `RWR_SURFACE_GPU` unset. The original logs are in `target/gpu-benchmark/dense-cowboy-256/`. Use a fresh output directory for any approved repeat.

```powershell
python -B tools/gpu-benchmark/supervise.py --case 'single,256,256,dense,3,8' --backend vulkan `
    --peak-mib 2048 --resize-mib 128 --output target/gpu-benchmark/dense-cowboy-256 -- `
    $exe 'render::surface::tests::overlap::visible::review::sparse_trial::sparse_surface_cost' `
    --exact --ignored --test-threads=1 --nocapture
```

### Vulkan sparse pilot

20 December 2026 · `ae46ede`. Reused the [dense pilot](#vulkan-dense-pilot) release executable and settings, changing only `--case 'single,256,256,8,3,8'` and `--output target/gpu-benchmark/sparse-cowboy-256`. All three admissions passed. All 30 updates completed with no timeouts. The extra update calibrated the pool before warm-up. The two scratch records correspond to calibration and the measured fixture.

| Observation | Result |
| --- | --- |
| Occupied tiles | 138 of 152 slots at both boundaries. The 8 × 8 pool used 622,592 bytes plus a 1,104-byte directory. |
| Winner storage | 623,696 bytes versus 926,400 dense, saving 295.6 KiB (32.7%) for this pose. The allocator held at 60,994,880 bytes, exactly 302,704 bytes below dense. |
| Whole-board VRAM | 6,272 MiB before launch, 6,494 MiB sampled peak (+222 MiB), 6,273 MiB at first recovery. Minimum sampled free memory 9,502 MiB. The higher starting use predates this process. |
| Serial latency | Median 1.094 ms, P95 1.523 ms over eight samples. Different background usage and short runs preclude a speed comparison. |

The two pilots verify pacing and recovery on one small Vulkan case. Image parity after scratch reuse and larger workloads remain open.

### Controlled stop on Vulkan

20 December 2026 · `ae46ede` plus supervisor edits. Reused the [dense pilot](#vulkan-dense-pilot) command with `--test-stop-growth-mib 32` and `--output target/gpu-benchmark/stop-cowboy-256`. The extra threshold checks whole-board growth above the initial reading once the child reports a completed frame. All ordinary admission, live and recovery limits remain active. This mode always rejects the run as timing evidence, even if the child finishes before the threshold triggers.

- Startup passed. At the first reported frame, the supervisor measured 6,531 MiB against 6,312 MiB initially (+219 MiB). The test threshold is a sampled trigger, not an allocation cap.
- The supervisor wrote `STOP` and withheld the resize grant. The Rust test acknowledged shutdown via its guard assertion and exited 101. The supervisor returned 1 with the expected test reason. No timed samples were collected.
- The first recovery reading was 6,309 MiB. The wrapper PID and test executable were both absent afterwards. No forced termination or retry was needed.
- All 20 CPU tests passed with `python -B -m unittest discover -s tools/gpu-benchmark`, including preflight refusal, a controlled stop after progress and a missed trigger.

### Small-case image parity

Based on `b197176`. The [parity fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) accepts one supervised `scene,width,height,tile` request. It replaces the previous automatic 1080p and 4K loop. The CPU tests reject a missing case, invalid scene, extra timing fields, a zero dimension and 4K. All 92 plugin tests passed (60 ignored), along with workspace formatting and strict plugin Clippy.

Use the [dense pilot command](#vulkan-dense-pilot) with the exact test ending in `::sparse_trial::sparse_surfaces_match_hardware`, one fresh output directory per case and the chosen backend. The linear camera, 4× MSAA, paused pose and 16 px cutoff stay fixed. Keep profiling disabled. Check the unfiltered dense reference first. This bypasses the shared visibility scratch, so matching errors in the two compacted paths cannot hide stale masks. Compare occupied winners and empty depths before sorting, then packed overlay bits and resolved RGBA bytes. Reconstruct sparse slots by draw, pixel and sample lane.

**Results · 20 December 2026.** RTX 5070 Ti, driver 617.42, same release binary on Vulkan and DX12. All five cases passed on each backend. Each backend checked 1,949,568 sample lanes per storage path, including empty depths. All 40 file comparisons matched their own backend's unfiltered reference exactly (two files × two layouts × five cases × two backends).

| `--case` | Draws / pages | Occupied / reserved tiles | Dense winners | Sparse pool + directory | Change |
| --- | ---: | ---: | ---: | ---: | ---: |
| `single,256,256,8` | 1 / 1 | 138 / 152 | 0.88 MiB | 0.59 MiB | −32.7% |
| `overlap,513,387,8` | 2 / 2 | 538 / 592 | 3.71 MiB | 2.32 MiB | −37.6% |
| `partial,512,512,8` | 42 / 1 | 1,518 / 1,670 | 9.12 MiB | 6.53 MiB | −28.4% |
| `full,512,512,8` | 266 / 2 | 2,197 / 2,417 | 8.02 MiB | 9.46 MiB | +17.9% |
| `full,512,512,4` | 266 / 2 | 5,547 / 6,102 | 8.02 MiB | 6.00 MiB | −25.2% |

**Why 8 × 8 grows on the full grid.** Dense storage covers 131,351 pixel positions summed across the 266 clipped character rectangles. Each occupied tile reserves all 64 positions for one character, even at its edges. The 2,197 occupied tiles already cover 140,608 positions (+7.0%). At four samples of 16 bytes each per pixel, each tile costs 4 KiB. The 220 spare tiles add 880 KiB and the directory adds 14,800 bytes. Together these explain the 17.9% increase in winner storage. The [earlier 1080p and 4K cases](plan_00035_surface_storage.md#3d2-correctness-and-storage) had larger projected characters and saved space with both tile sizes.

Both backends completed 143/143 updates each with zero timeouts. All ten processes passed all three admissions and the first recovery reading. Maximum sampled board growth above each run's initial usage was 227 MiB on Vulkan and 464 MiB on DX12. The largest positive post-exit difference was 26 MiB. These are correctness runs with readbacks. They establish neither throughput nor a safe 4K budget.

**Backend difference.** Resolved and packed alpha matched across backends. Resolved RGB was identical for the single view. The overlap (194 pixels) and each full grid (422 pixels) differed by at most one channel level. Of 249 differing partial-grid pixels, only (336, 322) exceeded one level. Vulkan produced RGB (122, 124, 117), DX12 (111, 111, 111). The first packed sample at that pixel was coloured on Vulkan and opaque black on DX12 before resolve. The discrepancy already exists in the unfiltered controls. Keep separate references and track this sample independently of scratch reuse.

**Evidence.** Logs and captures under `target/gpu-benchmark/parity-small-b197176/<backend>/<case>/` use hyphens in place of commas. The [capture skill](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) recorded the `reference/` files and compared `dense/` and `sparse/`. Settings, hashes and comparison reports are under `experiments/gpu-benchmark/parity-small-b197176/<backend>/<case>/`. The release executable hash is in the settings. Installed XML inputs were shared locally and were not independently hashed.

### 1080p qualification

Based on `89aa7fa` with the same local fixture and release executable as the small parity checks. Keep the 2 GiB reserve and 75% warning / 85% stop policy. Allow 3 GiB of incremental peak plus 256 MiB for target replacement at admission. Use fresh processes and check recovery before each next case. Factorio was running during qualification. These checks assess correctness and sample collection only.

**Image parity · 20 December 2026.** Repeated all five [small cases](#small-case-image-parity) at 1920 × 1080, including the two-page overlap. Each backend passed 143/143 updates with zero timeouts and checked 11,855,716 sample lanes per layout. All 40 overlay and image hash comparisons matched their respective unfiltered controls. Across Vulkan and DX12 the packed and resolved alpha matched. Resolved RGB differed by at most one channel level, including the partial grid. The larger outlier at 512 × 512 did not recur at this resolution.

**Collection check.** Use the dense pilot command with `--peak-mib 3072 --resize-mib 256` and `--case 'full,1920,1080,dense,3,8'`. Substitute `8` or `4` for `dense`. Run each backend and layout once with `RWR_SURFACE_GPU` absent, then in separate processes with it set to `1`. All cases used 266 characters and two pages. Each backend completed 184/184 updates. All 48 serial intervals and 48 fresh GPU timestamp sets were collected. Each profiling run discarded two stale reports, drained two additional frames and missed zero sets. All 12 allocator reports were unchanged between the warm-up and final boundaries. Occupied slot counts stayed fixed.

| Full grid | Winner storage including directory | Change | Vulkan allocator · serial | DX12 allocator · serial |
| --- | ---: | ---: | ---: | ---: |
| Dense | 30.33 MiB | — | 390.97 MiB | 405.94 MiB |
| 8 × 8 | 26.99 MiB | −11.0% | 387.63 MiB | 399.06 MiB |
| 4 × 4 | 19.38 MiB | −36.1% | 380.01 MiB | 391.44 MiB |

**Recovery.** All 22 invocations passed on their first recovery reading. Peak sampled increases over each process's baseline reached 749 MiB on Vulkan and 817 MiB on DX12 during image checks, or 540 MiB and 696 MiB respectively during sampling. The largest positive post-exit difference was 208 MiB after DX12 partial-grid readback. A subsequent board reading was 6,279 MiB against 6,274 MiB before the first run. These are whole-board measurements with other applications running.

**Evidence.** See `target/gpu-benchmark/parity-1080-89aa7fa/`, per-backend hashes under `experiments/gpu-benchmark/parity-1080-89aa7fa/` and `target/gpu-benchmark/samples-1080-89aa7fa/{serial,gpu}/`. Same RTX 5070 Ti and driver 617.42 as the pilots. No historical captures were regenerated.

### 4K headroom review

**Estimate only.** Scaling the largest observed 1080p increase (817 MiB) by the pixel ratio of four gives 3,268 MiB extra, or approximately 9.32 GiB total at the 6,279 MiB snapshot. This includes readback overhead and scales fixed costs too. It cannot bound transient spikes, changes in tile occupancy or backend allocation granularity. The 4K packed overlay alone requires a 253.1 MiB binding. Keep the device-limit checks and one outstanding frame.

**Approved pilot.** One supervised Vulkan full-grid dense profiling case, 3840 × 2160, three warm-ups and eight samples. This targets the [original interruption](plan_00035_surface_storage.md#3d2-timing-interruption). Keep parity and ordinary timing selectors capped at 1080p. Use `--peak-mib 4096 --resize-mib 512` and recheck headroom at launch and each admission. Inspect fresh timestamp counts, scratch reuse, memory and recovery together before any additional 4K work.

Use the release test executable from the [dense pilot instructions](#vulkan-dense-pilot), with `RWR_DIR` set to the installation, `RWR_CAMERA_HDR=1` and `RWR_SURFACE_GPU=1`. The dedicated ignored test accepts only the following case and backend. The ordinary selector's negative tests now include the exact pilot label. Workspace formatting, strict all-target plugin Clippy and 92 plugin CPU tests passed (61 ignored).

```powershell
python -B tools/gpu-benchmark/supervise.py --case 'full,3840,2160,dense,3,8' --backend vulkan `
    --peak-mib 4096 --resize-mib 512 --output target/gpu-benchmark/pilot-4k-89aa7fa -- `
    $exe 'render::surface::tests::overlap::visible::review::sparse_trial::dense_4k_gpu_pilot' `
    --exact --ignored --test-threads=1 --nocapture
```

### Vulkan 4K pilot results

20 December 2026 · `89aa7fa` plus local fixture changes · RTX 5070 Ti, driver 617.42 · Factorio closed. The [dedicated pilot](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) ran once. All three admissions passed. The supervisor and child exited successfully. Logs are in `target/gpu-benchmark/pilot-4k-89aa7fa/`. Release executable SHA-256 `0A5130E2E0C0AD1E4BCA7D85614E2C5AA16E45905075CE5B6A714A746206564A`.

| Check | Evidence |
| --- | --- |
| Completion | 31 attempted, submitted and completed. Eight startup updates, ten target replacement updates, three warm-ups, eight profiled frames and two drain updates. Zero timeouts. |
| GPU timestamps | All eight requested sets arrived for frames 22–29. Two stale reports discarded, zero missing. Median sum of recorded spans 7.053 ms, P95 7.603 ms. The largest median spans were rectangle scan (3.395 ms) and first-page compaction (2.157 ms). Eight samples only qualify collection. |
| Allocation | 266 characters across two pages. One 126.63 MiB visibility allocation, 3.84 MiB of compaction data per frame and 112.14 MiB of dense winners. The device allocator reported exactly 1,418,605,264 bytes (1,352.89 MiB) at both sampling boundaries. |
| Recovery | Whole-board memory started at 2,035 MiB and returned to 2,035 MiB on the first recovery reading. No wrapper or test process remained. |

**Telemetry gap.** The highest sampled board reading was 2,771 MiB (+736 MiB) at 1.854 s, before admission of the full-grid fixture. By 2.098 s the log showed frame 31 and the board had returned to baseline. The 250 ms poll missed the live fixture. Allocator bytes measure a different quantity and cannot establish peak board usage. Keep the current budget and the full matrix on hold.

### Synchronised memory readings

- [x] Require fresh readings after warm-up and after draining while the timed fixture is held. Keep both waits outside measured intervals and retain the periodic watchdog.
- [x] Test successful acknowledgement, missing and invalid requests, memory pressure and telemetry loss with CPU fixtures.
- [x] Verify live readings in a small supervised Vulkan case before Checkpoint B. Leave further 4K work paused. Boundary readings establish live usage but can still miss transient peaks.

**Verification on top of `0a0ee9e`.** The timing fixture reports the completed frame and waits up to 10 s for the supervisor to acknowledge each reading. The supervisor checks the request, frame, order and live memory limits before releasing the fixture. Both readings appear in `result.json` under `boundaries`, with timestamps in `telemetry.jsonl`. Missing readings invalidate a timed run even if the child exits successfully.

The release `sparse_surface_cost` test ran twice on the RTX 5070 Ti with `RWR_CAMERA_HDR=1` and `supervise.py --case single,256,256,dense,3,8 --backend vulkan --peak-mib 2048 --resize-mib 128`. Each row used three warm-ups, eight samples and a fresh directory under `target/gpu-benchmark/`.

| Run | Completed frames at readings | Board usage before / after | Idle / recovered |
| --- | --- | --- | --- |
| GPU timestamps · `RWR_SURFACE_GPU=1` · `sync-gpu-0a0ee9e` | 21 / 31 | 2,170 / 2,170 MiB | 1,947 / 1,947 MiB |
| Serial latency · `RWR_SURFACE_GPU` unset · `sync-serial-0a0ee9e` | 21 / 29 | 2,169 / 2,169 MiB | 1,947 / 1,947 MiB |

Both runs acknowledged request 3 twice, had zero timeouts and returned to baseline on the first recovery poll. The GPU run collected all eight timestamp sets and discarded two stale reports during collection. Allocator totals stayed constant within each run. Neither run establishes the live 4K footprint. Review a repeat of the single guarded 4K pilot before releasing the matrix.

`python -B -m unittest discover -s tools/gpu-benchmark` passed 24 tests. The plugin library passed 92 tests with 61 ignored. Workspace formatting and strict all-target Clippy for `bevy_voxel_anim` passed.

### Synchronised 4K pilot

20 December 2026 · `0cbbe23` · RTX 5070 Ti, driver 617.42. Ran the [same Vulkan command](#4k-headroom-review) once with `--output target/gpu-benchmark/pilot-4k-0cbbe23`. The release executable SHA-256 was `BC78A94EC1D075BAE298A88FB173BB45C598FE322316B839164DA13DCF957F56`.

| Whole-board reading | Used | Change from idle |
| --- | ---: | ---: |
| Idle | 2,121 MiB | — |
| Before full-grid admission | 2,861 MiB | +740 MiB |
| Warm-up complete, frame 21 | 3,631 MiB | +1,510 MiB |
| GPU drained, frame 31 | 3,631 MiB | +1,510 MiB |
| First recovery poll | 2,126 MiB | +5 MiB |

Both acknowledgements for request 3 captured the fixture with 12,365 MiB free. The sampled increase was 770 MiB higher than the pre-admission reading on this run. The 250 ms watchdog stayed active. These readings can still miss shorter peaks. Recovery passed within the 256 MiB allowance and both processes exited.

All 31 updates completed without timeouts. All eight GPU timestamp sets arrived, with two stale reports discarded and zero missing. The sum of GPU spans had a median of 7.062 ms and p95 of 7.416 ms. This short run verifies collection only. The two-page scratch and dense winner sizes matched the [first pilot](#vulkan-4k-pilot-results). Allocator usage held at 1,418,605,264 bytes at both boundaries.

**Approved limits.** Resume serially paced comparisons up to 1920 × 1080 on the qualified Vulkan and DX12 paths. Retain the existing watchdog, [1080p memory limits](#1080p-qualification) and one outstanding frame. Keep 4K restricted to the isolated Vulkan dense pilot. Sparse 4K and DX12 4K remain unqualified.

**Checkpoint B** — Record the approved adapters, workload limits and pacing. Return to [Plan 35 · 3D.2](plan_00035_surface_storage.md#3d2-restart-checklist) for fresh paired timings. Broader migration can follow independently.

## Stage 4 — Extend to other benchmarks

Use [LAB BENCH](../../../src/plugins/viewer/benchmark.rs) as the second workload. Keep ordinary viewer playback, interactive LAB BENCH, F12 and Photographrwr exports unchanged. Preserve the existing benchmark CSV formats.

**Scope of the earlier pause.** In [Plan 35 · 3E.4](plan_00035_surface_storage.md#3e4-results) the DX12 trim process exited successfully but the supervisor rejected recovery. Thirteen of twenty timing runs passed. Stage 4C used that interruption as a CPU fixture. The later approved LAB BENCH trials ran separately. Plan 35 owns the outstanding timings.

### 4A — Audit GPU workloads

- [x] Inventory headless benchmark entry points in the application, crates, examples and scripts. Trace each update loop through submission, completion, readback and teardown. Distinguish throughput measurements, serial latency probes and correctness checks.
- [x] Record each workload's current frame limit, timeout, memory estimate, render-path checks, output contract and supervision coverage. Include startup, target replacement, warm-up, transitions, failures and early exits.
- [x] Prioritise unbounded loops. Select the smallest LAB BENCH case that exercises a real grid and identify any workloads that need a different completion signal or should remain separate.

**Deliverable** — A short table linking each loop to its risk, migration step or reason for exclusion. Identify which changes could affect historical measurements.

#### 4A results · `a84a5bc`

Source audit only. Traced tracked Rust entry points and their launchers using `git ls-files`, `git grep` and `rg` for runners, updates, queue submissions, device polls, diagnostics and child exits. A finite sample count can still leave unlimited work queued by the application or a device wait with no deadline. Only the supervised surface cases below currently require external memory admission and recovery.

| Workload | Current limits, evidence and gaps | Next step |
| --- | --- | --- |
| [Timed LAB BENCH](../../../src/plugins/viewer/benchmark.rs) · throughput | The [offscreen viewer](../../../src/plugins/viewer/mod.rs) replaces the target once at startup with an 800 × 600 image. [Render cleanup](../../../src/plugins/viewer/benchmark/target.rs) checks progress at phase boundaries. No explicit in-flight cap, final GPU drain or image readback. Geometry and shared index bytes cover part of the allocation. | First new consumer in 4B. Associate each update with submission and completion. Preserve [path checks](../../../src/plugins/viewer/benchmark/renderer.rs) and stdout reports. |
| [Comparison runner](../../../scripts/Compare-LabBench.ps1) · process series | One release process at a time. After 330 s it kills the child and waits without a further deadline. Keeps arguments and logs, parses reports and matches pairs before writing CSVs. No independent GPU budget, recovery gate or resume. | 4C. Bound tree exit and log collection. Require recovery even after exit code zero. Keep older binaries identifiable. |
| [Surface cost](../../../crates/bevy_voxel_anim/src/render/surface/tests/cost.rs) · historical update intervals and GPU spans | 512² and 1080p. [Readiness and resize](../../../crates/bevy_voxel_anim/src/render/surface/tests.rs) allow 300 updates per wait. Then 120 warm-up and 360 samples, up to 1,080 timestamp attempts. Checks compute-direct, one draw and surface routing. Prints median and p95. No queue cap, wait deadline, admission estimate or final drain. | High priority in 4B. Bound setup as well as sampling. Drain before each target or opacity change. Tag delayed spans with their source frame. |
| [Camera colour review](../../../src/plugins/viewer/tests/offscreen/colour.rs) · serial wall time or opaque GPU span | Each update polls indefinitely, including during the 60 s startup check, grid switches and 1080p / 1440p resize. Checks path, format and 4× MSAA after 60 warm-ups. Collects 120 samples within 480 attempts. Separate PNG and allocator peak modes. | High priority in 4B. Replace indefinite waits and attribute timestamps across switches. Allocator readings alone cannot admit a case. Qualify 1440p separately. |
| [Surface review](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) · serial latency, GPU spans and parity | [Driver](#stage-1-results) limits updates to one in flight with a 10 s wait. Common timing loop uses 60 warm-ups, 120 samples and up to eight extra profiling updates. [Sparse cases](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) require the guard for selected workloads, including motion and capacity trials. Other reviews can run without it. | Extract first. Preserve [qualified limits](#synchronised-4k-pilot), case budgets, span labels, counters, parity evidence and separate copy waits. Audit direct readbacks even when frames are paced. |
| [Visibility sweep](../../../tools/voxel-visibility/sweep/main.rs) · serial intervals, GPU spans or counts | 800 × 600 or 1080p. Cleanup fence waits 10 s. Warm 80 updates at startup and grid entry, 16 elsewhere. Take 1–500 samples per stop, drain diagnostics for 16 updates. Checks native indirect, path, roster and 4× MSAA. 240 s loop check and [270 s child limit](../../../tools/voxel-visibility/sweep/sweep.py). CSV output, no admission estimate. | Reuse finite waits and supervision after the unpaced cases. Keep frame tags and separate counter runs. |
| [Visibility replay](../../../tools/voxel-visibility/main.rs) · correctness | 40 warm-up updates, 26 poses or 4–6 controls. [Replay](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/replay.rs) checks buffer limits and draw records, then waits indefinitely for mapping. 90 s in-app check and [120 s child timeout](../../../tools/voxel-visibility/compare.py). Outputs per-pose metrics and winner evidence. | Keep completion tied to the requested capture. Bound the mapping wait independently. Exclude replay overhead from throughput. |

**Waits outside the timing loop.** `git grep -n wait_indefinitely -- '*.rs'` found 12 calls. One is the per-update colour review above. Eight are [surface test](../../../crates/bevy_voxel_anim/src/render/surface/tests) readbacks, including three under the paced review fixture. The remaining three are visibility replay, [point-pool tests](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs) and [submission mask verification](../../../tests/voxel_submission.rs). Give copies their own finite wait and verify successful mapping before consuming bytes. A frame fence cannot cover a later queue submission. Preserve the [motion trial's extra submissions](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous.rs) and its existing bounded readbacks.

**Separate correctness checks.** [Outline references](../../../examples/outline_references.rs) wait for eight tagged screenshots with a 90 s check. The [viewer](../../../src/plugins/viewer/tests/offscreen.rs), [F12](../../../src/plugins/viewer/photo.rs), [shared index](../../../tests/shared_index_buffer.rs) and [submission](../../../tests/voxel_submission.rs) tests check pixels, state or draw reports with 30–60 s in-app limits. Preserve their assertions and callback-driven exits. Keep [Photographrwr's progress watchdog](../../../src/plugins/photographrwr/shutdown.rs) and PNG publication separate. These checks have no harness memory budget. CPU playback, asset loading, offline report checks and media conversion need no GPU frame driver.

**First proposed pilot for 4D** — One release process on Vulkan, after review. Use `animatrwr benchmark --headless --package game/vanilla --preset quick --grid full --skeleton off --graphics low`. Verify vertex-direct, 4× MSAA, the expected vanilla roster and the full grid. Partial moves the camera and still spawns the roster. Low exercises real grid creation without requiring compute or indirect support.

- Keep the 60 s catalogue limit and 30 s renderer readiness check. Warm single, playing and paused for 30 updates each. Require 250 intervals per playback state and three exit/entry cycles with five transition and 30 settling updates per leg. Standard uses 120 warm-ups, 500 intervals and ten cycles. Preserve first entry separately.
- Before admission, budget startup and grid peaks, including targets, geometry, transient uploads and overlapping allocations. The final RGBA8 image alone occupies 1.92 MB. No current LAB BENCH estimate covers the whole process. Agree headroom before launch.
- Require the final measured submission to complete before accepting output. Preserve rejection on missing render app, stalls, path changes, aborts and premature success. Reconcile the [180 s supervisor default](../../../tools/gpu-benchmark/supervise.py), [300 s app watchdog](../../../src/main.rs) and 330 s script timeout in 4C. Leave time for cancellation, log collection and recovery.
- Serial waits change CPU/GPU overlap. Queue limits, transition drains and final completion accounting can change medians and tails. Rebaseline both sides under identical pacing. Keep [historical calibration](plan_00014_headless_benchmarking.md#checkpoint-c-decision) scoped to full-grid playing and paused medians.

### 4B — Share Rust benchmark support

- [x] Extract the reusable parts of the [frame driver](../../../tools/gpu-benchmark/src/lib.rs) and [supervisor handshake](../../../tools/gpu-benchmark/src/supervision.rs). Prefer a small private workspace crate if both consumers can share it without a dependency cycle. Keep renderer internals and process management out of its API.
- [x] Let a workload supply case identity, resource estimates, readiness checks, phase boundaries, metrics and validation. Centralise finite waits, progress, cancellation, final drain and rejection of incomplete results. Keep surface-specific layouts, retry rules and timestamp spans local.
- [x] Migrate the existing serial surface fixture first. Connect the timed LAB BENCH path and the unbounded loops identified in 4A. Preserve one outstanding frame for the qualified surface path.
- [x] Run CPU tests for delayed submission, slow completion, resize, stale reports, missing acknowledgements and cancellation. Check that an error drains or terminates within the deadline and prevents the next case from starting.

**Acceptance** — Both callers use the same completion and supervision contracts. A new case can reuse the driver without copying a frame loop.

#### 4B results · `a84a5bc`

The private [gpu_benchmark crate](../../../tools/gpu-benchmark/Cargo.toml) depends on Bevy. The app uses it for timed benchmarks and the renderer takes it as a development dependency. Each update checks extraction, submission and completion in order. Waits for the frame, separate staging copies and supervisor acknowledgements have a 10 s deadline. The [timestamp collector](../../../tools/gpu-benchmark/src/timestamps.rs) accepts only complete source frames, with eight updates for delayed reports. Trial-pass assertions, gather totals, memory layouts and retry decisions stay in the renderer.

- [LAB BENCH](../../../src/plugins/viewer/benchmark.rs) opts into serial pacing when launched with `RWR_GPU_GUARD`. The supervisor supplies `RWR_GPU_CASE` and checks the caller's peak and resize estimates. The first synchronised reading is halfway through playing warm-up. The second follows report validation and completion of the final update. A CSV alone cannot prove success. Require the child exit and supervisor result in 4C.
- Ordinary LAB BENCH keeps its pacing and CSV format. The [camera sweep](../../../tools/voxel-visibility/sweep/main.rs) stays serial and retains its stop tags. The legacy surface cost and camera colour fixtures now use the driver for startup, resize and measurement. Rebaseline serial intervals before comparing costs. All 12 indefinite Rust waits identified in 4A are gone. Visibility replay keeps a local finite poll so it can run independently of the harness.
- CPU verification passed. The first incremental viewer test selected an older plugin library missing the surface API. A non-incremental run passed, then invalidating that one Cargo fingerprint restored the normal test command. No GPU workload ran. Live admission, memory readings, throughput calibration and recovery remain subject to the review before 4D.

| Check | Result |
| --- | --- |
| `cargo test --locked -p gpu_benchmark --lib` | 10 passed, including simulated submission, timeout, resize, cancellation, missing acknowledgements and stale diagnostics |
| `cargo test --locked -p animatrwr --features visibility-probe --lib plugins::viewer::benchmark::` | 14 passed, including warm-up, path rejection, interruption and final report gating |
| `cargo test --locked -p bevy_voxel_anim --features visibility-probe --lib surface_spans_exclude_gathers_and_count_each_source_frame_once` | 1 passed |
| `python -B tools/gpu-benchmark/test_supervise.py` | 24 passed with fake telemetry and disposable processes |
| `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and strict workspace Clippy on all targets | Passed. Clippy also passed with `--features visibility-probe` |

### 4C — Supervise and resume comparisons

Keep [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) responsible for A/A noise, A/B order, matching and reporting. Let [supervise.py](../../../tools/gpu-benchmark/supervise.py) own each supervised process tree, admission, telemetry, deadlines and recovery. Use one supervisor per attempt.

- [x] Connect the two tools while preserving argument quoting, exit codes, logs and the existing report parser. Require child success, complete samples, the expected render path and supervisor recovery before accepting a run. Identify unsupported legacy binaries explicitly.
- [x] Extend `comparison.json` with a versioned series manifest. Freeze the planned order, pair IDs, intended difference, executable hashes, arguments, workload identity, adapter, driver, backend, target, pacing and safety limits. Record observed settings with each attempt.
- [x] Preserve the fresh-output default. Add explicit resume from a manifest. Write progress atomically, store every attempt in a fresh directory and retain failed evidence. A crash while writing progress must leave a recoverable state.
- [x] On resume, verify the manifest, hashes, environment and saved evidence. Repeat admission against current memory. Require a new series if comparison conditions changed. Keep complete validated pairs, rerun both sides of an interrupted pair in the original order and preserve the original ordering of pending pairs.
- [x] For independent cases, retain validated cases and resume at the first gap. For paired series, finish A/A before A/B. Mark resumptions and session boundaries in metadata. Rebuild `pairs.csv` and `summary.csv` from accepted evidence only. Clearly label partial reports and suppress a final verdict until the series is complete.
- [x] Exercise missing logs, corrupted state, binary drift, duplicate attempts and a zero-exit child with failed recovery using disposable CPU fixtures. Include the 13-of-20 interruption without assuming those historical logs form a resumable manifest.

**Review before live runs** — Demonstrate a dry run and interrupted resume. Agree on the adapter, idle conditions, resource budgets, queue depths and pilot size. Keep Checkpoint B's limits for existing trials. Wider queues need separate qualification.

#### 4C results · `896412e`

The [comparison script](../../../scripts/Compare-LabBench.ps1) generates the same ordered jobs for both launch modes. Ordinary runs retain their pacing and CSV columns. Add `-Supervised -PeakMiB N -ResizeMiB M` to opt into serial pacing and explicit headroom estimates. Use a fresh directory under `target/`. Repeat the original command with `-Resume` after reviewing an interruption. Add `-DryRun` to either command to preview the order offline. Only a real resume rechecks live adapter identity and available memory.

- [Series management](../../../tools/gpu-benchmark/series.py) records a versioned, checksummed `comparison.json` by atomic replacement. Each side gets a new directory, a fresh supervisor and its own command, logs, telemetry and result. The manifest records session boundaries, the planned workload, executable hashes, graphics backend, adapter, driver, relevant environment hashes, pacing and budgets. Rejected attempts remain inspectable. A conflicting plan, changed executable or missing or modified accepted evidence blocks reuse.
- The supervised deadline is 300 s with a 15 s progress limit. The independent supervisor owns cancellation, tree shutdown and the 10 s recovery period. The ordinary runner retains its 330 s timeout and bounds the subsequent kill and stream waits. A legacy binary without the timing handshake cannot qualify.
- [Report validation](../../../scripts/benchmark/SeriesReport.ps1) uses the existing parser and matching rules. Accept each pair only after both processes exit successfully, acknowledge both memory boundaries, recover and pass all workload checks. `pairs.partial.csv` and `summary.partial.csv` contain complete pairs only and suppress verdicts. On completion, rebuild `pairs.csv` and `summary.csv` from verified logs. Independent cases use singleton groups with an optional repeated case selector.

**CPU evidence** — `python -B -m unittest discover -s tools/gpu-benchmark -v` passed 31 tests. [PowerShell report checks](../../../scripts/benchmark/Test-Report.ps1) passed. Dry runs with placeholder binaries verified controls, overlay, path and build comparisons. No GPU telemetry or benchmark binaries were used. [Disposable fixtures](../../../tools/gpu-benchmark/test_series.py) exercised the actual process supervisor, simulated readings and Windows PowerShell 5.1.

| Interruption | Verified outcome |
| --- | --- |
| Second A/A pair, B then A, child exit 0 but simulated recovery 300 MiB above idle | Stopped before A/B. Only pair 1 contributed its ten metric rows. Offline resume left the manifest unchanged. |
| Explicit resume | Retained pair 1, repeated B then A, then ran both A/B pairs in order. Four accepted pairs produced 40 rows. Rebuilding a deleted summary yielded identical bytes and no new attempts. |
| Independent 13-of-20 case | Retained 13 validated cases and resumed at case 14. Historical Plan 35 logs were untouched. |
| Interrupted manifest replacement, duplicate attempt, corrupt state, changed budget, driver, executable or log | Previous checkpoint remained readable on failed replacement. Invalid evidence stopped reuse before another child ran. |

#### Proposed first live run

**Approved for one process.** Run a supervised release build using the [4A pilot](#4a-results--a84a5bc) on the idle RTX 5070 Ti, Vulkan, Quick, full vanilla grid, Low vertex-direct, skeleton off, 800 × 600 and 4× MSAA. Use [supervise.py](../../../tools/gpu-benchmark/supervise.py) directly for one process. Even a single comparison pair would launch twice.

Allow 3,072 MiB peak plus 256 MiB overlap and a 2,048 MiB reserve, borrowing the conservative [1080p allowances](#1080p-qualification) until LAB BENCH has measurements of its own. Keep one frame outstanding, the 75% warning, 85% stop and recovery within 256 MiB of idle. Review both memory readings, renderer coverage, completion counts and recovery before any wider queue or comparison series.

### 4D — Calibrate bounded LAB BENCH throughput

- [x] After approval, qualify one small supervised headless run with a single outstanding frame. Confirm the active renderer, grid size, submitted and completed counts, timing boundaries and post-exit recovery.
- [x] Compare serial latency with a bounded throughput queue, initially two outstanding frames if approved. Wait for the oldest submission at the limit. Drain before changing workload or resources and include completion of the final measured work in throughput accounting. Record actual queue depth and waits.
- [x] Rebaseline both sides with identical pacing. Repeat A/A noise checks and matched headless and windowed controls against [Plan 14's calibration](plan_00014_headless_benchmarking.md#checkpoint-c-decision). Keep GPU profiling separate from wall timings.
- [x] Report full-grid playing and paused medians, variation, p95, memory peaks and recovery. Keep partial grids and transitions exploratory until separately calibrated. Confirm marginal results windowed.

**Decision** — Review the evidence before changing any pacing default. Keep serial, bounded throughput and historical unpaced results in separate series.

#### 4D serial pilot · `a95eb04`

21 December 2026 · One approved process on the RTX 5070 Ti, driver 617.42. Built the default release executable with `cargo build --release --locked --bin animatrwr`. SHA-256 `EB3E4A2270ACAB1D3CB133DCE56270D7658DEE6CBB3891EC8715F0A96A8C212D`.

```powershell
python -B tools/gpu-benchmark/supervise.py --case lab-quick-low-full --backend vulkan `
    --peak-mib 3072 --resize-mib 256 --reserve-mib 2048 --deadline 300 `
    --output target/gpu-benchmark/lab-quick-low-a95eb04 -- ./target/release/animatrwr.exe `
    benchmark --headless --package game/vanilla --preset quick --grid full `
    --skeleton off --graphics low --submission direct
```

[Read-BenchReport](../../../scripts/benchmark/Report.ps1) accepted all five rows. The 800 × 600 image used Vulkan, 4× MSAA and vertex-direct throughout. The full grid held 266 models and 562,442 voxels on both the first and last entry. The two measured states accounted for 133,000 direct draws (266 × 500), with 35 transition frames checked separately. No missing draws or fallback.

The supervisor received the first frame and both synchronised boundaries in `events.tsv`. The [serial frame checks](../../../tools/gpu-benchmark/src/lib.rs) require consecutive submissions and a successful wait before reporting each completed frame. The final event therefore confirms 802 submitted and 802 completed render updates including setup, warm-up and transitions. These counts follow from the frame checks, not a count of individual GPU command buffers.

| Whole-board reading | Used | Change from idle |
| --- | ---: | ---: |
| Before launch | 1,778 MiB | — |
| Playing warm-up, frame 47 | 1,991 MiB | +213 MiB |
| Final drain, frame 802 | 2,000 MiB | +222 MiB |
| First recovery sample | 1,779 MiB | +1 MiB |

Both processes exited successfully. The peak across 29 samples was 2,000 MiB with at least 13,996 MiB free. The 256 MiB recovery guard passed immediately. Sampling can miss brief peaks and includes desktop activity. GPU utilisation was 20% at admission.

| Serial update interval | Samples | Median | p95 |
| --- | ---: | ---: | ---: |
| Playing | 250 | 1.864 ms | 2.469 ms |
| Paused | 250 | 1.807 ms | 2.422 ms |

**Review before widening the queue** — Approved one opt-in two-frame pilot with the same workload and guards. Verify depth, oldest-submission waits and final drain before scheduling paired runs.

#### 4D two-frame pilot

- [x] Add `--queue-depth 2` to the [single-process supervisor](../../../tools/gpu-benchmark/supervise.py). Keep serial as the supervised default. Reject a runner without the matching handshake, missing or inconsistent drain counters, and a completion count that differs from the final boundary.
- [x] Limit overlap to [playing and paused measurement windows](../../../src/plugins/viewer/benchmark.rs). Loading, warm-up and grid transitions stay serial. Bevy discards its submission indices, so the [harness](../../../tools/gpu-benchmark/src/lib.rs) adds an empty queue submission after the final encoder of each frame it defers. At depth two, wait for the oldest marker. On the last render of each state, also wait for the latest submission before the next update records the final interval. Include that wait in the state total.
- [x] Run CPU checks. Passed 12 harness tests, 15 viewer benchmark tests and 33 Python tests, including timeouts on either wait, Quick and Standard boundaries, serial runner rejection and incomplete summaries. The offline PowerShell report checks, workspace format check and strict all-target Clippy for `gpu_benchmark` and `animatrwr` passed.
- [x] Qualify one supervised Quick run. Check 498 oldest-frame waits and two tail drains for 500 measured frames. The depth counter measures submitted frames awaiting confirmation. It cannot establish how often the hardware was still busy when polled.

21 December 2026 · `a95eb04` plus the 4D queue changes. Used the [serial build and run commands](#4d-serial-pilot--a95eb04) with `--queue-depth 2` on the supervisor and `--output target/gpu-benchmark/lab-quick-low-depth2-a95eb04`. Release SHA-256 `ECE1558BE63A6604AD278759C7CE919A1153D45E4B912CEDA00DF9ACA62ABF96`.

[Read-BenchReport and Assert-BenchMatch](../../../scripts/benchmark/Report.ps1) accepted the Vulkan Quick reports. Both used 266 models, 562,442 voxels and 133,000 vertex-direct draws across the two states. No missing draws or fallback. The bounded run confirmed all 802 submissions complete, peak depth two, 498 oldest-frame waits totalling 3.777 ms and two final waits totalling 1.201 ms. No timeout. The wait times exclude the cost of submitting the extra markers.

| Full grid · 250 intervals each | Serial median / p95 | Two-frame median / p95 | Two-frame elapsed including drain |
| --- | ---: | ---: | ---: |
| Playing | 1.864 / 2.469 ms | 1.269 / 1.752 ms | 337.919 ms |
| Paused | 1.807 / 2.422 ms | 1.180 / 1.503 ms | 308.055 ms |

Whole-board usage rose from 1,746 MiB to 1,967 MiB at frame 47 and 1,968 MiB at frame 802. Peak growth across 17 samples was 222 MiB, the same as the serial pilot. At least 14,028 MiB remained free. Both processes exited successfully and the first recovery reading was 1,747 MiB.

**Review before paired calibration** — The shorter intervals are encouraging. Each mode ran once, with different builds and 20% versus 9% background GPU utilisation at admission. The two-frame intervals include CPU/GPU overlap. Keep serial as the supervised default. Next, carry the depth choice through the comparison manifest, validate the expected waits and drains per preset and run a matched headless A/A noise check at depth two. Review before windowed controls or any default change.

#### 4D headless A/A calibration

- [x] Carry `-QueueDepth 2` from [Compare-LabBench.ps1](../../../scripts/Compare-LabBench.ps1) through the [comparison manifest](../../../tools/gpu-benchmark/series.py) and every supervised process. Keep existing serial plans resumable. Check the requested and observed pacing, two drains, 498 Quick or 998 Standard oldest-frame waits, and both elapsed totals against the validated report.
- [x] Verify both presets with synthetic counters and reject changed depth on resume. All 35 Python tests and the offline PowerShell report checks passed. The dry run confirmed four matching Quick pairs in AB, BA, AB, BA order.
- [x] Measure full-grid playing and paused variation with one release executable on both sides. Review before windowed controls.

21 December 2026 · `5ed12a4` with the comparison script changes. Reused the [two-frame release executable](#4d-two-frame-pilot) after verifying the same SHA-256. Ran the following with `-DryRun`, then live, then with `-Resume -DryRun` to verify the recorded hashes offline. The preview retained all four groups.

```powershell
./scripts/Compare-LabBench.ps1 -Supervised -QueueDepth 2 -Pairs 4 -Preset quick `
    -Grid full -Skeleton off -RenderPath vertex-direct -BenchmarkArgs @('--package','game/vanilla') `
    -Baseline ./target/release/animatrwr.exe -BaselineRevision 5ed12a4 `
    -BaselineBuild 'cargo build --release --locked --bin animatrwr' -Backend vulkan `
    -PeakMiB 3072 -ResizeMiB 256 -ReserveMiB 2048 -Output target/gpu-benchmark/lab-aa-depth2-5ed12a4
```

All eight headless processes used the RTX 5070 Ti, Vulkan 617.42, 800 × 600, 4× MSAA and the same 266-model grid with 562,442 voxels. Each completed 802/802 updates, 498 oldest-frame waits and two drains. All 133,000 measured draws per run used vertex-direct. Peak board usage was 1,914 MiB. Growth over each idle reading ranged from 214 to 232 MiB. All eight recovered on the first sample, within 10 MiB of idle.

| Full grid | Median of eight runs | Range across runs | Signed B − A by pair, ms | Largest absolute gap |
| --- | ---: | ---: | --- | ---: |
| Playing median | 1.281 ms | 1.249–1.341 ms | −0.009, −0.062, −0.054, +0.031 | 0.062 ms |
| Paused median | 1.2455 ms | 1.172–1.290 ms | +0.007, +0.044, −0.118, −0.002 | 0.118 ms |
| Playing p95 | 1.810 ms | 1.706–2.066 ms | −0.094, −0.095, −0.088, +0.317 | 0.317 ms |
| Paused p95 | 1.7595 ms | 1.530–1.877 ms | +0.210, +0.064, −0.242, +0.115 | 0.242 ms |

**Review** — Pair 3 accounts for the largest paused median gap. Keep all four pairs. These gaps describe variation for this Quick workload only. Collect fresh A/A controls with each comparison and treat p95 as exploratory.

#### 4D windowed A/A calibration

21 December 2026 · `5ed12a4` with the same comparison script changes and release SHA-256 as the [headless series](#4d-headless-aa-calibration). Repeated its command with `-Windowed` and `-Output target/gpu-benchmark/lab-aa-depth2-window-5ed12a4`. The dry run confirmed AB, BA, AB, BA order. The offline `-Resume -DryRun` verified all four accepted pairs.

All eight windows used AutoNoVsync, 800 × 600 at scale 1, Vulkan 617.42, 4× MSAA and the same vanilla full grid. Each confirmed 802/802 completed updates, 133,000 vertex-direct draws, 498 oldest-frame waits and two drains. Peak whole-board usage was 1,926 MiB. Sampled growth ranged from 229 to 242 MiB. Every process recovered on the first reading, between 11 MiB below and 10 MiB above its starting usage.

| Full grid | Median of eight runs | Range across runs | Signed B − A by pair, ms | Largest absolute gap |
| --- | ---: | ---: | --- | ---: |
| Playing median | 1.5705 ms | 1.547–1.594 ms | +0.012, 0.000, +0.009, +0.003 | 0.012 ms |
| Paused median | 1.529 ms | 1.513–1.607 ms | +0.023, +0.075, +0.013, −0.020 | 0.075 ms |
| Playing p95 | 2.233 ms | 2.193–2.314 ms | +0.004, +0.057, −0.029, +0.121 | 0.121 ms |
| Paused p95 | 2.116 ms | 2.067–2.195 ms | +0.047, +0.018, +0.055, −0.058 | 0.058 ms |

**Pacing review** — Windowed medians exceeded headless by about 0.29 ms playing and 0.28 ms paused. The windowed pairs varied less in both states this session. As in [Plan 14](plan_00014_headless_benchmarking.md#stage-3-timing-controls--cf71ec9), compare variants within one target. The series ran separately and the historical runs used different pacing. These controls establish repeatability for Quick full-grid Low on this machine. They do not establish a renderer speedup or predict presented FPS.

**Approved** — Keep supervised serial pacing as the default for latency and `-QueueDepth 2` as an explicit throughput option. Confirm marginal signals with Standard windowed controls. Keep partial grids, transitions and headless p95 exploratory.

### 4E — Document the workflow

- [x] Update the [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md#run-matched-comparisons) with one recommended supervised entry point, prerequisites, release build commands, a small paired example and explicit resume instructions.
- [x] Show how to interpret [admission rejection, stalls, failed recovery and partial reports](../../skills/benchmark-lab-bench/SKILL.md#stop-and-resume). Explain how to identify outstanding cases and when changed settings require a fresh series.
- [x] Keep hash-first correctness comparisons, serial latency, throughput and GPU profiling distinct. Include a minimal example of [registering a new workload](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) and specifying its budget, completion signal and checks.

**Offline verification · 21 December 2026** — Used `5ed12a4` plus the 4D comparison changes. Parsed all six PowerShell blocks and checked the skill's 20 links. The documented `-DryRun` preview selected serial pacing and four jobs in AB, BA order. Restoring the [headless A/A settings](#4d-headless-aa-calibration) and using `-Resume -DryRun` verified all four saved pairs. The report example returned the recorded 0.062 ms playing and 0.118 ms paused noise. The Rust example type-checked with `rustc --emit=metadata` against the harness and its matching Bevy build. No live workload or recovery drill ran during 4E.

### 4F — Verify recovery and reporting

- [x] Run the Rust, Python and comparison-script tests. Check existing CSV readers, manifest recovery and reproducibility of reports rebuilt from saved evidence.
- [x] Demonstrate an intentional low-threshold abort on the approved second workload. Confirm the owned processes exit, later cases stay blocked and the failed attempt remains inspectable. Use the [controlled stop](#controlled-stop-on-vulkan) approach without exhausting VRAM.
- [x] After recovery and review, resume explicitly. Complete an order-balanced A/A and A/B comparison, verifying that each pair appears once, no rejected sample contributes and the summary matches the accepted evidence.
- [x] Record revisions, commands, output locations, adapter and pacing limits, calibration findings, remaining exceptions and any deferred workloads in the review log.

**Checkpoint C — Signed off.** The LAB BENCH recovery drill, resumed paired report and recommended defaults were accepted. The plan is closed and archived.

#### 4F recovery drill · `503ceb5`

21 December 2026 · Added `-TestStopAt` to the supervised comparison runner for a fresh session only. It sends the [existing 32 MiB test trigger](#controlled-stop-on-vulkan) to one named job and leaves the real memory limits and frozen plan unchanged. The normal supervisor rejects that attempt even if the trigger is missed.

Used the [4D headless A/A command](#4d-headless-aa-calibration) with the same executable, queue depth, adapter and budget. Added `-CompareOverlay`, changed `-Output` to `target/gpu-benchmark/lab-drill-503ceb5` and previewed `-TestStopAt AA-02-A -DryRun`. Ran with `-TestStopAt AA-02-A` to interrupt the second side of pair 2 in BA order.

- AA-01 completed. AA-02-B validated, then the supervisor stopped AA-02-A after its first reported frame at 1,908 MiB against 1,691 MiB initially. The 32 MiB threshold triggers on sampled growth after progress. It does not cap allocations.
- The supervisor wrote `STOP` and exited 1. Bevy treated the shutdown request as a system error and the child panicked with exit 101. Wrapper PID 14400 and the child were both gone. The first recovery reading was 1,682 MiB. No later job started.
- Only AA-01 contributed ten rows to each partial CSV. All summary rows were marked `Partial`. The original four attempt directories remained intact. After checking memory stability, `-Resume -DryRun` without the drill flag retained AA-01 and listed 14 jobs starting with AA-02-B then AA-02-A.

#### Resumed series and independent checks

Repeated the same command with `-Resume` in place of `-TestStopAt AA-02-A`. Session 2 retained AA-01, replayed both sides of AA-02 and completed the other six pairs. Each series ran AB, BA, AB, BA. Only B in the A/B series enabled the skeleton overlay. All 16 accepted processes completed 802/802 updates, 498 oldest waits and two drains. Each reported 133,000 vertex-direct draws and 562,442 voxels. Board usage peaked at 1,914 MiB, with growth of 214–232 MiB. Every accepted process recovered on the first sample, between 8 MiB below and 11 MiB above idle.

| Full-grid Quick median | Largest A/A gap | Overlay B − A per pair, ms | Median paired change | Slower pairs |
| --- | ---: | --- | ---: | ---: |
| Playing | 0.025 ms | +0.182, +0.186, +0.169, +0.205 | +0.184 ms (+14.27%) | 4/4 |
| Paused | 0.014 ms | +0.174, +0.206, +0.149, +0.267 | +0.190 ms (+14.87%) | 4/4 |

The overlay produced a consistent signal above A/A variation in this Quick control. It demonstrates sensitivity to extra work. Use Standard and windowed confirmation for marginal performance decisions.

- Passed `cargo fmt --all --check`, `cargo test --locked -p gpu_benchmark --lib` (12), `cargo test --locked -p animatrwr --lib viewer::benchmark` (15) and `cargo clippy --locked -p gpu_benchmark -p animatrwr --all-targets -- -D warnings`.
- Passed `python -B -m unittest discover -s tools/gpu-benchmark` (35) and `./scripts/benchmark/Test-Report.ps1`. Scoped the synthetic failed-recovery injection to its original fixture after it also fired on the new drill's resumed attempt.
- Verified all eight accepted groups with `-Resume -DryRun`. Independently compared all 80 paired rows to the accepted parsed metrics and recomputed all 20 summary rows' median changes, noise and direction counts. No row used either directory from attempt 2. The existing PowerShell CSV reader returned both scenarios for both series.
- Copied the manifest and only accepted commands and raw streams to `target/gpu-benchmark/lab-drill-503ceb5-rebuild`. Ran `./scripts/benchmark/SeriesReport.ps1 -Root target/gpu-benchmark/lab-drill-503ceb5-rebuild`. Both CSVs matched the originals byte for byte.

## Review log

| Checkpoint | Evidence and decision |
| --- | --- |
| A · Safety before GPU work | Approved the [Stage 2 safeguards](#stage-2-results), [scratch reuse](plan_00035_surface_storage.md#3d2-restart-checklist) and one supervised Vulkan dense pilot. Sample every 250 ms, warn at 75%, stop at 85% usage or the 2 GiB reserve, with a 15 s stall limit. |
| B · Resume 3D.2 timings | Approved after the [synchronised 4K pilot](#synchronised-4k-pilot) at `0cbbe23`. Compare Vulkan and DX12 through 1080p with one outstanding frame and the existing safeguards. |
| C · Wider adoption | **Approved 21 December 2026.** [4D calibration](#4d-windowed-aa-calibration) and [4F drill](#4f-recovery-drill--503ceb5) on Windows, RTX 5070 Ti, Vulkan 617.42, 800 × 600, 4× MSAA. Keep supervised serial by default, depth two opt-in, 3,072 MiB peak estimate plus 256 MiB overlap for this workload and 2 GiB reserve. Keep the 75% warning, 85% stop and recovery guard. The controlled abort surfaced as a Bevy panic. A cleaner cancellation path remains a possible refinement. Standard throughput, other adapters, DX12, partial grids and transitions need separate qualification. Plan 35's remaining trim trials were untouched. |
