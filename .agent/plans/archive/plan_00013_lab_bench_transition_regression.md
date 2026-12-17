# animatrwr — LAB BENCH grid transition regression

**Status** — Archived · 17 December 2026 · No noticeable delay during interactive grid switches

The user reports that switching into and out of LAB BENCH with X no longer produces any noticeable delay since the [voxel rendering pipeline overhaul](../plan_00018_voxel_rendering.md). Close the investigation unless the symptom returns.

The original **+5.180 ms across five frames** on warm entry remains a historical measurement. No matched benchmark was rerun for closure, so the current timing difference and the original cause remain unknown. The unchecked stages below preserve the original investigation proposal.

## Evidence from Stage G

The [archived release comparison](plan_00009_viewer_ui.md#release-comparison) records the original measurements. These are medians of three run medians per build, in milliseconds. Each transition covers five frames. Playing and paused values cover one frame.

| Scenario | Baseline `252031d` | Before picker change `7da1dd6` | Final `4eaef68` | Final minus baseline |
| --- | ---: | ---: | ---: | ---: |
| First entry | 132.825 | 135.021 | 133.649 | +0.824 |
| Warm entry | 49.140 | 54.138 | 54.320 | **+5.180 (+10.5%)** |
| Exit | 12.901 | 14.250 | 13.616 | +0.715 |
| Playing | 15.877 | 16.114 | 16.000 | +0.123 |
| Paused | 8.543 | 8.863 | 8.716 | +0.173 |

All three final warm-entry medians exceeded all three baseline medians. The median of the warm-entry P95s rose from 50.682 to 55.311 ms. Quick has only three cycles, so each run’s transition P95 is its slowest sample. Confirm the pattern with Standard before drawing conclusions about tail latency.

- Skipping the hidden picker and idle toolbar systems left overlapping entry timings. Retain that change and investigate other work first.
- Grid geometry stayed at 522,838 GPU points from 562,443 source points. First and last grid snapshots both had 268 misses, 268 entries, 191 meshes, 268 buffers and 45,291,456 payload bytes. Hits rose from 0 to 804 in Quick. Material writes over 250 frames were 133,500 playing and zero paused.
- Equal counts leave room for differences in entity creation, scheduling, extraction and render waits. The cause remains open.
- Original local logs, if retained, are under `target/viewer-ui/g-quick*.log` and `g-idle-*.log`. In the final comparison A was `252031d`, B was `4eaef68` and C was `7da1dd6`. The committed table survives Cargo cleanup.

## Stage 1 — Reproduce the cost

- [ ] Follow the [benchmark workflow](../../skills/benchmark-lab-bench/SKILL.md). Build the baseline and final revisions separately with `cargo build --release --locked`. Include the current branch as a third build if it has moved on. Record exact revisions, Rust version, GPU, driver, display scale and power settings.
- [ ] Use fresh processes, the same installation and a visible, unobstructed window. Finish builds before measuring. Alternate the launch order across at least three matched pairs. Keep interrupted runs in the log and exclude them from the comparison.
- [ ] Match the original full-grid workload below. Check package, library, clip, counts, cache builds, material writes and CSV shape. Keep partial-grid, skeleton and alternate filter experiments separate.
- [ ] Repeat with Standard for ten cycles per process. Keep results separate by preset. Compare per-run medians, P95s, ranges and paired differences, including cold entry, warm entry, exit and steady playback.

| Reference setting | Value |
| --- | --- |
| Hardware | Windows, NVIDIA GeForce RTX 5070 Ti, driver 617.42, Vulkan, 96 DPI |
| Content | `game/vanilla`, local animations, 267 models, looping `running` |
| View | 800×600, full grid, Faces, sticks off, AutoNoVsync |
| Quick | 30 warmup frames per state, 250 samples, three cycles |
| Standard | 120 warmup frames per state, 500 samples, ten cycles |
| Transition | Five measured frames followed by 30 settling frames |

Run these commands in each prepared checkout, sequentially.

```powershell
cargo run --release --locked -- --benchmark
cargo run --release --locked -- --benchmark --standard
```

**Checkpoint A** — If the gap disappears or changes direction across repeats, record the uncertainty and the conditions needed to reproduce it. Proceed to profiling only for a repeatable difference. Distinguish a historical regression from one still present on the current branch.

## Stage 2 — Locate the slow frames

- [ ] Inspect [benchmark timing](../../../src/plugins/viewer/benchmark.rs) and [grid switching](../../../src/plugins/viewer/stress_test.rs) on both revisions. The baseline synthesised X. The final build writes `ToggleGrid`. Verify the request, mode change, deferred commands and first complete grid fall in equivalent frames.
- [ ] Record each of the five consecutive intervals measured by `drive`, keyed by direction, cycle and frame. Capture adjacent settling frames separately to spot work moving across the boundary. Confirm the five intervals sum to the reported total.
- [ ] Keep the first playing entry separate. Repeated transitions follow the paused measurement. Check the inherited player state, time, active character count and visible draw count before comparing frames.
- [ ] Use identical opt-in tracing on both builds. Buffer samples and write them after timing. Compare enabled and disabled runs to estimate instrumentation overhead. Preserve the standard CSV.
- [ ] Reproduce manually with X in the release viewer, first paused and then playing. Compare equivalent camera, window, VSync and HUD settings. Record request-to-first-complete-grid latency separately from the five-frame benchmark total.

**Checkpoint B** — Identify the frame or frames responsible and whether the delay is also visible interactively. Treat frame intervals as wall time. A wait in one frame can originate in an earlier render submission.

## Stage 3 — Test the leading explanation

- [ ] Choose the branch below that accounts for the largest measured delay. Record the result that would rule it out.
- [ ] Change one factor at a time. Alternate runs with the unchanged build and compare the same frames in each trace.
- [ ] Restore the original behaviour and repeat. Check whether the measured cost returns and record any remaining unexplained time.

| Signal | Next measurement or experiment |
| --- | --- |
| Request or mode change arrives later | Compare schedule ordering around [input collection](../../../src/plugins/viewer/input.rs), `ViewerSet::Mode`, deferred command application and camera switching. |
| Entry or exit spends longer on the CPU | Separate queuing from applying spawn and despawn commands. Count entities, hierarchy changes, materials and [geometry lookups](../../../crates/bevy_voxel_anim/src/cache.rs). Inspect [character preparation](../../../crates/bevy_voxel_anim/src/spawn.rs) and the first pose update. |
| HUD or input work spikes on the toggle | Trace [HUD refresh](../../../src/plugins/viewer/ui/hud.rs), changed text, layout, focus and inactive contexts. Compare a diagnostic run with just the suspected update suppressed. Keep the grid workload identical. |
| Main thread waits while render work grows | Correlate extraction, preparation, queue submission, GPU execution and presentation with frame IDs. Compare draw counts, uploads and wait durations. Avoid adding forced GPU synchronisation to the timed path. |
| No individual spike accounts for the gap | Compare per-frame costs across all five intervals. Narrow the revision range with matched builds, checking equivalent behaviour at each midpoint. |

**Checkpoint C** — Record the evidence for and against the leading explanation. A candidate change should reduce both the suspected cost and the measured transition time. If the evidence is inconclusive, document the next discriminating experiment.

## Stage 4 — Verify any proposed fix

- [ ] Test the smallest isolated change against the unmodified current branch. Repeat the matched Quick and Standard runs without tracing. Keep the same timing boundaries and check the following settling frames for deferred work.
- [ ] Recheck cold entry, playback, pause, exit, cache reuse, material writes and memory retention. Explain trade-offs before accepting extra caching or persistent entities.
- [ ] Repeat interactive X switches with paused and playing clips, UI visible and hidden, and a package change between cycles. Verify camera reset, selection, controls, grid size, hollowing defaults and complete geometry.
- [ ] Run `cargo test --workspace --locked`, `cargo test --lib --locked installed_ -- --ignored --test-threads=1`, `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`. Add regression coverage for any behaviour changed.

**Acceptance** — Record a supported cause and repeatable improvement beyond observed run variation, or explicitly close the investigation as unresolved or no longer reproducible. Keep the original workload and report any remaining gap. Review results before retaining an optimisation.

## Investigation log

| Revision and conditions | Preset and runs | Warm entry median / P95 (ms) | Exit median / P95 (ms) | Evidence and decision |
| --- | --- | --- | --- | --- |
| 17 December 2026 · Interactive LAB BENCH | User observation | Unmeasured | Unmeasured | Grid transitions feel smooth after the renderer changes. Archived at the user’s request. |
