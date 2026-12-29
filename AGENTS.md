# animatrwr — Agent guide

This Rust and Bevy workspace previews and renders Running With Rifles voxel characters. Start with the [workspace architecture](docs/architecture.md) or [voxel renderer](crates/bevy_voxel_anim/docs/render-architecture.md).

## Suggested next tasks

| Area | Where to resume |
| --- | --- |
| Agent workflow | [00023 · Stage 6](.agent/plans/plan_00023_agent_guidance.md#stage-6--planning-maintenance) · Compare planning maintenance options before Checkpoint C. |
| Portable Bevy guide | [00044 · Stage 2](.agent/plans/plan_00044_bevy_application_architecture.md#handover) · Design the skill entry point. |
| Rendering | [00043 · Renderer follow-ups](.agent/plans/plan_00043_voxel_renderer_follow_ups.md#handover) · Deferred. DX12 GPU-counted submission remains unresolved. |

Follow the user's current request. Check the plan's handover and review log against the working tree. Refresh these links when the next task, review or plan location changes.

## Working agreements

- Check Git status first and preserve unrelated edits. Treat installed game and Workshop files as read-only.
- Before editing [voxel animation](crates/bevy_voxel_anim/AGENTS.md) or the [viewer](src/plugins/viewer/AGENTS.md), read the linked local guide. Read both for changes crossing that boundary.
- Keep parsing and standalone discovery independent of Bevy. Keep the animation plugin independent of discovery and viewer UI. Preserve deterministic exports and the embedded viewer fallback.
- Prefer [typed errors with `thiserror`](docs/architecture.md#error-handling). Preserve causes and match variants for recovery. Keep `anyhow` confined to `hollowrwr`.
- Follow the [viewer guide](docs/viewer-development.md) for Enhanced Input, Feathers and `bsn!`. Route keys and widgets through the same actions. Update all Fluent locales and typed callers together. Keep terminal and CSV output in English.
- Read the relevant skill before [benchmarking](.agent/skills/benchmark-lab-bench/SKILL.md), [rendering](.agent/skills/photographrwr/SKILL.md), [authoring animations](.agent/skills/hand-author-rwr-animations/SKILL.md) or [cleaning build storage](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md).

## Verification

- Use the [verification matrix](README.md#verification-matrix) to choose focused tests, prerequisites and wider checks. Report skipped and ignored checks separately from passes.
- For deterministic rendering experiments, [compare capture hashes](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) against an approved manifest before restoring or regenerating historical frames. Measure performance separately.
- **Leave interactive `cargo dev` checks to the user unless requested.** Give a short [visual or input checklist](README.md#rendering-checklist). Distinguish automated results from user observations.

## Plans and handover

- Check [active](.agent/plans/) and [archived](.agent/plans/archive/) plans. Increment the highest number across both for `.agent/plans/plan_NNNNN_descriptive_name.md`.
- Link stages from the progress table. Tick verified steps as you go. Record revision, commands, findings, limitations and decisions. Stop at agreed checkpoints. Ask before archiving and fix moved links.
- Keep prototypes in `experiments/`, rebuildable evidence in `target/` and user exports in `renders/`. Summarise results in tracked documents. Save requested durable evidence in `.agent/plans/ref/`.
- Commit and push only when authorised. Include plan updates, explicitly stage intended files under ignored `.agent/` and review the staged diff.
- Before implementation commits, review package versions and `Cargo.lock`. Discuss breaking changes. Documentation alone needs no version bump.
