# animatrwr — Agent guidance and development workflow

**Status** — Archived 29 December 2026 · Complete · [Checkpoint D approved](#checkpoint-d-review) on 29 December 2026

Can a fresh agent explain a past decision, choose appropriate checks and resume work at the right checkpoint without reading an entire investigation? Keep [AGENTS.md](../../../AGENTS.md) short enough to scan before starting a task.

## Handover

- **Outcome** — All seven stages complete. The [root guide](../../../AGENTS.md) links to the adopted guidance.
- **Last verified** — [Adoption trials](#stage-7-results) on `9a42f33` with the documentation changes.
- **Review** — All checkpoints and archiving approved. The portable guide is complete in [Plan 44](plan_00044_bevy_application_architecture.md#handover).
- **Follow-up** — [Plan 45](plan_00045_planning_helper.md#handover) records adoption of the read-only helper and the deferred native POSIX check.
- **Known issue** — [Historical replay](#recovery-gaps) still depends on local inputs.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Map existing guidance](#stage-1--map-existing-guidance) | [Complete](#stage-1-results) · Checkpoint A approved |
| 2 | [Architectural decision references](#stage-2--architectural-decision-references) | Complete · [2A](#2a-results) · [2B](#2b-results) · [2C](#2c-results) |
| 3 | [Verification matrix](#stage-3--verification-matrix) | [Complete](#stage-3-results) |
| 4 | [Handover convention](#stage-4--handover-convention) | [Complete](#stage-4-results) · [Checkpoint B approved](#checkpoint-b-review) |
| 5 | [Research lifecycle](#stage-5--research-lifecycle) | [Complete](#stage-5-results) |
| 6 | [Planning maintenance](#stage-6--planning-maintenance) | [Complete](#stage-6-results) · [Checkpoint C approved](#checkpoint-c-review) |
| 7 | [Trial and adoption](#stage-7--trial-and-adoption) | [Complete](#stage-7-results) · [Checkpoint D approved](#checkpoint-d-review) |

## Where guidance belongs

| Home | Owns |
| --- | --- |
| Personal Zed instructions | Personal preferences, communication and general Git conventions. Leave these outside the repository. |
| [Root guide](../../../AGENTS.md) | Project orientation, working agreements and short links to current work. |
| Local `AGENTS.md` | Where to start in this directory, constraints easy to miss, first checks and links to the owning documentation. |
| Crate Rustdoc | Supported entry points, public types, ordering guarantees and usage examples. Keep private implementation details in the source. |
| [Workspace architecture](../../../docs/architecture.md), [renderer architecture](../../../crates/bevy_voxel_anim/docs/render-architecture.md) and [viewer guide](../../../docs/viewer-development.md) | Current behaviour, boundaries and reasons for project-specific choices. |
| [Skills](../../skills/) | Repeatable procedures, prerequisites, safety checks and recovery. |
| [Plans](../) and [archive](./) | Next steps, review decisions, experiments, evidence and superseded approaches. |
| [Plan 44 · Portable Bevy guide](plan_00044_bevy_application_architecture.md) | Patterns another Cargo workspace can use without this repository. Keep the mapping to animatrwr source in the plan. |

Use [Plan 44's templates](plan_00044_bevy_application_architecture.md#portable-agent-templates) to generalise what proves useful here. Keep each fact in one place. When an API changes, update its Rustdoc and verify the links from local guidance. When a decision changes, update its rationale and evidence. Keep current priorities out of local guides.

## Stage 1 — Map existing guidance

- [x] Inventory the homes above, [README](../../../README.md#development), [workspace migration guide](../../../docs/workspace-migration.md) and [settings guidance](../../../docs/viewer-development.md#maintain-viewer-settings). Mark duplicated instructions, missing links and stale claims about features or defaults.
- [x] Try four lookups using tracked files alone. Why is hollowing offline? Which checks cover package discovery? Where should the CPU pose crossover study resume? How do a shortcut and a translated Feathers button change one setting? Record the first useful destination, links followed and any ambiguity for each.
- [x] Trace a retired renderer command through the [inventory](../ref/plan_00042_renderer_inventory.md) to its tagged source. Distinguish evidence available in a fresh clone from a local archive, installed game content or a rebuildable capture.
- [x] Choose a home for each kind of information. Keep personal preferences in Zed, project orientation in the root guide, procedures in skills and evidence in plans. Ensure a fresh checkout can follow the links without ignored experiment files.

### Stage 1 results

**Baseline.** Inspected the committed guide, README, four documentation pages and four skill entry points at `a6b3e48`. A read-only scan of their 264 relative Markdown links found all target files or tracked directories and Markdown heading anchors. It used `git ls-tree -r --name-only HEAD` and `git show HEAD:<path>`, excluding external URLs. This checks navigation only. It cannot detect obsolete instructions.

#### Four lookup trials

Start at the [root guide](../../../AGENTS.md). The paths below record the useful stops, including searches where the next link was missing. Repeat these lookups in Stage 7.

| Question | Route and finding | Friction to address |
| --- | --- | --- |
| Why offline hollowing? | [Workspace architecture](../../../docs/architecture.md#from-packages-to-characters) → [tool](../../../tools/hollowrwr/README.md). Searching archived plans found [the comparison](plan_00018_voxel_rendering.md#pre-stage-6--retire-runtime-hollowing). Six-face filtering changed six of eight views. The conservative filter saved only 1.48% of points. Keeping full detail also preserves the source for editing. | The first page explains ownership but omits the trade-off. Link directly to the measurements. The [migration guide](../../../docs/workspace-migration.md#migrate-to-full-detail-rendering) already covers the API change. |
| Which discovery checks? | [README checks](../../../README.md#rust-and-clippy-checks) → [installed smoke test](../../../README.md#rendering-checklist). [Migration](../../../docs/workspace-migration.md#migrate-to-multiple-roots) and the [manifest](../../../crates/rwr_catalog/Cargo.toml) explain the two configurations. Run `cargo test --locked -p rwr_catalog --no-default-features` and `cargo test --locked -p rwr_catalog --features bevy` separately. | The README lists standalone Clippy and the installed test. The two focused suites are easy to miss. Put both in the verification matrix and label the extra installed-content check. |
| Where does parallel playback resume? | [Suggested tasks](../../../AGENTS.md#suggested-next-tasks) → [Plan 43 Stage 2](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) → [serial decision](plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation). Test 274, 512 and 1,024 evaluated actors in full ECS frames. | The direct link works. Preserve it when shortening the rendering row. The standalone 500-actor result does not establish a production threshold. |
| How does C change a saved preference? | [Add a control](../../../docs/viewer-development.md#add-a-control) → [input](../../../src/plugins/viewer/input.rs) → [translated state](../../../src/plugins/viewer/ui/tools/presentation.rs). Following `Remember::BoneColours` leads to [autosave](../../../src/plugins/viewer/settings/autosave.rs). | The control example ends at the component change. Link the immediate-save route beside the settings draft route. [Plan 44](plan_00044_bevy_application_architecture.md#two-interaction-traces) records why they differ. |

#### Ownership and recovery

- **Keep the existing pages.** The README and renderer guide both describe profile selection. Let the README own user flags and the renderer page own eligibility, fallback and implementation. The workspace page owns crate boundaries and error policy. Keep upgrade recipes in migration. Add brief evidence links where a decision is hard to reconstruct.
- **Shorten the entry point.** The rendering row mixes past sign-offs, retained fixtures and future work. Keep only current destinations and stop conditions there. Keep the full history in plans, GPU supervision in the benchmark skill and capture comparison in the cleaning skill. The photography and hand-authoring skills already separate export from animation editing.
- **Correct a stale claim during adoption.** The [viewer introduction](../../../docs/viewer-development.md) counts four workspace libraries. The [manifest](../../../Cargo.toml) now lists five members under `crates/`, including `bevy_msaa_oit`. Describe which layer owns UI dependencies without a hard-coded count. The reader also needs a distinction between optional offline probes and built-in rendering paths.
- **Retired command trial.** [Plan 42's inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements) → [Plan 18's original workload](plan_00018_voxel_rendering.md#playback-and-renderer-results). `git grep -n "fn profile_pose_scale" HEAD -- crates` found no implementation. The same search at `renderer-research-8a0f4b2` found the ignored function in `strategy.rs` at line 478. Verified the tag resolves to `8a0f4b2`. The [retained pose tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/poses.rs) include `profile_pose_slices`, a different workload.
- **Recovery limit.** A normal checkout provides the inventory, [results CSV](../ref/plan_00018_pose_scale.csv) and current tests. A clone without the historical tag can fetch it explicitly with `git fetch origin tag renderer-research-8a0f4b2`. Source lookup needs neither a local ZIP nor `target/`. Replaying the retired comparison requires the matching workload, GPU and supervisor. No benchmark or interactive test ran during this audit.

**Checkpoint A approved** — Adopt the [ownership table](#where-guidance-belongs), keep root priorities short and put the verification matrix beside the README development commands. Keep decisions in the relevant architecture pages and detailed handovers in active plans. Use the viewer guide for the concrete control trace and Plan 44 for the portable pattern. Defer automation to Stage 6.

## Stage 2 — Architectural decision references

### 2A — Trial local agent guides

Start with the most useful idea from the [workspace architecture advice](https://gist.github.com/david-wm-sanders/348ea67d44fc111f45d053b4c336bfc4). Give a contributor working deep in a subsystem a short path to its owner, contracts and tests. Scope by responsibility even when a directory shares a Cargo package with other features.

| Order and proposed file | What the local guide should answer | Trial task |
| --- | --- | --- |
| 1 · `crates/bevy_voxel_anim/AGENTS.md` | Playback versus rendering, schedule and CPU/GPU layout constraints, focused tests and when to use the GPU supervisor. Link [Rustdoc source](../../../crates/bevy_voxel_anim/src/lib.rs) and [render architecture](../../../crates/bevy_voxel_anim/docs/render-architecture.md). | Where can a host read a finished pose without installing the renderer, and which check would catch an ordering regression? |
| 2 · `src/plugins/viewer/AGENTS.md` | Input ownership, Feathers and `bsn!`, typed translations, draft versus autosave, and user-owned interactive checks. Link the [viewer guide](../../../docs/viewer-development.md). | Trace C and the colour button to a saved preference. Identify the tests for a disabled click and simultaneous key and button activation. |
| Conditional · `crates/bevy_msaa_oit/AGENTS.md` | Consider only if the [existing crate entry point](../../../crates/bevy_msaa_oit/src/lib.rs) leaves recurring questions about participation, sample ownership or diagnostics. | Can a contributor find the registration requirements and distinguish supported from experimental APIs without an extra guide? |

- [x] Before adding files, run the first two lookups from the root and record the baseline at a named revision. Record the documents and source files opened, approximate lines read including instructions, unnecessary detours and any missing owner, consumer, ordering constraint or test.
- [x] Draft the first two guides in order. Aim for 40–70 lines or fewer. Include a small module map, local invariants, focused commands with their working directory and escalation conditions. Link shared rules, skills and API documentation. Avoid repeating the root agreement or plan status.
- [x] Check instruction discovery in fresh Codex and Zed sessions where available, starting at the repository root and inside each trial directory. Record which instructions actually arrive, whether a sibling guide leaks into scope and whether an explicit link is needed. Give root-started agents a reliable route to the applicable guide even when automatic loading varies.
- [x] Repeat the same tasks with the guides. Count the full reading cost including the guide itself. Keep a guide only if it shortens a correct lookup or prevents a concrete mistake. Record unavailable environments and distinguish a manual walkthrough from a fresh-session test.

**Acceptance** — Both tasks reach the right owner, downstream effects and smallest meaningful check. Treat files and lines read as rough indicators. Never cap the search when a dependency or consumer still needs checking.

#### 2A baseline · `941a55d`

Manual lookups from the workspace root. Count the whole root guide (35 lines), then the selected passages below, including blank lines. Count each file once per task. Exclude search results and the separate guide-writing review. These are reading estimates.

- **Playback · 8 files, about 352 lines.** From the root, read the renderer introduction (1–16), `examples/playback.rs` and [migration](../../../docs/workspace-migration.md#schedule-character-systems) (281–292). In the animation crate check `src/lib.rs` (1–13, 113–130), `src/schedule.rs` (32–60), `src/plugin_tests.rs` (18–77, 133–157, 216–242) and `tests/playback.rs` (45–99). The renderer introduction and the no-render-state test were detours. The example reads after an update. Finding an in-schedule consumer required the integration test.
- **Colour toggle · 10 files, about 512 lines.** From the root, read [viewer development](../../../docs/viewer-development.md) (1–26, 28–45, 55–64). Under the viewer, follow `input.rs` (162, 313–371, 505, 584–647, 681–770), `ui/tools/layout.rs` (143), `ui/tools.rs` (262–270), `ui/tools/presentation.rs` (131–144) and `settings/autosave.rs` (84–133). Check `tests.rs` (744–811), `ui/tools/tests.rs` (130–149) and `ui/tools/menu/settings/tests.rs` (455–500). The draft editor was a detour. The input tests inject messages, so they alone cannot establish widget disabling or persistence across restarts.

#### 2A results

**Keep both guides.** Repeated the manual lookups from the root, counting all 36 root lines and the full local guide. A Python line count compared the passages in `git show 941a55d:<path>` with the working tree. Familiarity can shorten a repeat lookup. These figures describe two routes, without measuring agent speed or accuracy.

| Task | Before | With guide | Route changes from the baseline above |
| --- | --- | --- | --- |
| [Playback](../../../crates/bevy_voxel_anim/AGENTS.md) | 8 files · 352 lines | 6 files · 205 lines | Read the 29-line guide, `src/lib.rs` (113–130), schedule, `src/plugin_tests.rs` (133–157, 230–242) and the same integration test. |
| [Colour toggle](../../../src/plugins/viewer/AGENTS.md) | 10 files · 512 lines | 10 files · 421 lines | Use the 28-line guide in place of the general viewer page. Narrow `input.rs` to 162, 330–370, 505, 631–646 and 681–770. Keep all other source and test checks. |

- **Playback.** Install `VoxelPlaybackPlugin` after `MinimalPlugins` and `AssetPlugin`. Read the root's `SkeletonData` and completion messages in `Update` after `VoxelAnimSet::Animate`. The [standalone trace](../../../crates/bevy_voxel_anim/src/plugin_tests.rs) checks the result after each update. The [ordering regression](../../../crates/bevy_voxel_anim/tests/playback.rs) observes the pose inside `DebugDraw` with the full plugin. Neither test installs a standalone in-schedule reader.
- **Viewer.** C and an enabled button feed one action. Collection deduplicates and revalidation precedes `toggle_colours`. Only a deliberate toggle queues `Remember::BoneColours`. The input tests cover merged edges and unavailable requests. The focus test checks `InteractionDisabled` when hidden. The [settings test](../../../src/plugins/viewer/ui/tools/menu/settings/tests.rs) verifies the saved choice after restart. The disabled observer filter was checked in source.
- **Checks.** Ran the [animation commands](../../../crates/bevy_voxel_anim/AGENTS.md#first-checks-from-the-workspace-root) and [viewer commands](../../../src/plugins/viewer/AGENTS.md#first-checks-from-the-workspace-root) from the root. Three animation and four viewer tests passed. No GPU or interactive checks were needed.
- **Discovery.** Ran Zed's bundled Codex CLI 0.177.4 in four fresh processes using `codex debug prompt-input`. All included the root guide. The animation and viewer directories each included only their own additional guide. The root and `crates/bevy_msaa_oit` included neither. Keep the [explicit root links](../../../AGENTS.md#working-agreements) for root-started tasks. This checked generated prompt content. A fresh interactive Zed session remains unverified.
- **No OIT guide.** The [crate entry point](../../../crates/bevy_msaa_oit/src/lib.rs) already identifies camera and mesh opt-in, host-owned four-sample HDR setup, diagnostics after `PostUpdate` and the experimental provider boundary.

### 2B — Inventory public contracts

Use [Plan 30's playback split](plan_00030_voxel_anim_subplugins.md) as the first case. A plugin installs behaviour. Its host also needs a documented way to configure, control and observe that behaviour.

- [x] Audit [crate exports](../../../crates/bevy_voxel_anim/src/lib.rs) and the prelude. Add a compact Rustdoc inventory where coverage is missing. Group by plugin entry points and prerequisites, spawn helpers, components and resources, messages and events, schedule sets, errors and diagnostics. Link the defining items and a small consumer example. Identify the private implementation boundary.
- [x] Trace one contract both ways. Follow `AnimationFinished` from [playback](../../../crates/bevy_voxel_anim/src/animation.rs) through [schedule ordering](../../../crates/bevy_voxel_anim/src/schedule.rs) to the [viewer tests](../../../src/plugins/viewer/tests.rs). Record who writes, who reads, in which schedule, when deferred changes become visible and what happens on repeated updates. Contrast buffered messages with [widget activation observers](../../../src/plugins/viewer/ui/tools.rs).
- [x] For changes crossing a crate boundary, inspect relevant manifests, feature gates, reverse dependencies and actual consumers. Separate runtime edges from dev-dependencies. Include examples and downstream tests when changing a public type or ordering guarantee.
- [x] Check Rustdoc links and examples. Flag accidental exposure or missing extension points for separate review. This documentation trial does not change visibility, move types into a shared crate or restructure plugins.

#### 2B results

**Public entry points · based on `4f41bdd`.** The [crate overview](../../../crates/bevy_voxel_anim/src/lib.rs) now maps host tasks to public APIs. The prelude covers common playback and asset types. Import `AnimationFinished` from the prelude or [components](../../../crates/bevy_voxel_anim/src/components.rs). Specialised render and capture types live at the crate root. Both plugin choices use the same playback contract. The render plugin, preparation systems and evaluator remain private.

**Completion from producer to consumer**

1. `VoxelPlaybackPlugin` registers the message. In `Update`, the [chained sets](../../../crates/bevy_voxel_anim/src/schedule.rs) apply deferred spawn commands between dependent phases. A root queued in `Configure` can receive its player and skeleton in `Prepare` and animate that update if the assets are ready. A pending root can span updates. Terminal failure publishes [`VoxelSpawnFailed`](../../../crates/bevy_voxel_anim/src/spawn.rs) on the same root.
2. [`animate_skeletons`](../../../crates/bevy_voxel_anim/src/animation.rs) evaluates the active player and writes a buffered message with the root and clip name when a one-shot stops at either endpoint. Paused updates, loop wraps and outgoing blends emit no further completion for that stop.
3. The [consumer example](../../../crates/bevy_voxel_anim/src/components.rs) orders a `MessageReader` after `Animate`. A new [standalone regression](../../../crates/bevy_voxel_anim/tests/playback.rs) checks the final arm tip during the spawn update and checks the same reader again next update. The [viewer tests](../../../src/plugins/viewer/tests.rs) use message cursors to check single completion and loop behaviour across grid changes. The live [Replay label](../../../src/plugins/viewer/ui/tools/presentation.rs) instead inspects the player and clip.
4. Compare [toolbar activation](../../../src/plugins/viewer/ui/tools.rs). An `On<Activate>` observer runs when the widget event is triggered. It filters disabled tools, then writes a separate buffered `Control` message for [input staging](../../../src/plugins/viewer/input.rs).

**Boundary review.** `cargo tree --locked --depth 1` with `-i bevy_voxel_anim` and `-p bevy_voxel_anim` identified [animatrwr](../../../Cargo.toml) as the only reverse workspace dependency. The [crate manifest](../../../crates/bevy_voxel_anim/Cargo.toml) includes Bevy rendering at build time even for playback-only hosts. OIT, the GPU harness and shader trial tools are dev-dependencies. The app forwards `visibility-probe` for offline examples. [Live diagnostics](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/mod.rs) remain available by default.

**Separate review.** [Shared-buffer tests](../../../tests/shared_index_buffer.rs) and [photography tests](../../../src/plugins/viewer/photo.rs) inspect `BillboardBuffers` and `VoxelBindGroups`. Consider whether narrower diagnostics could serve those consumers before changing visibility. No missing playback extension point surfaced. The gap was an in-schedule regression test.

**Verification.** Ran the following from the workspace root. Both Rustdoc builds passed with broken links denied, all four doctests passed, the bundled example printed 20 samples and all 15 integration tests and two downstream checks passed.

```sh
cargo fmt --all --check
cargo doc --locked --no-deps -p bevy_voxel_anim
cargo doc --locked --no-deps -p bevy_voxel_anim --features visibility-probe
cargo test --locked -p bevy_voxel_anim --doc
cargo check --locked -p bevy_voxel_anim --examples
cargo run --locked -p bevy_voxel_anim --example playback
cargo test --locked -p bevy_voxel_anim --test playback
cargo test --locked -p animatrwr --lib -- core_spawns_one_draw_and_reports_completion_once_without_viewer loop_mode_wraps_without_completion_and_carries_through_the_grid
cargo clippy --locked -p bevy_voxel_anim --lib --test playback --examples -- -D warnings
```

**Lint follow-up.** Focused strict Clippy passed. The all-target run flagged [20 unit-test diagnostics](#restore-strict-clippy-for-the-animation-crate), resolved after Checkpoint D.

### 2C — Explain decisions

Extend the relevant architecture page only where it lacks a useful explanation. Link from the README or root guide if discovery is difficult. Keep a decision beside the subsystem it explains.

- [x] Trial offline hollowing as an adopted decision and the [parallel ECS crossover](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) as deferred work. Include scope, status, rationale, principal trade-off, evidence and a reason to revisit it.
- [x] Check each claim against current code and the relevant plan. Label defaults, optional implementations, experiments and deferred designs explicitly.
- [x] Link to the precise decision or measurement. Keep timing tables, rejected alternatives and full histories in the originating plan.

| Candidate question | Evidence to review |
| --- | --- |
| Why share an index buffer and pack voxel points into eight bytes? | [Shared index buffer](plan_00018_voxel_rendering.md#pre-stage-5--make-the-shared-index-buffer-permanent) and [point records](plan_00018_voxel_rendering.md#stage-5--compact-point-records) |
| How does a shared GPU pose buffer accommodate independently animated characters? | [Pose storage](plan_00018_voxel_rendering.md#d2--one-shared-pose-buffer) and [character table](plan_00018_voxel_rendering.md#6c4d--compare-and-decide) |
| Why optimise a copy of a model outside the viewer? | [hollowrwr ownership](plan_00019_hollowrwr.md#scope-and-ownership) |
| Why does local transport use a 150°–175° range by default? | [Rotation decision](plan_00017_forearm_rotation_continuity.md#local-transport-angle-range) |
| How could larger rigs retain the existing point format? | [Deferred 17- and 32-matrix tables](../plan_00020_extended_voxel_rigs.md) |
| Why does an available Ultra renderer still need explicit selection? | [Plan 27 · Review 2.6](../plan_00027_point_cloud_render_strategies.md#26c--verify-and-review) |
| Why separate a preview, launch flags and saved settings? | [Settings workflow](../../../docs/viewer-development.md#maintain-viewer-settings) and [Plan 40](plan_00040_viewer_settings.md) |

**Acceptance** — A reader can trace an adopted choice to evidence and distinguish it from an unimplemented proposal. Each entry explains when the decision might change.

#### 2C results

- **Adopted · [Offline hollowing](../../../docs/architecture.md#why-hollowing-stays-offline).** The [loader](../../../crates/bevy_rwr_assets/src/model.rs) supplies bound points, the [cache](../../../crates/bevy_voxel_anim/src/cache.rs) allocates the complete slice by asset ID and the [offline tool](../../../tools/hollowrwr/src/main.rs) owns filter selection. The [LAB BENCH comparison](../../../README.md#benchmark-lab-bench) now links to the decision.
- **Deferred · [Parallel ECS playback](../../../crates/bevy_voxel_anim/docs/render-architecture.md#why-pose-evaluation-stays-serial).** Checked the [scheduled evaluator](../../../crates/bevy_voxel_anim/src/schedule.rs) and its [test-only alternative](../../../crates/bevy_voxel_anim/src/animation.rs). The [grid pairs](../ref/plan_00018_pose_grid_c.csv) and [standalone results](../ref/plan_00018_pose_scale.csv) address different workloads. [Plan 43](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) owns the threshold experiment.

Reviewed tracked evidence at `6008fd9` using `rg` and `Import-Csv`. A Python check resolved 323 local Markdown links and anchors across the five edited documents and both local guides. `git diff --check` passed. No new captures or timings.

Keep each decision beside the behaviour it explains, link to the original comparison and state what evidence would justify revisiting it.

## Stage 3 — Verification matrix

Put the matrix beside the [README development commands](../../../README.md#development). Link to it from the root guide. Local guides can name the first useful filter and explain when to widen the checks.

### Choose the smallest meaningful check

| Level | What it proves | Example |
| --- | --- | --- |
| Pure Rust | Calculations, validation and state transitions work on ordinary inputs without an ECS app. | [Fade range validation and interpolation](../../../crates/bevy_voxel_anim/src/proximity.rs), including invalid values and endpoints |
| Schedule-driven Bevy | Registration, queries, message delivery, focus and order produce the expected state across updates. | [Viewer input tests](../../../src/plugins/viewer/tests.rs) and [plugin tests](../../../crates/bevy_voxel_anim/src/plugin_tests.rs) |
| Supervised GPU | Device, shader, layout and pixel behaviour agree with the reference. | [Capture comparisons](../../skills/benchmark-lab-bench/SKILL.md#compare-deterministic-captures) and recovery checks |

- [x] Prefer small pure functions when the rule is independent of the world. Keep queries, change detection, resource mutation and dispatch in systems. Preserve integration checks for behaviour that depends on scheduling. Avoid extracting trivial wrappers solely for tests.
- [x] Start with `cargo check --locked -p <package>` and the relevant `cargo test --locked -p <package> --lib <filter>` where applicable. Confirm the filter ran the intended tests. Add integration targets, feature combinations, consumers and workspace checks when the change crosses boundaries. Public APIs, shared dependencies, schedule contracts and GPU layouts warrant broader verification.
- [x] Trace each row to a real command, test or skill. Identify prerequisites such as installed RWR content, a graphics adapter, FFmpeg or a visible window.
- [x] Separate focused checks during development from wider workspace checks before handover. Link to existing commands and procedures where possible.
- [x] Mark who performs each manual check. Leave interactive `cargo dev` review to the user unless requested. Record skipped and ignored checks separately from passes.
- [x] Trace one deterministic change through [hash-first comparison](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). Match inputs and metadata before comparing hashes. Regenerate a reference only when needed to diagnose a difference.
- [x] Route GPU work through the [supervisor](plan_00036_gpu_benchmark_harness.md#review-log). Distinguish CPU-only tests, headless GPU checks, calibrated timing workloads and windowed review. Record adapter, backend, memory recovery and any stopped run.
- [x] Use [Plan 42's results](plan_00042_renderer_research_cleanup.md#stage-5-results) to trial reporting known failures. Preserve the failing assertion, original evidence and comparison revision. Separate reproduced failures, new failures, skipped checks and successful runs.

**Acceptance** — A contributor can identify a useful first check, conditions for wider checks and anything that must be verified manually. A documentation edit should not trigger a benchmark.

### Stage 3 results

The [README matrix](../../../README.md#verification-matrix) owns the commands. The [root guide](../../../AGENTS.md#verification) points there. Tested the routes below on `fbfbf5c` with documentation edits. `cargo check --locked -p rwr_data` passed. Counts are per invocation because filters overlap.

| CPU check | Passed | Ignored |
| --- | ---: | --- |
| [XML validation](../../../crates/rwr_data/tests/validation.rs) | 11 | 0 |
| Catalogue without default features | 21 | 3 installed-content checks |
| Catalogue with Bevy | 28 | Same 3 |
| Viewer `i18n ui::tools ui::search` | 82 | Installed switch cycles and GPU opacity resize |
| Viewer `settings::` | 39 | 0 |
| Fade maths / playback integration / point layout | 2 / 15 / 1 | 0 |

**Deterministic comparison.** Ran `python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -p test_captures.py -k ".CaptureTests." -v`. All ten [disposable fixture tests](../../skills/smart-cargo-target-dir-cleaning-strategy/tests/test_captures.py) passed. Four matching RGBA files needed no originals. Changing only `vulkan/1.rgba` left three matches. Replaying that case with the original bytes verified the reference while the changed candidate still failed. A different backend, sample count or model input invalidated the comparison even with identical output bytes.

**Known failure reporting trial · historical evidence only.** [Plan 42 Stage 5](plan_00042_renderer_research_cleanup.md#stage-5-results) at `c4c7e11` recorded 74 passes, two reproduced failures and no new failures on an RTX 5070 Ti, driver 617.42. All 38 supervised processes per backend recovered. [`scheduled_opaque_parity`](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) requires `assert_eq!(mismatches, 0, "opaque renderer comparisons failed")`. Medium matched High. Trial differed from Medium by one encoded level on Vulkan and DX12. All six cases per backend matched [Stage 3T at `98b1ae0`](plan_00042_renderer_research_cleanup.md#stage-3t--surface-review-controls). Keep the assertion and references intact. The historical 266-model ordering replay was deferred on the 274-model roster.

**Scope.** Used `--ignored --list` to confirm opt-in filters. Checked 342 local links and anchors in the README, agent guides, architecture pages and this plan. `git diff --check` passed. No installed-content, GPU, FFmpeg, interactive or timing runs were needed for these documentation changes. The [Stage 2B lint findings](#restore-strict-clippy-for-the-animation-crate) were deferred at this stage.

## Stage 4 — Handover convention

Keep one short priority link per area in the [suggested tasks table](../../../AGENTS.md#suggested-next-tasks). Trial a small block near the top of each active plan using this plan and [Plan 44](plan_00044_bevy_application_architecture.md#handover) as examples.

- [x] Reconstruct a past handover at [Fluent Stage 4](plan_00022_fluent_readability.md#stage-4--editing-guide-and-verification). Then try [Plan 43](../plan_00043_voxel_renderer_follow_ups.md#handover) where a deferred experiment and an unresolved failure have different priorities.

| Field | What the next agent needs |
| --- | --- |
| Active work | A link to the exact stage and first unchecked task |
| Last verified milestone | A revision and link to evidence already recorded in the plan |
| Awaiting review | The outstanding user check or decision, if any |
| Suggested next action | One concrete task and the next stop condition |
| Known issues | Reproducible limitations and links to the evidence, when relevant |

- [x] Define update triggers. Consider checkpoint decisions, changes of priority, completion and archiving. Keep routine task ticks in the plan.
- [x] Use the archive moves at `bdd522d` to check inbound links, links inside moved files, transferred tasks and removal of completed priorities. Preserve historical review logs.
- [x] Decide how to resolve stale summaries. Check the latest user direction, the plan's review log and the actual repository state before resuming work.

### Maintaining a handover

Update the block when a milestone passes, a blocker appears or clears, a review changes direction, work pauses or the plan closes. Keep routine ticks and measurements in the stage. Change the root table only when the next task, review or destination changes.

On resuming, check the latest user direction, review log, `git status --short --branch`, current diff and relevant source. Correct a stale summary from that evidence. Distinguish what was approved from what shipped. Ask when a conflict changes scope or authorisation.

Before archiving, record the decision and transfer unresolved tasks to an active plan with links back to evidence. After approval, move the plan, remove completed priorities and check incoming and outgoing links including headings. Preserve historical review logs. Old unchecked tasks alone do not reopen work.

### Stage 4 results

The [root guide](../../../AGENTS.md#suggested-next-tasks) now distinguishes three states with one link per area. This plan awaits review, [Plan 44](plan_00044_bevy_application_architecture.md#handover) can start Stage 2 and [Plan 43](../plan_00043_voxel_renderer_follow_ups.md#handover) is deferred.

- **Fluent at `1390d8b`.** Compared `git show` snapshots at `66e859e`, `1390d8b` and `41263bf`. The [automated checks](plan_00022_fluent_readability.md#stage-4-results--based-on-cc9701d) had passed. The next action was a user check of live language switching in English at normal size and expanded `en-XA` at 800 × 600, then a stop at Checkpoint B. The earlier smoke check did not cover both sizes. The [archived review log](plan_00022_fluent_readability.md#review-log) records the subsequent sign-off.
- **Renderer at `1b0bb18`.** If resumed, first investigate the [DX12 GPU-counted moving-grid failure](../plan_00043_voxel_renderer_follow_ups.md#stage-1--qualify-billboard-rendering). High uses CPU-counted submission. Keep playback serial. [512 actors](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) is a proposed test point. No GPU runs were needed for this handover.

**Archive audit.** Compared tracked Markdown on both sides of `git diff -M --name-status bdd522d^ bdd522d`. Incoming relative links to Plans 18 and 42 went from 169 in 22 files to 177 in 23 files. All 177 destinations and headings resolved. No links retained the old paths. The [Plan 42 review log](plan_00042_renderer_research_cleanup.md#review-log) survived unchanged. [Plan 18](plan_00018_voxel_rendering.md#review-log) transferred its open production decision to [Plan 43 Stage 6](../plan_00043_voxel_renderer_follow_ups.md#stage-6--verify-and-decide).

The moved files contained 1,135 relative links including self-links. The move introduced no new broken destinations. Both snapshots had 190 local evidence links outside Git and three Plan 18 links to the retired `character-uniform` heading. Recover the historical section with `git show 97901f2:docs/workspace-migration.md`.

**Current checks.** `git diff --check` passed. A Python scan resolved 465 local Markdown links and their heading anchors across the three agent guides, README, both architecture documents and Plans 23, 43 and 44.

### Checkpoint B review

Approved on 29 December 2026

1. Keep the [voxel and viewer guides](#2a-results) linked from the root. The OIT crate entry point already covers registration, host responsibilities and diagnostics. Add a guide there only if a recurring gap appears.
2. Carry selective guide templates, [public plugin contracts](#2b-results), [short decision records](#2c-results), [verification by change type](#stage-3-results) and the five handover fields into [Plan 44](plan_00044_bevy_application_architecture.md#portable-agent-templates). Keep game paths, GPU supervision commands and personal Git preferences local.
3. Use the handover on substantial plans as they become active. Leave archived plans intact.

## Stage 5 — Research lifecycle

Use [renderer cleanup](plan_00042_renderer_research_cleanup.md) as a case study. A future agent should know what needs preserving before removing a prototype.

```mermaid
flowchart LR
    Q[Question and baseline] --> P[Isolated prototype]
    P --> V[Verify and measure]
    V --> R{Review}
    R -->|Adopt| T[Production code and regression tests]
    R -->|Defer or reject| E[Record findings and revisit conditions]
    T --> A[Preserve evidence and source]
    E --> A
    A --> X[Retire agreed experiments]
```

- [x] Define when to use ignored `experiments/`, a temporary feature or a tracked regression fixture. Identify a removal condition and the smallest useful permanent check when starting an experiment.
- [x] Distinguish rebuildable `target/` outputs, tracked summaries and manifests, requested durable evidence under `ref/` and source snapshots. Record how to recover the exact workload without relying on the originating machine.
- [x] Before a squash or branch deletion, check whether linked intermediate commits will remain reachable. Where needed, propose an annotated archive tag, verify its remote target and test restoration. Keep Git operations subject to user authorisation.
- [x] Trial a retirement checklist that protects production coverage, records unresolved differences and transfers unfinished work before archiving. Use links to existing skills for detailed steps.

### Start with an exit condition

Record the question, control, one change to compare, acceptance criteria and the smallest regression check worth keeping. Decide what result would let us remove the prototype or what evidence would justify revisiting it.

| Where | Use when | Before removal |
| --- | --- | --- |
| Ignored `experiments/` | A disposable prototype can run outside the production build. | Move any source, settings or fixtures needed for replay into an authorised tracked snapshot. Git cannot recover ignored files. |
| Temporary opt-in Cargo feature | The comparison needs the real schedule, renderer or private bindings and would affect the normal build. | Name the review point. Verify the default and enabled builds. On adoption or retirement, check consumers before retiring the switch, flags and unused dependencies. |
| Tracked regression beside its owner | A supported behaviour can fail again. Prefer a small CPU assertion. Keep a supervised GPU fixture when the contract depends on hardware. | Keep the check until the contract changes or a demonstrated replacement covers it. List prerequisites for ignored tests. |

### Leave a replayable record

- **Source and inputs.** Pin a reachable revision containing the workload, lockfile, shaders, scripts and fixtures. Include any required patch or commit it with the experiment. Record the toolchain, exact command, features, settings, seed, camera, sample times and external asset identities and hashes as applicable. Describe where authorised users can obtain missing inputs.
- **Evidence.** Keep rebuildable logs and frames in `target/`. Record results, failures, environment and the decision in the plan. Track the minimum durable evidence under `ref/`, such as the [renderer inventory](../ref/plan_00042_renderer_inventory.md) and [scale hashes](../ref/plan_00042_scale_hashes.csv). Keep user exports in `renders/`. A local ZIP is a convenience copy.
- **Replay.** From a clean checkout, verify inputs and [compare candidate hashes](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before regenerating missing or mismatched references. Keep the approved baseline intact. Use [matched release runs](../../skills/benchmark-lab-bench/SKILL.md#run-matched-comparisons) for timing. Report missing inputs and unrun checks explicitly.

### Retirement checklist

1. Inventory callers, shader variants, commands and test names including ignored cases. Map each guarantee to a passing replacement or keep its existing fixture. Record the decision and obtain approval for removal.
2. For each revision needed after a squash, run `git for-each-ref --contains=<revision>`. Exclude branches due for deletion. If no durable ref remains, propose an annotated tag on the reviewed tip that contains the required history. Check ancestry with `git merge-base --is-ancestor <revision> <tip>`.
3. With authorisation, publish only the agreed tag. Compare `git ls-remote --tags origin` with the local tag object and its peeled commit. For a fresh clone, fetch the tag explicitly if missing. Restore the whole tracked tree with `git archive` and verify the expected workload, inputs and commands before relying on it.
4. After retirement, compare test inventories, run the [affected checks](../../../README.md#verification-matrix) and preserve discrepancies without weakening assertions. Transfer unfinished work with evidence and a resume condition. Ask separately before archiving the plan or deleting branches.

### Stage 5 results

**Source recovery at `03da5cf`.** All three annotated tags matched origin, including their peeled commits. Restored each with `git archive --format=zip` in memory. Checked ZIP integrity, embedded revision, paths and every file against `git ls-tree -r` blob IDs, allowing CRLF conversion. Each contained the workspace manifests, lockfile and GPU supervisor.

| Tag | Files | Shaders | What a fresh checkout can recover |
| --- | ---: | ---: | --- |
| `renderer-research-9e86b55` | 887 | 104 | Pre-cleanup baseline, also reachable from main |
| `renderer-research-8a0f4b2` | 945 | 104 | Pre-4B suite including `profile_pose_scale` |
| `renderer-research-26fe289` | 736 | 51 | Signed-off branch history including `8a0f4b2`. Its tree matches squash `dbabd3d` but the squash lacks those intermediate commits. |

**Coverage trial.** Followed the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements) and checked test definitions with `git grep`. The [two-ghost comparison](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/check.rs) still requires supervised GPU execution. [Shader validation](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) can run independently. The retired scale driver is recoverable. [Plan 43](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) retains the separate ECS question. The [recorded GPU results](#stage-3-results) still include the two parity failures. This trial verified source recovery only.

#### Recovery gaps

**GPU benchmark history preserved.** With approval, published the annotated tag `gpu-benchmark-research-4701dc8` on origin. Its 19 commits include `b197176`, the base for the [older parity comparison](plan_00036_gpu_benchmark_harness.md#small-case-image-parity). Verified the remote tag object and target `4701dc8`, whose tree matches squash `8318a3a`. All 372 files in the restored archive matched Git, including 18 shaders.

Fetch with `git fetch origin tag gpu-benchmark-research-4701dc8` if needed. All ten local context files identify a patched build and the installed XML inputs lacked independent hashes. Exact replay of the [12 unresolved overlap differences](plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) remains unverified.

**Shared index history left untagged by agreement.** Squash `c9ea40c` preserves the final tree of `0bfba6d`. No published branch or tag retains intermediate revision `569c0b0`. The [optional dual-renderer comparison](../plan_00043_voxel_renderer_follow_ups.md#optional-comparisons) also requires the original 267-model roster.

## Stage 6 — Planning maintenance

- [x] Compare a written checklist, a planning skill and a small cross-platform Python helper. Use the moves of Plans 18 and 42 and the creation of Plan 43 as a realistic test case. Estimate upkeep and how often each option saves work.
- [x] Consider separate operations for choosing the next number across both directories, creating a plan from a template, checking links and heading anchors, and previewing archive moves with relative link rewrites in both directions.
- [x] Flag stale root priorities, references to retired files and unresolved checkboxes for human review. Distinguish historical links, local evidence and pinned Git revisions. Leave interpretation of superseded work and selection of successor tasks to the reviewer.
- [x] Specify a read-only report first. Test proposed edits on disposable fixtures covering renamed headings, duplicate anchors, ignored plan files, Windows and POSIX paths, missing targets and unrelated edits. Require an explicit archive decision and reviewable diff before applying a move.

### Stage 6 results

**Frequency.** From numbering at `bf045f3` through `a5e4c04`, first-parent history shows 28 new plans in 24 commits and 21 active-to-archive moves in 17 commits. Counted additions and deletions by number with `git log --first-parent --name-status --no-renames`. A rename within the same directory counts as neither. Plan 38 arrived already archived. Squashes hide some activity.

**Archive rehearsal.** Read the Markdown trees either side of `bdd522d` with `git ls-tree` and `git cat-file --batch`. In memory, move Plans 18 and 42 together, resolve each relative destination from its original file, map both ends to their final locations and recompute the relative path. Reversing the moves restored every original document.

| Option | Likely saving | Upkeep and limits |
| --- | --- | --- |
| Short checklist in the existing guide | Useful at every handover, especially for approval, ownership and deferred work | Low. Update when the conventions change. Every link calculation still needs doing. |
| Dedicated planning skill | Could guide frequent multi-plan handovers and less familiar contributors | Moderate. Another entry point, examples and instructions to keep aligned. Little extra value while the procedure fits one checklist. |
| Small read-only Python helper | Check links on edits and preview archive moves. This rehearsal found 169 incoming and 796 outgoing path edits across 24 existing documents. | Higher. Maintain path and Markdown fixtures as syntax changes. Unsupported cases need explicit review. |

Of the 24 documents, 16 matched the committed text exactly after mechanical rewrites. Eight differed and Plan 43 was new. A valid link to archived Plan 18 would still send someone to the old ECS task. The actual [handover](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) redirects work to Plan 43. Keep that judgement with the reviewer. Time saved remains unmeasured.

### Proposed read-only report

| Operation | Result |
| --- | --- |
| Next number | Scan direct plan files in both directories on disk, including ignored drafts. Exclude `ref/`. Report duplicate numbers, malformed names and exhaustion. The next number before `bdd522d` was 00043. At `a5e4c04` it was 00045 across 12 active and 32 archived plans. A suggestion reserves nothing. |
| Template | Start from a short example with purpose, [handover](#stage-4--handover-convention), linked stages, checks and review log. A future helper could print a draft. Recheck the destination before manual creation. |
| Check | Group findings by source file, line, original destination and reason. Separate new failures from inherited issues, local evidence and review notes. Include the revision and working-tree scope. |
| Archive preview | Accept explicit plan paths. Show the proposed move map, a unified diff and unresolved decisions. Preserve anchors, queries, line endings and unrelated edits. Refuse collisions and re-run if inputs change. |

**Report categories**

- **Fix before moving** — New broken relative paths or headings, links relying on an ignored draft, destinations outside the workspace and ambiguous move targets. Show proposed paths relative to the workspace with forward slashes.
- **Review** — Flag archived priorities, stale stage labels and open boxes by section. Plan 18 retained 58 unchecked items after the move. Plan 42 had none. Plan 43 began with 22. Check the review logs before transferring work. Keep a historical citation when it still explains a decision.
- **Historical or local** — Report retired paths separately. At `a5e4c04`, all 190 inline links pinned to `8a0f4b2` referenced files present there and absent at HEAD. Check the pinned tree locally when available, otherwise report it as unverified. Treat `target/`, `experiments/` and `renders/` as local evidence. Leave external URLs unchanged.

### Disposable fixture results

Ran a temporary Python comparison in memory with `PureWindowsPath` and `PurePosixPath`. Both produced two inbound and three outgoing edits and reversed exactly. This exercised path syntax on Windows. A native POSIX filesystem and full Markdown parser remain untested.

| Fixture | Outcome |
| --- | --- |
| Two simultaneous moves, duplicate headings and a renamed heading | Preserved links between the two plans and the second heading's `#repeat-1` suffix. Flagged the obsolete anchor without guessing its replacement. |
| Ignored plan and number conflicts | Confirmed the ignore rule with `git check-ignore`. Counted the draft, flagged the dependency and rejected duplicate IDs, 99999 overflow and an occupied destination. |
| Missing file, pinned source, local capture and absolute Windows path | Reported separately. The first scan also flagged two example links. Excluding fenced and inline code from both scans removed those false alarms. |
| Unrelated edits and changed input | Preserved the draft text and CRLF endings. Detected a later edit and regenerated the preview from the changed text. |

### Checkpoint C review

Approved on 29 December 2026

1. Adopt the [research retirement checklist](#retirement-checklist) and a short planning checklist in Stage 7. Keep procedures in the existing guides and skills. Defer a dedicated planning skill.
2. Plan a separate read-only Python helper for numbering, link checks and archive previews. Keep templates manual initially. Report unsupported Markdown for review. No helper or configuration changes were made here.
3. Keep the archive decision explicit. Review the preview and successor assignments before moving files, then check the actual diff, links and root priorities before staging. Leave writes, approvals and Git operations outside the helper.

## Stage 7 — Trial and adoption

- [x] Apply the agreed documentation changes and link them from the root guide. Remove duplicate instructions once the relevant links are verified.
- [x] Repeat the four Stage 1 lookups using tracked files alone. Compare the steps and ambiguities with the baseline. Confirm the reusable Bevy guidance has a clear home in Plan 44.
- [x] Repeat the [local guide trials](#2a--trial-local-agent-guides) after adoption. Compare correctness and reading effort, remove duplicated guidance and verify the route from the root in environments that did not automatically load nested instructions.
- [x] Verify local links and heading anchors, including archived plan links. Check that the suggested next task is still current and that a pending review is clearly distinguished from permission to proceed.
- [x] Test a handover with a pending user check and one after an archive move. A fresh reader should identify the next action, its evidence and where to stop without opening a long research log.

### Stage 7 results

The root guide now owns the [planning](../../../AGENTS.md#planning-checklist) and [research retirement](../../../AGENTS.md#research-retirement-checklist) checklists. The [viewer guide](../../../docs/viewer-development.md) describes dependency ownership without a library count and separates built-in rendering from offline probes. [Plan 44](plan_00044_bevy_application_architecture.md#portable-agent-templates) owns reusable templates. [Plan 45](plan_00045_planning_helper.md) documents the read-only helper.

**Repeat of the [four lookups](#four-lookup-trials).** Started at the root with tracked files on `9a42f33` plus the documentation edits.

| Question | Route and change |
| --- | --- |
| Why offline hollowing? | [Workspace architecture](../../../docs/architecture.md#why-hollowing-stays-offline) now explains the six changed views and the 1.48% saving, with the original evidence linked. No archive search. |
| Which discovery checks? | The [verification matrix](../../../README.md#verification-matrix) gives both catalogue feature configurations and separates the installed-content check. No manifest lookup. |
| Where does CPU playback research resume? | [Plan 43's handover](../plan_00043_voxel_renderer_follow_ups.md#handover) adds one stop before the ECS section. It distinguishes the deferred crossover from the DX12 failure. Keep playback serial pending measurements. |
| How is C saved? | The [viewer guide for agents](../../../src/plugins/viewer/AGENTS.md#trace-a-control) links the key and button to one action, revalidation and deliberate autosave. The draft editor is outside that route. |

**Local guides.** Followed the explicit root links without relying on automatic discovery. Counted both guides and selected source passages as in [2A](#2a-results). Playback took six files and about 229 lines versus eight and 352 originally. Used `lib.rs` 129–153 and `tests/playback.rs` 45–99 and 139–146. The new standalone reader checks completion after `Animate` in the spawn update. The full host checks `DebugDraw`. The colour toggle took ten files and about 430 lines versus ten and 512 originally. Confirmed the disabled observer filter, merged input, focus and restart checks. The OIT crate entry point still answers the registration question. These were source walkthroughs, without fresh editor sessions or runtime tests.

**Handover and navigation.** Rechecked the outstanding live language switch at `1390d8b` and the subsequent sign-off at `41263bf`. After the renderer archive move, Plan 43 identifies the supervision check, historical failure and Review A stop. The [root priorities](../../../AGENTS.md#suggested-next-tasks) separate pending review from proposed work. A Python scan of tracked Markdown plus Plan 45 resolved 531 relative links into the 32 archived plans, including heading targets.

### Checkpoint D review

Approved on 29 December 2026. Retain both local guides, the verification matrix and the short checklists. Keep the OIT guide and dedicated planning skill deferred.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Scope · 29 December 2026 | `bdd522d` · Existing architecture pages and renderer archive | Pursue project guidance here and reusable Bevy conventions in Plan 44. |
| A · Scope and ownership | `a6b3e48` · [Four lookup trials](#four-lookup-trials) | Approved on 29 December 2026 with Plan 44. Keep project guidance in its owning documents and link from the root guide. |
| Stage 2 priority | `beba90a` · [Local guide trial](#2a--trial-local-agent-guides) | Start with the animation crate and viewer. Document supported contracts and prefer scoped tests with wider checks where needed. |
| B · Formats and placement | [Stage 4 results](#stage-4-results) against `1b0bb18` | [Approved](#checkpoint-b-review) on 29 December 2026. Retain both local guides, defer an OIT guide and reuse the portable patterns in Plan 44. |
| C · Research and maintenance | [Recovery](#stage-5-results) and [archive rehearsal](#stage-6-results) at `a5e4c04` | [Approved](#checkpoint-c-review) on 29 December 2026. Adopt short checklists and plan the read-only helper separately. |
| D · Trial and adoption | [Stage 7 results](#stage-7-results) based on `9a42f33` | [Approved](#checkpoint-d-review) on 29 December 2026. Guidance adopted and plan complete. |

## Completed follow-up

### Restore strict Clippy for the animation crate

Reproduced the [Stage 2B](#2b-results) diagnostics on `4b0a93f` with Clippy 0.1.100. The optional [visibility replay](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/replay.rs) added one fixed-size chunk and one empty-slice diagnostic.

| Diagnostic | Count | Follow-up |
| --- | ---: | --- |
| `clippy::chunks_exact_to_as_chunks` | 12 | Use fixed-size array slices for constant-size groups, such as the [eight-byte point records](../../../crates/bevy_voxel_anim/src/point_buffer.rs). Preserve the existing treatment of trailing elements. |
| `clippy::assert_is_empty` | 5 | Compare collections with an empty value using `assert_eq!` so failures print unexpected entries. Check [pending uploads](../../../crates/bevy_voxel_anim/src/point_pool/tests.rs), dirty rows, indirect members and skinning ranges. |
| `unfulfilled_lint_expectations` | 3 | Review stale `#[expect(clippy::float_cmp)]` annotations in [playback](../../../crates/bevy_voxel_anim/src/animation.rs) and [transport](../../../crates/bevy_voxel_anim/src/rotation/transport.rs). Keep the exact endpoint assertions. |

- [x] Fixed the tests and probe, preserving exact comparisons and the handling of incomplete chunks. No lint policy changes.
- [x] `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` passed with default features and with `--all-features`. `cargo fmt -p bevy_voxel_anim -- --check` passed.
- [x] `cargo test --locked -p bevy_voxel_anim --lib` passed 249 tests with default features and 252 with `--all-features`. Both runs left 115 tests ignored.
