# animatrwr — Agent guide

This Rust and Bevy workspace previews and renders Running With Rifles voxel characters. Start with the [workspace architecture](docs/architecture.md) or [voxel renderer](crates/bevy_voxel_anim/docs/render-architecture.md).

## Suggested next tasks

| Area | Where to resume |
| --- | --- |
| Rendering | See [00042 · Renderer cleanup](.agent/plans/archive/plan_00042_renderer_research_cleanup.md#stage-5-results) for retained checks and known discrepancies. Run GPU checks under the [GPU supervisor](.agent/plans/archive/plan_00036_gpu_benchmark_harness.md#review-log). Keep the two-ghost, moving-pane and surface comparisons. Use the [retirement inventory](.agent/plans/ref/plan_00042_renderer_inventory.md#stage-4b-retirements) for historical filters. [00027 · High and Ultra](.agent/plans/plan_00027_point_cloud_render_strategies.md#26c--verify-and-review) is signed off. See [00025 · capture](.agent/plans/plan_00025_compute_rasterisation.md#96c--verify-capture-and-export), [00041 · fading](.agent/plans/plan_00041_smooth_gpu_indirect_and_model_fades.md) and [00043 · Renderer follow-ups](.agent/plans/plan_00043_voxel_renderer_follow_ups.md). Keep production ECS playback serial until the [crossover study](.agent/plans/plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover). |
| Agent workflow | [00023 · Inventory public contracts](.agent/plans/plan_00023_agent_guidance.md#2b--inventory-public-contracts) and [00044 · Portable Bevy skill design](.agent/plans/plan_00044_bevy_application_architecture.md#stage-2--design-the-portable-skill). |

Follow the user's current request. Refresh these links when priorities change or plans move.

## Working agreements

- Check Git status first and preserve unrelated edits. Treat installed game and Workshop files as read-only.
- Before editing [voxel animation](crates/bevy_voxel_anim/AGENTS.md) or the [viewer](src/plugins/viewer/AGENTS.md), read the linked local guide. Read both for changes crossing that boundary.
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
