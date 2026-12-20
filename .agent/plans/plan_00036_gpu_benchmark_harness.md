# animatrwr — Common GPU benchmark harness

**Status** — Stage 1 complete on CPU · Stage 2 next · [Plan 35 · 3D.2](plan_00035_surface_storage.md#3d2--prototype-whole-occupied-tiles) GPU timings paused

A rendering experiment should describe its scene, variants and measurements once. The harness should bound GPU work, watch memory independently and reject incomplete runs. A benchmark that stalls must leave enough evidence to explain where it stopped.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Bound frame submission](#stage-1--bound-frame-submission) | [CPU checks passed](#stage-1-results) |
| 2 | [Supervise memory and progress](#stage-2--supervise-memory-and-progress) | Next · Checkpoint A |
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

- [x] Inventory every update and submission in the [sparse trial](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs). Include startup, readiness, resize, pool calibration, warm-up, sampling, readback, transitions and teardown. Identify the render submission associated with each update.
- [x] Extract the [camera trial’s completion wait](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/camera_colour.rs) into one driver. Start with one outstanding frame. Wait for its submitted work with a finite deadline before advancing. Confirm the render world has submitted the intended frame before waiting. Drain before replacing resources or switching cases.
- [x] Count attempted updates, submitted and completed frames, fresh complete timestamp sets, stale or missing sets and timeouts separately. Attribute delayed reports to their source case and frame. Bound retries and drain time. Reject incomplete samples and failed render-path assertions.
- [x] Test simulated slow completion, stale reports, missing spans, resize and timeout without a GPU. Prove the outstanding limit and that a failure prevents subsequent cases from starting.

**Timing contract.** Label a wall interval including the wait as serial frame latency. Collect GPU spans in separate profiling runs. Keep setup, readback and reporting outside timed intervals. Rebaseline both variants with identical pacing. Historic unpaced timings and LAB BENCH throughput answer different questions.

### Submission inventory · `6922699`

The [headless fixture](../../crates/bevy_voxel_anim/src/render/surface/tests.rs) builds Bevy 0.20.1 without pipelined rendering. Startup finishes plugins before the first update. Each update runs the render sub-app synchronously. Bevy submits the graph, runs its finish systems, then submits screenshot and readback commands. Wait after both submissions. GPU diagnostics arrive later through the next render recorder cycle and main-world `PreUpdate`.

| Phase | Original path and risk |
| --- | --- |
| Readiness | `scene`, partial-grid repositioning, `ready` and atlas routing use `update_until` with up to 300 updates per call. A sleep cannot guarantee completion. |
| Resize and calibration | Ten updates per target change, then one pilot update per tile size before reading the reservation counter. |
| Timing | Per variant, 60 warm-up updates followed by 120 host samples and 16 allocator probes, or up to 480 profiling attempts for 120 complete sets. Only these loops used the camera wait. |
| Correctness and readbacks | Screenshots advance via `update_until`. The overflow test advances once. Separate staging copies for counters, winners, slots and overlays submit directly and wait for mapping. |
| Transitions and exit | Replacing the fixed fixture, changing target, advancing to the next scene and dropping the app rely on the previous update and any staging copies having finished. |

### Stage 1 results

Based on `6922699`. The [driver](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/driver.rs) runs only in the surface review fixtures. Extraction records the main frame number. After graph submission it checks for unsubmitted encoders and verifies that a configured trial pass recorded exactly once for that frame. After rendering and cleanup, a native device wait covers the latest submission, including screenshot copies. Timeout aborts the test before another case can start. Frame waits and separate sparse staging readbacks each have a 10 s limit.

The [collector](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/profile.rs) tags profiling frames with `record_u32`. Only the case’s 120 source frames are eligible. Up to eight additional updates allow delayed reports to arrive. Reject duplicates, warm-up frames, mismatched timestamps, incomplete gathers and non-finite spans. An incomplete case lists missing frame IDs and fails. Counters report attempted, submitted and completed updates, timeouts, fresh sets, stale sets and missing observations. The `serial_frame_ms` interval includes the wait. Rebaseline the sparse, camera-colour and earlier D.6 timing fixtures that share this setup.

**CPU verification.** Eight new tests cover simulated slow completion, two target changes through Bevy extraction and render schedules, attempts to overtake an outstanding frame, missed submission, timeout stopping the next case, delayed reports, mixed spans and incomplete drain. The simulated app initially replaced the graph after installing its hooks. Registering the base graph first, as Bevy does, corrected the fixture.

- `cargo test --locked -p bevy_voxel_anim --lib --quiet` passed 88 tests with 60 ignored.
- `cargo fmt --all --check`, `cargo check --locked -p bevy_voxel_anim --all-targets` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` passed.

**Limits.** No GPU workload ran. Real submission, diagnostic delivery, memory recovery and timing remain unverified. An in-process wait cannot protect against a blocked driver call or a single oversized allocation. Complete Stage 2 and [scratch reuse](plan_00035_surface_storage.md#3d2-restart-checklist) before Checkpoint A.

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
