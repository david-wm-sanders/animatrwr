# animatrwr — Common GPU benchmark harness

**Status** — Proposed · First consumer [Plan 35 · 3D.2](plan_00035_surface_storage.md#3d2--prototype-whole-occupied-tiles) · GPU timings paused

A rendering experiment should describe its scene, variants and measurements once. The harness should bound GPU work, watch memory independently and reject incomplete runs. A benchmark that stalls must leave enough evidence to explain where it stopped.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Bound frame submission](#stage-1--bound-frame-submission) | Next · CPU checks first |
| 2 | [Supervise memory and progress](#stage-2--supervise-memory-and-progress) | Pending · Checkpoint A |
| 3 | [Qualify the first workload](#stage-3--qualify-the-first-workload) | Pending · Checkpoint B |
| 4 | [Extend to other benchmarks](#stage-4--extend-to-other-benchmarks) | Pending · Checkpoint C |

## Build on the headless benchmark work

[Plan 14](archive/plan_00014_headless_benchmarking.md) established windowless startup, [timing calibration](archive/plan_00014_headless_benchmarking.md#checkpoint-c-decision) and paired comparisons. Keep [Compare-LabBench.ps1](../../scripts/Compare-LabBench.ps1) for A/A noise, alternating A/B order and reporting. Its fresh processes isolate trials, but one process can still submit frames faster than the GPU completes them.

The [3D.2 incident](plan_00035_surface_storage.md#3d2-timing-interruption) exposed two independent risks. A loop can run ahead of the GPU, and a single frame can allocate large temporary buffers repeatedly. This plan owns pacing and supervision. Plan 35 owns atlas scratch lifetime and rendering correctness.

| Owner | Responsibility |
| --- | --- |
| Rust benchmark support | Advance a bounded number of frames, observe completion, attribute samples and drain before changing cases |
| External supervisor | Preflight the selected adapter, sample memory, enforce deadlines, stop the owned run and preserve evidence even if Rust blocks |
| Workload | Declare a case, estimate its resource needs, check readiness and render path, supply metrics and validate output |
| Comparison runner | Match settings and builds, alternate trials, reject incomplete pairs and report variation |

Start with private test support beside the [surface fixtures](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs). Keep process policy outside the rendering plugin. Revisit a shared development crate when a second Rust consumer needs the same code.

## Stage 1 — Bound frame submission

- [ ] Inventory every update and submission in the [sparse trial](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs). Include startup, readiness, resize, pool calibration, warm-up, sampling, readback, transitions and teardown. Identify the render submission associated with each update.
- [ ] Extract the [camera trial’s completion wait](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/camera_colour.rs) into one driver. Start with one outstanding frame. Wait for its submitted work with a finite deadline before advancing. Confirm the render world has submitted the intended frame before waiting. Drain before replacing resources or switching cases.
- [ ] Count attempted updates, submitted and completed frames, fresh complete timestamp sets, stale or missing sets and timeouts separately. Attribute delayed reports to their source case and frame. Bound retries and drain time. Reject incomplete samples and failed render-path assertions.
- [ ] Test simulated slow completion, stale reports, missing spans, resize and timeout without a GPU. Prove the outstanding limit and that a failure prevents subsequent cases from starting.

**Timing contract.** Label a wall interval including the wait as serial frame latency. Collect GPU spans in separate profiling runs. Keep setup, readback and reporting outside timed intervals. Rebaseline both variants with identical pacing. Historic unpaced timings and LAB BENCH throughput answer different questions.

## Stage 2 — Supervise memory and progress

- [ ] Launch one owned process tree at a time. Identify the actual rendering adapter and match it to the monitor. Start with NVIDIA telemetry on the development machine. Record device identity, backend, dedicated capacity, idle use, driver and sampling cadence. Distinguish whole-adapter use, process figures where available and requested buffer bytes.
- [ ] Preflight the next case against free memory, estimated peak including resize overlap and a configurable reserve. Refuse large runs if the adapter is ambiguous, telemetry is stale or missing, or headroom is inadequate.
- [ ] Propose initial guardrails for review. Sample every 250 ms, warn at 75% of dedicated capacity and stop at 85% or less than 2 GiB free, whichever comes first. Check arithmetic on smaller adapters. These are provisional limits. Polling can miss short spikes, so keep the submission bound and allocation checks in force.
- [ ] Monitor independently of the Rust frame loop. Stop on a memory breach, lost telemetry, stalled progress or elapsed deadline. Request clean shutdown, then terminate only the owned process tree after a short grace period. Cancel remaining pairs, preserve partial logs, return failure and verify memory recovery. Never restart automatically. Record utilisation separately. A busy GPU alone is expected under load.
- [ ] Save the revision, executable, arguments, case, pacing, adapter, budgets, timestamped readings, sampled peak, last completed frame and stop reason under `target/`. Exercise the supervisor with fake telemetry and disposable child processes, including a hung child and an unrelated process that must survive.

**Checkpoint A** — Review the CPU-only tests, proposed thresholds and [Plan 35 scratch reuse](plan_00035_surface_storage.md#3d2-restart-checklist). Agree the smallest supervised GPU smoke test before running it.

## Stage 3 — Qualify the first workload

- [ ] Expose single-case selection and a short sample count. Start with one small surface fixture. Exercise an intentionally low stop threshold safely, inspect the report and confirm no orphan process remains.
- [ ] Compare dense and sparse storage with the same guard at small sizes, then 1080p. Include a two-page case and resize. Verify image parity, complete samples, stable allocations after warm-up and recovery between cases on Vulkan and DX12.
- [ ] Review the measured headroom and projected 4K peak before authorising one short 4K case. Inspect its trace before releasing the full matrix. Any failed guard or unexplained sustained growth pauses progression.

**Checkpoint B** — Record the approved adapters, workload limits and pacing. Return to [Plan 35 · 3D.2](plan_00035_surface_storage.md#3d2-restart-checklist) for fresh paired timings. Broader migration can follow independently.

## Stage 4 — Extend to other benchmarks

- [ ] Audit remaining headless GPU benchmarks and migrate unbounded loops. Share the supervisor with the comparison script. Keep ordinary viewer playback, F12 and Photographrwr exports unchanged.
- [ ] For LAB BENCH throughput, test a bounded queue with completion waits at the limit and a final drain. Recheck A/A noise and headless versus windowed results against Plan 14 before changing defaults. Preserve existing CSV consumers and record pacing in run metadata.
- [ ] Update the [benchmark skill](../skills/benchmark-lab-bench/SKILL.md) with one safe entry point, failure examples, hash-first correctness checks and separate timing instructions. Document how to register a new case without copying a frame loop.

**Checkpoint C** — Demonstrate a second workload, an intentional abort and a complete paired report. Record remaining exceptions and calibration limits.

## Review log

| Checkpoint | Evidence and decision |
| --- | --- |
| A · Safety before GPU work | Pending |
| B · Resume 3D.2 timings | Pending |
| C · Wider adoption | Pending |
