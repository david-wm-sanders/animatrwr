# animatrwr — Architectural decisions, verification and handovers

**Status** — Proposed · Stage 1 next · Root guide introduced alongside this plan

Can a fresh agent explain a past decision, choose appropriate checks and resume work at the right checkpoint without reading an entire investigation? Keep [AGENTS.md](../../AGENTS.md) short enough to scan before starting a task.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Map existing guidance](#stage-1--map-existing-guidance) | Next · Checkpoint A |
| 2 | [Architectural decision index](#stage-2--architectural-decision-index) | Proposed |
| 3 | [Verification matrix](#stage-3--verification-matrix) | Proposed |
| 4 | [Handover convention](#stage-4--handover-convention) | Proposed · Checkpoint B |
| 5 | [Trial and adoption](#stage-5--trial-and-adoption) | Proposed · Checkpoint C |

The tables below are candidates for review. Explore them as documentation changes. Any automation, new skill or change to personal Zed settings needs a separate decision.

## Stage 1 — Map existing guidance

- [ ] Inventory the root guide, [README](../../README.md#development), [viewer guide](../../docs/viewer-development.md), [workspace migration guide](../../docs/workspace-migration.md), [skills](../skills/) and a sample of active and archived plans. Identify duplicate advice and missing links.
- [ ] Try three lookups using the current guide. Why is hollowing offline? Which checks cover a change to package discovery? Where should compute skinning work resume? Record which documents answer each question and any ambiguity.
- [ ] Choose a home for each kind of information. Keep personal preferences in Zed, project orientation in the root guide, procedures in skills and evidence in plans. Ensure a fresh checkout can follow the links without ignored experiment files.

**Checkpoint A** — Review the gaps and agree which additions are worth maintaining. Prefer a link to an existing section wherever that answers the question.

## Stage 2 — Architectural decision index

Compare a short table in the [README development section](../../README.md#development) with a separate `docs/architecture.md` linked from the root guide. The table is easy to find. A separate page leaves room for trade-offs, alternatives and conditions for revisiting decisions.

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
| Animation and skinning | `cargo test --locked -p bevy_voxel_anim` | [Matched poses and timed sequences](../skills/photographrwr/SKILL.md) |
| Rendering | [Rendering checklist](../../README.md#rendering-checklist) | Matched cameras, outlines, alpha and GPU diagnostics |
| Performance | [LAB BENCH skill](../skills/benchmark-lab-bench/SKILL.md) | Same revision controls, hardware, workload and release settings. Compare median and p95 in ms. |

**Acceptance** — A contributor can identify a useful first check, conditions for wider checks and anything that must be verified manually. A documentation edit should not trigger a benchmark.

## Stage 4 — Handover convention

Start with the [suggested tasks table](../../AGENTS.md#suggested-next-tasks). Compare maintaining the table alone with adding a short handover block inside the active plan. A central table is easy to scan. A plan-local block can capture a pending decision without frequent edits to the root guide.

- [ ] Trial the following fields against [Fluent Stage 4](archive/plan_00022_fluent_readability.md#stage-4--editing-guide-and-verification) and [CPU-built multi-draw indirect 6D](archive/plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect).

| Field | What the next agent needs |
| --- | --- |
| Active work | A link to the exact stage and first unchecked task |
| Last verified milestone | A revision and link to evidence already recorded in the plan |
| Awaiting review | The outstanding user check or decision, if any |
| Suggested next action | One concrete task and the next stop condition |

- [ ] Define update triggers. Consider checkpoint decisions, changes of priority, completion and archiving. Keep routine task ticks in the plan.
- [ ] Simulate moving a linked plan to the archive on paper. List links that would need updating and decide how to remove completed priorities. Leave live files in place.
- [ ] Decide how to resolve stale summaries. Check the latest user direction, the plan's review log and the actual repository state before resuming work.

**Checkpoint B** — Review the sample decision entries, verification routes and handovers together. Select the smallest useful format for each. Agree where each lives before rolling it out.

## Stage 5 — Trial and adoption

- [ ] Apply the agreed documentation changes and link them from the root guide. Remove duplicate instructions once the relevant links are verified.
- [ ] Repeat the three Stage 1 lookups using tracked files alone. Record remaining ambiguities, stale links and whether procedure or evidence is copied across documents.
- [ ] Verify local links and heading anchors, including archived plan links. Check that the suggested next task is still current and that a pending review is clearly distinguished from permission to proceed.
- [ ] Decide whether recurring maintenance justifies a reusable planning skill or link checker. Record the decision and any follow-up separately.

**Checkpoint C** — Review the trial against Stage 1. Retain only additions that help a new contributor find an answer or resume work accurately. Ask before archiving.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Scope and ownership | | |
| B · Formats and placement | | |
| C · Trial and adoption | | |
