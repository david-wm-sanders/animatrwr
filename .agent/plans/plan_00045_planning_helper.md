# animatrwr — Read-only planning helper

**Status** — Stage 3 complete · Stage 4 next

Help a contributor choose the next plan number, find broken links and preview an archive move without changing the checkout. Keep the [planning checklist](../../AGENTS.md#planning-checklist) usable without Python.

## Handover

- **Resume** — [Stage 4](#stage-4--replay-and-adoption). Compare the preview with a real historical move.
- **Last verified** — [Stage 3 results](#stage-3-results) based on `9e7b2f2`. All 24 tests passed on Windows. Live previews preserved the 35 existing broken references.
- **Review** — Checkpoint A approved the Markdown subset, advisory findings and exit codes. Checkpoint B covers adoption after replay.
- **Next action** — Run the fixtures on a native POSIX host and replay the Plan 18 and 42 moves in an isolated checkout of `bdd522d^`. Keep successor decisions manual.
- **Known limits** — Native POSIX testing and the [Plan 23 rehearsal](archive/plan_00023_agent_guidance.md#stage-6-results) remain for Stage 4.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Inventory and numbering](#stage-1--inventory-and-numbering) | Complete |
| 2 | [Link and handover report](#stage-2--link-and-handover-report) | [Complete](#stage-2-results) · Checkpoint A approved |
| 3 | [Archive preview](#stage-3--archive-preview) | [Complete](#stage-3-results) |
| 4 | [Replay and adoption](#stage-4--replay-and-adoption) | Pending · Checkpoint B |

## Boundaries

Run [the helper](../../scripts/plans.py) from the workspace root with Python 3.11+ and local Git supporting `--no-lazy-fetch`. It prints reports to stdout and diagnostics to stderr. No writes, network access, staging, commits or archive operations. Leave approvals, task transfers and actual edits to the contributor.

The helper returns **0** for a usable number or no broken links, **1** for required fixes, missing tracked plans or exhausted numbering, and **2** for invalid usage or an incomplete or ambiguous scan. Review notes, unavailable pins, unsupported syntax, local evidence and open boxes are advisory.

```sh
python scripts/plans.py next
python scripts/plans.py check
python scripts/plans.py preview-archive .agent/plans/plan_NNNNN_name.md
```

## Stage 1 — Inventory and numbering

- [x] Scan direct plan files in `.agent/plans/` and `archive/` on disk, including ignored drafts. Exclude `ref/` and unrelated files. Detect ambiguous names, duplicate IDs, case collisions and unreadable or linked paths.
- [x] Return the highest number plus one, padded to five digits. Start at 00001 for an empty tree. Never reuse gaps, wrap past 99999 or reserve a number. Recheck before manual creation.
- [x] Show the working revision and scan scope for reports. Use relative paths with forward slashes. Distinguish tracked files, local drafts and missing files. Never follow a link outside the repository.

### Stage 1 results

At `0835a9c`, `python scripts/plans.py next` found 11 active and 34 archived plans, all tracked, and suggested **00046**. Six disposable tests passed on Windows with Python 3.14.2 and Git 2.56.1. An ignored draft numbered 00013 took precedence over archived 00009. The same command repeated without changing the files or index. Missing tracked plans, ambiguous names, collisions, unreadable paths, a junction and number exhaustion all withheld a suggestion.

## Stage 2 — Link and handover report

- [x] Check tracked Markdown across the repository plus local plan drafts. Resolve relative links from the source document. Cover images, directory links, encoded paths, same-page fragments and duplicate headings. Exclude code examples. Report unsupported syntax with a location.
- [x] Group findings by source, line, destination and reason. Separate missing files and headings from local evidence in `target/`, `experiments/` and `renders/`. Check pinned repository links against the named Git tree when available. Mark unavailable revisions unverified. Leave other URLs alone.
- [x] Flag archived root priorities, stale stage labels, references to retired files and open boxes for review. Preserve historical decisions. Record the baseline and propose exit codes for Checkpoint A. Compare proposed moves against that baseline in Stage 3.

### Stage 2 results

The working tree at `0835a9c` with this change has 85 tracked Markdown files. The helper reads current file contents and includes direct local plan drafts. All 224 GitHub pins across five revisions were available locally. No historical documents were edited.

| Report | Finding |
| --- | --- |
| Fix · 35 | 29 links to files deleted in Git history, four missing headings and two invalid pinned line numbers. Three links in Plan 18 still point to `#character-uniform`. Plan 25 points to `#experimental-standard-camera`. |
| Pinned examples | Plan 18 line 573 requests line 172 of a 167-line file. Plan 25 line 1432 requests line 467 of a 447-line file. Both files exist in their named trees. |
| Review · 1 | [Plan 25](plan_00025_compute_rasterisation.md#stage-8-handover) line 1257 labels the Stage 8 destination “Stage 7 handover”. Check the intended meaning before editing. |
| Unsupported · 9 | All nine are placeholders in reusable agent templates. Leave them for the reader installing the template. |
| Local evidence · 318 | All 318 references resolved here. A checkout without captures reports absent local evidence separately. |

The first pass flagged two valid citations to completed stages in archived Plan 44. The final handover also exposed a false positive when asking for review of completed work. Restrict completed-stage warnings to root priorities and active handover instructions marked Resume or Next action. Exclude results, evidence and review destinations. Group unchecked tasks by plan section and show the first line. Archived tasks require judgement before any transfer.

The [parser](../../scripts/plan_markdown.py) supports single-line inline links and images, ATX headings, duplicate suffixes and explicit HTML anchors. It skips fenced, indented and inline code and HTML comments. It reports reference-style links, nested labels, HTML links and incomplete destinations for manual review. Complex nested blocks, multiline spans, Setext headings and exact GitHub slug parity remain outside this subset. Check GitHub blob and tree links pinned by commit ID in the project or its origin. Leave other web links alone.

Ran `python -B scripts/test_plans.py` and Ruff formatting and lint checks. The [fixtures](../../scripts/test_plans.py) include an ignored draft, a linked directory outside the checkout and an unavailable pin. Repeating both commands in the live checkout produced identical reports with no changes to Git status, index bytes, the scripts tree or 128 tracked Markdown and Python files. The live check exits 1 because of the baseline above.

**Checkpoint A approved** — Use the current Markdown subset for previews. Leave uncertain links for manual review.

## Stage 3 — Archive preview

- [x] Accept one or more explicit active plans. Reject missing inputs, duplicate moves, occupied destinations and paths outside the active directory. Map all sources and destinations before rewriting anything.
- [x] Compute incoming, outgoing and between-plan links from their original targets. Preserve fragments, queries, line endings, unrelated edits and code examples. Leave uncertain destinations for review.
- [x] Print the move map, unified diff, unresolved findings and root priority reminders. Compare against current working files and discard a stale preview after further edits. Offer no apply command. Require a separate user decision before the contributor moves files.

### Stage 3 results

Pass one or more active paths to `preview-archive`. The [preview](../../scripts/plan_archive.py) resolves each link in the original tree, maps both ends and edits only the destination span. The move map includes files whose contents would stay identical. The unified diff shows only changed text. Lines with unsupported syntax stay untouched for manual review.

The [report](../../scripts/plans.py) checks the proposed tree in memory and maps baseline findings to their new locations. A complete preview exits **1** for new broken links and **0** if only inherited or advisory findings remain. Invalid inputs, incomplete scans and changes detected during review exit **2** without a diff. Rerun after subsequent edits. There is no apply command. Obtain explicit approval for the real move, then review root priorities and open tasks separately.

At `9e7b2f2` with these changes, `python -B scripts/test_plans.py` passed 24 tests. Ruff formatting and lint checks passed. Fixtures covered ignored drafts, simultaneous moves, duplicate requests, occupied paths, unstaged edits, mixed line endings, encoded paths, repeated links, a missing final newline and a concurrent edit. An unsupported line deliberately left behind a broken link and correctly returned 1.

Live checks used these inputs as hypothetical moves only. No plans were moved.

```sh
python scripts/plans.py preview-archive .agent/plans/plan_00043_voxel_renderer_follow_ups.md .agent/plans/plan_00045_planning_helper.md
python scripts/plans.py preview-archive .agent/plans/plan_00025_compute_rasterisation.md
```

| Preview | Link edits | Files with text changes | New / inherited failures | Root priorities to revisit |
| --- | ---: | ---: | ---: | ---: |
| Plans 43 and 45 together | 84 | 11 | 0 / 35 | 2 |
| Plan 25 | 597 | 16 | 0 / 35 | 0 |

Both previews repeated byte-for-byte, including when the two inputs were reversed. Git status, index bytes, script paths and hashes of all 129 tracked Markdown and Python files were unchanged across the runs.

## Stage 4 — Replay and adoption

- [ ] Repeat [the disposable cases](archive/plan_00023_agent_guidance.md#disposable-fixture-results) on Windows and a POSIX host. Verify file bytes, paths, status and index are unchanged after successful, failing and repeated calls, including ignored drafts.
- [ ] Rehearse `bdd522d^` → `bdd522d` using isolated snapshots. Confirm 00043 was available. Inspect the 169 incoming and 796 outgoing rewrites. Explain differences from the rehearsal. Keep the choice of successor and creation of [Plan 43](plan_00043_voxel_renderer_follow_ups.md) manual.
- [ ] Compare review effort and missed problems against the written checklist. Document only the commands worth keeping. Record platform and syntax limits.

**Checkpoint B** — Decide whether to adopt the helper, narrow its scope or keep the checklist alone. Any future write mode requires separate review.

## Review log

| Review | Decision |
| --- | --- |
| Scope · 29 December 2026 | Plan 23 Checkpoint C approved a separate plan for a read-only helper. |
| A · Report quality | Approved on 29 December 2026. Keep the documented Markdown subset, advisory findings and exit codes. Report new preview failures separately from existing findings. |
| B · Adoption | Pending |
