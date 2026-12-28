# animatrwr — Agent guide

This Rust and Bevy workspace previews and renders Running With Rifles voxel characters. Start with the [workspace architecture](docs/architecture.md) or [voxel renderer](crates/bevy_voxel_anim/docs/render-architecture.md).

## Suggested next tasks

| Area | Where to resume |
| --- | --- |
| Rendering | Continue [00042 · Rescue renderer regression tests](.agent/plans/plan_00042_renderer_research_cleanup.md#stage-3--rescue-the-regression-suite). [00027 · Build availability](.agent/plans/plan_00027_point_cloud_render_strategies.md#26c--verify-and-review) is signed off. Ultra is explicit and Auto selects Low. Prefer Ultra for eligible interactive Auto views at promotion. See [00025 · capture](.agent/plans/plan_00025_compute_rasterisation.md#96c--verify-capture-and-export) and [00041 · smooth GPU-indirect fading and model-specific distances](.agent/plans/plan_00041_smooth_gpu_indirect_and_model_fades.md). Use [one cache slot](.agent/plans/plan_00025_compute_rasterisation.md#94f3c-results) for ordinary overlap and direct reads for mesh-only and deep controls. Keep [inline eight-key replay](.agent/plans/plan_00025_compute_rasterisation.md#94e3-results) as the performance baseline. Compare [128-tile CPU batching](.agent/plans/plan_00025_compute_rasterisation.md#94d6-results) with [rectangular capture and occupancy](.agent/plans/plan_00025_compute_rasterisation.md#d8d-results). Keep list-based rectangles as a control. Keep [32-slot bounded append](.agent/plans/plan_00025_compute_rasterisation.md#94d4-results) and [D.3 exact recovery](.agent/plans/plan_00025_compute_rasterisation.md#94d3-results). Retain [D.2 CPU lists and D.1 reference images](.agent/plans/plan_00025_compute_rasterisation.md#94d12-results). Keep the moving pane and two-ghost controls. Keep production ECS playback serial pending the [00018 crossover experiment](.agent/plans/plan_00018_voxel_rendering.md#find-the-ecs-crossover). Retain the [00025 · 8D rasteriser](.agent/plans/plan_00025_compute_rasterisation.md#8d-review-setup) and defer 8E above 10 million points. See [DX12 offset results](.agent/plans/plan_00025_compute_rasterisation.md#dx12-offset-results). Defer shared candidate caching. Keep [nearest-first Standard contours](.agent/plans/archive/plan_00038_subgroup_and_wave_research.md#7c-whole-view-results), the [Checkpoint C strategy](.agent/plans/archive/plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) and the portable control. Use [point ranges for gameplay](.agent/plans/plan_00025_compute_rasterisation.md#mixed-size-projection-results) and retain padded batches for homogeneous workloads. Use Standard as the primary research path, Enhanced for selective effects and Classic as fallback. Keep 2,048-point skinning jobs and packed B for small footprints on supported devices. Use the [GPU benchmark harness](.agent/plans/archive/plan_00036_gpu_benchmark_harness.md#review-log). Track the [separate DX12 GPU-counted failure](.agent/plans/plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity). |
| Agent workflow | [00023 · Stage 1](.agent/plans/plan_00023_agent_guidance.md#stage-1--map-existing-guidance) — Review guidance and handovers. |

Follow the user's current request. Refresh these links when priorities change or plans move.

## Working agreements

- Check Git status first and preserve unrelated edits. Treat installed game and Workshop files as read-only.
- Keep parsing and standalone discovery independent of Bevy. Keep the animation plugin independent of discovery and viewer UI. Preserve deterministic exports and the embedded viewer fallback.
- Prefer [typed errors with `thiserror`](docs/architecture.md#error-handling). Preserve causes and match variants for recovery. Keep `anyhow` confined to `hollowrwr`.
- Follow the [viewer guide](docs/viewer-development.md) for Enhanced Input, Feathers and `bsn!`. Route keys and widgets through the same actions. Update all Fluent locales and typed callers together. Keep terminal and CSV output in English.
- Read the relevant skill before [benchmarking](.agent/skills/benchmark-lab-bench/SKILL.md), [rendering](.agent/skills/photographrwr/SKILL.md), [authoring animations](.agent/skills/hand-author-rwr-animations/SKILL.md) or [cleaning build storage](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md).

## Verification

- Run focused tests from the workspace root. Rebuild after changing embedded assets, shaders or translations. Use release builds for timings.
- For deterministic rendering experiments, [compare capture hashes](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) against an approved manifest before restoring or regenerating historical frames. Measure performance separately.
- For wider changes run `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` and [both Clippy checks](README.md#rust-and-clippy-checks).
- **Leave interactive `cargo dev` checks to the user unless requested.** Give a short [visual or input checklist](README.md#rendering-checklist). Distinguish automated results from user observations.

## Plans and handover

- Check [active](.agent/plans/) and [archived](.agent/plans/archive/) plans. Increment the highest number across both for `.agent/plans/plan_NNNNN_descriptive_name.md`.
- Link stages from the progress table. Tick verified steps as you go. Record revision, commands, findings, limitations and decisions. Stop at agreed checkpoints. Ask before archiving and fix moved links.
- Keep prototypes in `experiments/`, rebuildable evidence in `target/` and user exports in `renders/`. Summarise results in tracked documents. Save requested durable evidence in `.agent/plans/ref/`.
- Commit and push only when authorised. Include plan updates, explicitly stage intended files under ignored `.agent/` and review the staged diff.
- Before implementation commits, review package versions and `Cargo.lock`. Discuss breaking changes. Documentation alone needs no version bump.
