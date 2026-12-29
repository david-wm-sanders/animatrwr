# animatrwr — Agent guidance and development workflow

**Status** — Scope agreed · Stage 1 next · Revised against `bdd522d`

Can a fresh agent explain a past decision, choose appropriate checks and resume work at the right checkpoint without reading an entire investigation? Keep [AGENTS.md](../../AGENTS.md) short enough to scan before starting a task.

## Handover

- **Next action** — [Stage 1](#stage-1--map-existing-guidance). Record how a new contributor finds the answers today before editing the guides.
- **Last milestone** — [Plans 18 and 42 archived](archive/plan_00042_renderer_research_cleanup.md#stage-5-results) and [deferred work transferred](plan_00043_voxel_renderer_follow_ups.md) at `bdd522d`.
- **Stop at** — Checkpoint A to review gaps, ownership and the boundary with [Plan 44](plan_00044_bevy_application_architecture.md).
- **Known issue** — An archived plan can contain unchecked historical tasks. Follow the recorded decision and the active successor before treating one as current work.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Map existing guidance](#stage-1--map-existing-guidance) | Next · Checkpoint A |
| 2 | [Architectural decision references](#stage-2--architectural-decision-references) | Proposed |
| 3 | [Verification matrix](#stage-3--verification-matrix) | Proposed |
| 4 | [Handover convention](#stage-4--handover-convention) | Proposed · Checkpoint B |
| 5 | [Research lifecycle](#stage-5--research-lifecycle) | Proposed |
| 6 | [Planning maintenance](#stage-6--planning-maintenance) | Investigation · Checkpoint C |
| 7 | [Trial and adoption](#stage-7--trial-and-adoption) | Proposed · Checkpoint D |

## Where guidance belongs

| Home | Owns |
| --- | --- |
| Personal Zed instructions | Personal preferences, communication and general Git conventions. Leave these outside the repository. |
| [Root guide](../../AGENTS.md) | Project orientation, working agreements and short links to current work. |
| [Workspace architecture](../../docs/architecture.md), [renderer architecture](../../crates/bevy_voxel_anim/docs/render-architecture.md) and [viewer guide](../../docs/viewer-development.md) | Current behaviour, boundaries and reasons for project-specific choices. |
| [Skills](../skills/) | Repeatable procedures, prerequisites, safety checks and recovery. |
| [Plans](./) and [archive](archive/) | Next steps, review decisions, experiments, evidence and superseded approaches. |
| [Plan 44 · Portable Bevy guide](plan_00044_bevy_application_architecture.md) | Patterns another Cargo workspace can use without this repository. Keep the mapping to animatrwr source in the plan. |

Plan 44 can inventory examples alongside Stage 1. Agree on the boundary once, then let the two plans proceed independently. Review any planning automation in Stage 6 before implementing it.

## Stage 1 — Map existing guidance

- [ ] Inventory the homes above, [README](../../README.md#development), [workspace migration guide](../../docs/workspace-migration.md) and [settings guidance](../../docs/viewer-development.md#maintain-viewer-settings). Mark duplicated instructions, missing links and stale claims about features or defaults.
- [ ] Try four lookups using tracked files alone. Why is hollowing offline? Which checks cover package discovery? Where should the CPU pose crossover study resume? How does a shortcut and a translated Feathers button change one setting? Record the first useful destination, links followed and any ambiguity for each.
- [ ] Trace a retired renderer command through the [inventory](ref/plan_00042_renderer_inventory.md) to its tagged source. Distinguish evidence available in a fresh clone from a local archive, installed game content or a rebuildable capture.
- [ ] Choose a home for each kind of information. Keep personal preferences in Zed, project orientation in the root guide, procedures in skills and evidence in plans. Ensure a fresh checkout can follow the links without ignored experiment files.

**Checkpoint A** — Review the gaps and agree which additions are worth maintaining. Prefer a link to an existing section wherever that answers the question.

## Stage 2 — Architectural decision references

Extend the relevant architecture page only where it lacks a useful explanation. Link from the README or root guide if discovery is difficult. Keep a decision beside the subsystem it explains.

- [ ] Trial one entry for an adopted decision and one for a deferred proposal. Include scope, status, rationale, principal trade-off, evidence and a reason to revisit it.
- [ ] Check each claim against current code and the relevant plan. Label defaults, optional implementations, experiments and deferred designs explicitly.
- [ ] Link to the precise decision or measurement. Keep timing tables, rejected alternatives and full histories in the originating plan.

| Candidate question | Evidence to review |
| --- | --- |
| Why share an index buffer and pack voxel points into eight bytes? | [Shared index buffer](archive/plan_00018_voxel_rendering.md#pre-stage-5--make-the-shared-index-buffer-permanent) and [point records](archive/plan_00018_voxel_rendering.md#stage-5--compact-point-records) |
| How does a shared GPU pose buffer accommodate independently animated characters? | [Pose storage](archive/plan_00018_voxel_rendering.md#d2--one-shared-pose-buffer) and [character table](archive/plan_00018_voxel_rendering.md#6c4d--compare-and-decide) |
| Why optimise a copy of a model outside the viewer? | [hollowrwr ownership](archive/plan_00019_hollowrwr.md#scope-and-ownership) |
| Why does local transport use a 150°–175° range by default? | [Rotation decision](archive/plan_00017_forearm_rotation_continuity.md#local-transport-angle-range) |
| How could larger rigs retain the existing point format? | [Deferred 17- and 32-matrix tables](plan_00020_extended_voxel_rigs.md) |
| Why does an available Ultra renderer still need explicit selection? | [Plan 27 · Review 2.6](plan_00027_point_cloud_render_strategies.md#26c--verify-and-review) |
| Why separate a preview, launch flags and saved settings? | [Settings workflow](../../docs/viewer-development.md#maintain-viewer-settings) and [Plan 40](archive/plan_00040_viewer_settings.md) |

**Acceptance** — A reader can trace an adopted choice to evidence and distinguish it from an unimplemented proposal. Each entry explains when the decision might change.

## Stage 3 — Verification matrix

Compare a compact routing table in the root guide with a linked section in the README. The root table saves a lookup. The README already owns workspace commands and can serve human contributors too.

- [ ] Trace each row to a real command, test or skill. Identify prerequisites such as installed RWR content, a graphics adapter, FFmpeg or a visible window.
- [ ] Separate focused checks during development from wider workspace checks before handover. Link to existing commands and procedures where possible.
- [ ] Mark who performs each manual check. Leave interactive `cargo dev` review to the user unless requested. Record skipped and ignored checks separately from passes.

| Changed area | Suggested starting point | Additional evidence when relevant |
| --- | --- | --- |
| Documentation | Check links, anchors and examples against source | Check relative links after moving plans |
| XML parsing and validation | `cargo test --locked -p rwr_data` | Malformed input, original particle order and metadata |
| Package discovery | Test `rwr_catalog` with `--no-default-features` and separately with `--features bevy` | Installed packages and explicit library selection |
| Viewer UI and localisation | [Viewer checks](../../docs/viewer-development.md#verify-changes) | User review of focus, live language changes and expanded text |
| Settings | [Preference checks](../../docs/viewer-development.md#add-a-preference-safely) | Temporary config root, preview rollback, explicit overrides, restart and malformed input |
| Animation and skinning | `cargo test --locked -p bevy_voxel_anim` | [Matched poses and timed sequences](../skills/photographrwr/SKILL.md) |
| Rendering | [Rendering checklist](../../README.md#rendering-checklist) | Matched cameras, outlines, alpha and GPU diagnostics |
| Performance | [LAB BENCH skill](../skills/benchmark-lab-bench/SKILL.md) | Same revision controls, hardware, workload and release settings. Compare median and p95 in ms. |

- [ ] Trace one deterministic change through [hash-first comparison](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). Match inputs and metadata before comparing hashes. Regenerate a reference only when needed to diagnose a difference.
- [ ] Route GPU work through the [supervisor](archive/plan_00036_gpu_benchmark_harness.md#review-log). Distinguish CPU-only tests, headless GPU checks, calibrated timing workloads and windowed review. Record adapter, backend, memory recovery and any stopped run.
- [ ] Use [Plan 42's results](archive/plan_00042_renderer_research_cleanup.md#stage-5-results) to trial reporting known failures. Preserve the failing assertion, original evidence and comparison revision. Separate reproduced failures, new failures, skipped checks and successful runs.

**Acceptance** — A contributor can identify a useful first check, conditions for wider checks and anything that must be verified manually. A documentation edit should not trigger a benchmark.

## Stage 4 — Handover convention

Keep one short priority link per area in the [suggested tasks table](../../AGENTS.md#suggested-next-tasks). Trial a small block near the top of each active plan using this plan and [Plan 44](plan_00044_bevy_application_architecture.md#handover) as examples.

- [ ] Reconstruct a past handover at [Fluent Stage 4](archive/plan_00022_fluent_readability.md#stage-4--editing-guide-and-verification). Then try [Plan 43](plan_00043_voxel_renderer_follow_ups.md) where a deferred experiment and an unresolved failure have different priorities.

| Field | What the next agent needs |
| --- | --- |
| Active work | A link to the exact stage and first unchecked task |
| Last verified milestone | A revision and link to evidence already recorded in the plan |
| Awaiting review | The outstanding user check or decision, if any |
| Suggested next action | One concrete task and the next stop condition |
| Known issues | Reproducible limitations and links to the evidence, when relevant |

- [ ] Define update triggers. Consider checkpoint decisions, changes of priority, completion and archiving. Keep routine task ticks in the plan.
- [ ] Use the archive moves at `bdd522d` to check inbound links, links inside moved files, transferred tasks and removal of completed priorities. Preserve historical review logs.
- [ ] Decide how to resolve stale summaries. Check the latest user direction, the plan's review log and the actual repository state before resuming work.

**Checkpoint B** — Review the sample decision entries, verification routes and handovers together. Select the smallest useful format for each. Agree where each lives before rolling it out.

## Stage 5 — Research lifecycle

Use [renderer cleanup](archive/plan_00042_renderer_research_cleanup.md) as a case study. A future agent should know what needs preserving before removing a prototype.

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

- [ ] Define when to use ignored `experiments/`, a temporary feature or a tracked regression fixture. Identify a removal condition and the smallest useful permanent check when starting an experiment.
- [ ] Distinguish rebuildable `target/` outputs, tracked summaries and manifests, requested durable evidence under `ref/` and source snapshots. Record how to recover the exact workload without relying on the originating machine.
- [ ] Before a squash or branch deletion, check whether linked intermediate commits will remain reachable. Where needed, propose an annotated archive tag, verify its remote target and test restoration. Keep Git operations subject to user authorisation.
- [ ] Trial a retirement checklist that protects production coverage, records unresolved differences and transfers unfinished work before archiving. Use links to existing skills for detailed steps.

## Stage 6 — Planning maintenance

- [ ] Compare a written checklist, a planning skill and a small cross-platform Python helper. Use the moves of Plans 18 and 42 and the creation of Plan 43 as a realistic test case. Estimate upkeep and how often each option saves work.
- [ ] Consider separate operations for choosing the next number across both directories, creating a plan from a template, checking links and heading anchors, and previewing archive moves with relative link rewrites in both directions.
- [ ] Flag stale root priorities, references to retired files and unresolved checkboxes for human review. Distinguish historical links, local evidence and pinned Git revisions. Leave interpretation of superseded work and selection of successor tasks to the reviewer.
- [ ] Specify a read-only report first. Test proposed edits on disposable fixtures covering renamed headings, duplicate anchors, ignored plan files, Windows and POSIX paths, missing targets and unrelated edits. Require an explicit archive decision and reviewable diff before applying a move.

**Checkpoint C** — Choose which workflow to document and whether automation merits a separate implementation task. No tool or personal configuration changes are part of this planning pass.

## Stage 7 — Trial and adoption

- [ ] Apply the agreed documentation changes and link them from the root guide. Remove duplicate instructions once the relevant links are verified.
- [ ] Repeat the four Stage 1 lookups using tracked files alone. Compare the steps and ambiguities with the baseline. Confirm the reusable Bevy guidance has a clear home in Plan 44.
- [ ] Verify local links and heading anchors, including archived plan links. Check that the suggested next task is still current and that a pending review is clearly distinguished from permission to proceed.
- [ ] Test a handover with a pending user check and one after an archive move. A fresh reader should identify the next action, its evidence and where to stop without opening a long research log.

**Checkpoint D** — Review the trial against Stage 1. Retain only additions that help a new contributor find an answer or resume work accurately. Ask before archiving.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Scope · 29 December 2026 | `bdd522d` · Existing architecture pages and renderer archive | Pursue project guidance here and reusable Bevy conventions in Plan 44. |
| A · Scope and ownership | | |
| B · Formats and placement | | |
| C · Research and maintenance | | |
| D · Trial and adoption | | |
