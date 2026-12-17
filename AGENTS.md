# animatrwr — Agent guide

This Rust 2024 and Bevy 0.20 workspace previews, animates and renders Running With Rifles (RWR) voxel characters. The interactive viewer, LAB BENCH grid and headless Photographrwr exporter share the animation and rendering code.

## Suggested next tasks

| Priority | Where to resume |
| --- | --- |
| Current | [00022 · Stage 4](.agent/plans/plan_00022_fluent_readability.md#stage-4--editing-guide-and-verification) — Finish Fluent verification. The editing guide is complete. |
| Next rendering task | [00018 · 6D](.agent/plans/plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) — Compare CPU-built multi-draw indirect with direct draws, keeping compute skinning in both. |
| Proposed | [00014 · Stage 1](.agent/plans/plan_00014_headless_benchmarking.md#stage-1--establish-controls-and-share-windowless-startup) — Establish benchmark controls and share windowless startup. |
| Agent workflow | [00023 · Stage 1](.agent/plans/plan_00023_agent_guidance.md#stage-1--map-existing-guidance) — Explore a decision index, verification matrix and handover convention. |

Follow the user's current request. These links are suggestions, and each plan records its own scope and review checkpoints. Update the links when priorities change or a linked plan moves.

## Find your way around

- [README](README.md) covers installation, controls, CLI examples and plugin setup.
- [Viewer development](docs/viewer-development.md) covers input contexts, Feathers UI and typed Fluent messages.
- [Workspace migration](docs/workspace-migration.md) explains crate ownership and standalone plugin use.
- Check [active plans](.agent/plans/) and [archived investigations](.agent/plans/archive/) for prior decisions and measurements before repeating an experiment.

| Location | Responsibility |
| --- | --- |
| [Root application](src/) | CLI, package commands and startup |
| [Viewer](src/plugins/viewer/) | Selection, cameras, LAB BENCH, input, UI and F12 capture |
| [Photographrwr](src/plugins/photographrwr/) | Headless exports and capture code shared with the viewer |
| [rwr_data](crates/rwr_data/) | Engine-independent XML parsing, validation and data |
| [rwr_catalog](crates/rwr_catalog/) | Installation, package and Workshop discovery. The optional `bevy` feature adds asset loading integration. |
| [bevy_rwr_assets](crates/bevy_rwr_assets/) | Typed Bevy assets, loaders and skeleton preparation |
| [bevy_voxel_anim](crates/bevy_voxel_anim/) | Reusable playback, skinning, bounds and GPU voxel rendering |
| [hollowrwr](tools/hollowrwr/) | Offline model analysis and export of optimised copies |

## Preserve these boundaries

- Keep XML parsing and standalone discovery usable without Bevy. Keep the animation plugin usable without installation discovery or viewer UI.
- Route keys and widgets through the same Enhanced Input actions. Use Feathers and `bsn!` for viewer UI.
- Keep viewer text in [Fluent](assets/localizations/translations/). Update all locales and typed callers together. Keep terminal diagnostics and CSV output in English.
- Preserve deterministic headless sampling, shared rendering and the embedded fallback. Rebuild after editing embedded shaders, translations or assets.
- Treat installed game and Workshop files as read-only. Use local packages for experiments.

## Task-specific skills

Read the relevant skill before starting the corresponding workflow.

| Task | Skill |
| --- | --- |
| Compare release performance under matched conditions | [Benchmark LAB BENCH](.agent/skills/benchmark-lab-bench/SKILL.md) |
| Render poses, sequences and reference images | [Photographrwr](.agent/skills/photographrwr/SKILL.md) |
| Hand-write animation XML on an unchanged rig | [Hand-author RWR animations](.agent/skills/hand-author-rwr-animations/SKILL.md) |
| Inspect or reclaim build storage while keeping builds fast | [Smart Cargo target cleaning](.agent/skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md) |

## Development and verification

Run commands from the workspace root. [Cargo aliases](.cargo/config.toml) provide `cargo dev` for the dynamically linked viewer and `cargo rel` for release. Put application arguments after `--`.

**Leave interactive `cargo dev` checks to the user unless requested.** Give the user a short checklist for any visual or input behaviour that still needs review. Distinguish automated results from user observations.

Start with focused package tests. For wider changes, use the [workspace lint policy](README.md#rust-and-clippy-checks) and the relevant checks below.

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
```

The separate catalogue check covers discovery without Bevy. See the [rendering checklist](README.md#rendering-checklist) for installed content and fallback checks. Use release builds for timing comparisons.

## Plans and evidence

- Use `.agent/plans/plan_NNNNN_descriptive_name.md`. Increment the highest five-digit number across active and archived plans. Keep leading zeroes.
- Link stages from the progress table. Tick verified steps as you go. Record the revision, commands, findings, limitations and decisions in the plan.
- Stop at agreed checkpoints. Ask before archiving a plan under `.agent/plans/archive/` and fix links when moving it.
- Keep prototypes and scratch packages in `experiments/`, rebuildable captures and measurements in `target/`, and user exports in `renders/` unless directed elsewhere.
- Summarise results in tracked documents. Keep selected durable evidence in `.agent/plans/ref/` when requested. Local experiment and build paths may disappear.

## Git and releases

- Check the working tree first and preserve unrelated edits. Commit and push only when authorised. Include relevant plan updates with the work.
- Git ignores `.agent/`. Explicitly stage intended new plans, skills and references by path. Review the staged diff for generated files.
- Before an implementation commit, review affected package versions and keep `Cargo.lock` consistent. Discuss breaking changes. Documentation-only changes need no version bump.
