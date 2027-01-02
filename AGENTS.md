# animatrwr — Agent guide

This Rust and Bevy workspace previews and renders Running With Rifles voxel characters. Start with the [workspace architecture](docs/architecture.md) or [voxel renderer](crates/bevy_rwr_anim/docs/render-architecture.md).

## Suggested next tasks

| Area | Where to resume |
| --- | --- |
| Conditional · Voxel visibility | [00034 · Stage 3H](.agent/plans/plan_00034_voxel_visibility_optimisation.md#3h--compare-tile-local-sample-planes) · Revisit sample storage only if profiling warrants it. |
| Later · Reusable renderer | [00043 · Renderer follow-ups](.agent/plans/plan_00043_voxel_renderer_follow_ups.md#handover) · Revisit API stability and layout support before considering publication. |

Follow the user's current request. Check the handover and review log against the working tree.

## Working agreements

- Check Git status first and preserve unrelated edits. Treat installed game and Workshop files as read-only.
- Before editing the [renderer](crates/bevy_animated_pointclouds/AGENTS.md), [voxel animation](crates/bevy_rwr_anim/AGENTS.md) or the [viewer](src/plugins/viewer/AGENTS.md), read the linked local guide. Read each applicable guide for changes crossing boundaries.
- Keep parsing and standalone discovery independent of Bevy. Keep the animation plugin independent of discovery and viewer UI. Preserve deterministic exports and the embedded viewer fallback.
- Prefer [typed errors with `thiserror`](docs/architecture.md#error-handling). Preserve causes and match variants for recovery. Keep `anyhow` confined to `hollowrwr`.
- Follow the [viewer guide](docs/viewer-development.md) for Enhanced Input, Feathers and `bsn!`. Route keys and widgets through the same actions. Update all Fluent locales and typed callers together. Keep terminal and CSV output in English.
- Read the relevant skill before [benchmarking](.agent/skills/benchmark-lab-bench/SKILL.md), [rendering](.agent/skills/photographrwr/SKILL.md), [authoring animations](.agent/skills/hand-author-rwr-animations/SKILL.md) or [cleaning build storage](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md).

## Verification

- Use the [verification matrix](README.md#verification-matrix) to choose focused tests, prerequisites and wider checks. Report skipped and ignored checks separately from passes.
- **Leave interactive `cargo dev` checks to the user unless requested.** Give a short [visual or input checklist](README.md#rendering-checklist). Distinguish automated results from user observations.

## Planning checklist

Use the [read-only helper](scripts/plans.py) from the workspace root when available. The same checklist works manually.

1. Run `python scripts/plans.py next` just before creation. Increment the highest ID across [active](.agent/plans/) and [archived](.agent/plans/archive/) plans, including ignored drafts. Use `.agent/plans/plan_NNNNN_descriptive_name.md`. Link stages from the progress table.
2. Tick verified steps as you go. Record revision, commands, results and decisions. Keep the handover current with where to resume, last verified evidence, pending review, next action and limits. Stop at agreed checkpoints.
3. Preview related moves together with `python scripts/plans.py preview-archive PATH [PATH ...]`. Review the diff, transfer open work and link back to evidence. Get explicit approval before moving files. Preserve the review log and refresh [priorities](#suggested-next-tasks).
4. Run `python scripts/plans.py check` before and after edits. Fix new link failures and review handover warnings. Existing findings are advisory.

## Research retirement checklist

1. Define the baseline, success criteria, retirement condition and smallest lasting regression check. Keep prototypes in `experiments/`, rebuildable outputs in `target/` and user exports in `renders/`.
2. Record inputs, commands and limitations in the plan. Save durable evidence in `.agent/plans/ref/`. [Compare approved hashes](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before regenerating captures. Measure performance separately.
3. Verify replacement coverage and get approval before removal. Preserve unresolved differences. Before a squash or branch deletion, check that needed revisions remain reachable. If necessary, propose an annotated tag and verify its remote target and restoration after approval.

## Git

- Commit and push only when authorised. Include plan updates, explicitly stage intended files under ignored `.agent/` and review the staged diff.
- Try `git merge --no-ff` for research-heavy branches so experimental commits remain reachable. Use `git log --first-parent` for a concise main history. Prefer squash merges when the combined commit preserves everything we need.
- Before implementation commits, review package versions and `Cargo.lock`. Discuss breaking changes. Documentation alone needs no version bump.
