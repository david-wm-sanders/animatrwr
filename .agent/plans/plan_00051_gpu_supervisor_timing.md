# GPU supervisor timing and stall diagnostics

**Status** — Future work · Direction approved

**Handover** — Start with diagnostics in the [Plan 36 harness](archive/plan_00036_gpu_benchmark_harness.md). During [Plan 20’s horse capture](plan_00020_extended_voxel_rigs.md#hind-leg-review), consecutive frame writes were 1.55 s apart and the [supervisor](../../tools/gpu-benchmark/supervise.py) reported a loop gap over 1 s. Recovery and the supervised retry passed. The cause remains unknown.

| Stage | Status |
| --- | --- |
| [1 · Identify delays](#1--identify-delays) | Next |
| [2 · Test a two-second tolerance](#2--test-a-two-second-tolerance) | Pending review |

## 1 — Identify delays

- [ ] Use a monotonic clock to measure loop intervals, event reads, `nvidia-smi` queries, log writes and sleep overruns. Record the last frame, phase and timing breakdown on failure. Keep unexplained time visible.
- [ ] Inject delays with a fake clock. Distinguish late wakeups, slow I/O, stale samples and stalled renderer progress.

## 2 — Test a two-second tolerance

- [ ] Raise only the loop-gap limit from 1 s to 2 s. Preserve 250 ms polling, [one-second query and freshness checks](../../tools/gpu-benchmark/telemetry.py), the 15 s progress timeout, VRAM limits and recovery checks.
- [ ] Verify a 1.55 s scheduling delay resumes with a fresh reading, longer gaps over 2 s stop, and memory violations still stop immediately on detection.

**Checkpoint A** — Review injected failures and a supervised capture. Confirm diagnostic overhead and the extra possible gap in memory monitoring are acceptable before adoption.
